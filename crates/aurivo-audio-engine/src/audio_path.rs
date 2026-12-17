//! High-level audio path helpers that keep the DSP chain mono while bridging
//! input/output devices that disagree on sample rate and channel count.
//!
//! The signal path implemented here is:
//!
//! ```text
//! interleaved input -> downmix -> DSP -> mono ring buffer
//!                                     -> resample (mono)
//!                                     -> expand -> interleaved output
//! ```
//!
//! Resampling *before* expansion avoids the classic bug where an interleaved
//! stream is treated as one mono signal and resampled at the wrong effective
//! frame rate.

use crate::channels::{downmix_into, expand_into};
use crate::resampler::LinearResampler;

/// Engine-level description of one audio device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamFormat {
    pub sample_rate: u32,
    pub channels: u16,
}

impl StreamFormat {
    pub fn new(sample_rate: u32, channels: u16) -> Self {
        Self {
            sample_rate: sample_rate.max(1),
            channels: channels.max(1),
        }
    }

    pub fn needs_resampling(&self, output: &StreamFormat) -> bool {
        self.sample_rate != output.sample_rate
    }

    pub fn frames(&self, interleaved_samples: usize) -> usize {
        interleaved_samples.div_ceil(self.channels.max(1) as usize)
    }
}

/// Estimate the ring buffer capacity needed for `seconds` of mono audio.
pub fn mono_ring_capacity(sample_rate: u32, seconds: u32) -> usize {
    sample_rate.max(1) as usize * seconds.max(1) as usize
}

/// Extra input-rate samples requested per resampled chunk so linear
/// interpolation always has a sample past the last read position. Not applied
/// when input and output rates are equal because the resampler is bypassed.
pub const RESAMPLE_INPUT_MARGIN: usize = 2;

/// Work item for one output callback chunk.
///
/// Returns `(frames, needed)`: `frames` output frames can be produced from
/// `needed` input-rate samples, with
/// `needed = ceil(frames * sr_in / sr_out) + RESAMPLE_INPUT_MARGIN`. `frames`
/// is capped so `needed` never exceeds `cap`, which keeps the ring pop inside a
/// caller-owned scratch buffer. When the rates are equal the mapping is 1:1
/// (`needed == frames`) because the resampler is bypassed.
pub fn input_frames_for_output(
    n_out: usize,
    sr_in: u32,
    sr_out: u32,
    cap: usize,
) -> (usize, usize) {
    if n_out == 0 || cap == 0 {
        return (0, 0);
    }
    let sr_in = sr_in.max(1) as u128;
    let sr_out = sr_out.max(1) as u128;
    if sr_in == sr_out {
        let frames = n_out.min(cap);
        return (frames, frames);
    }
    let margin = RESAMPLE_INPUT_MARGIN as u128;
    let usable = (cap as u128).saturating_sub(margin);
    let max_frames = usable * sr_out / sr_in;
    let frames = (n_out as u128).min(max_frames) as usize;
    if frames == 0 {
        return (0, 0);
    }
    let needed = (frames as u128 * sr_in).div_ceil(sr_out) + margin;
    (frames, needed.min(cap as u128) as usize)
}

/// Convert post-DSP mono samples into output-ready interleaved frames,
/// resampling first when rates differ.
///
/// `scratch_mono` must be at least `src.len() + 8` samples; `scratch_out` must
/// be at least `src.len() * 2 + 8` samples. Both buffers are caller-owned so
/// the function performs no heap allocation.
pub fn prepare_output_frames(
    mono: &[f32],
    resampler: &mut LinearResampler,
    _scratch_mono: &mut [f32],
    scratch_out: &mut [f32],
    output: &mut [f32],
    resample: bool,
    output_channels: u16,
) -> usize {
    if resample {
        let wanted = output.len().div_ceil(output_channels.max(1) as usize);
        let limit = wanted.min(scratch_out.len());
        let n = resampler.process(mono, &mut scratch_out[..limit]);
        expand_into(&scratch_out[..n], output_channels, output)
    } else {
        let n = mono.len().min(wanted_frames(output.len(), output_channels));
        expand_into(&mono[..n], output_channels, output)
    }
}

fn wanted_frames(interleaved_samples: usize, channels: u16) -> usize {
    interleaved_samples.div_ceil(channels.max(1) as usize)
}

/// Longest playback produced by [`adapt_playback`], in seconds at the device rate.
pub const MAX_ADAPTED_SECONDS: u32 = 600;

/// Absolute cap on resampled frames regardless of device rate.
pub const MAX_ADAPTED_FRAMES: usize = 200_000_000;

/// Resample target for `source_frames` at the given rates, bounded by a
/// duration cap and an absolute frame cap so a crafted header cannot request a
/// giant allocation.
fn resampled_frame_count(source_frames: usize, from_rate: u32, to_rate: u32) -> usize {
    let from = from_rate.max(1) as u128;
    let to = to_rate.max(1) as u128;
    let requested = (source_frames as u128).saturating_mul(to) / from + 8;
    let cap = to
        .saturating_mul(MAX_ADAPTED_SECONDS as u128)
        .min(MAX_ADAPTED_FRAMES as u128);
    requested.min(cap) as usize
}

/// Resample a decoded WAV file to the playback device rate and channel count.
/// Returns a fresh interleaved buffer suitable for a cpal output callback.
pub fn adapt_playback(
    samples: &[f32],
    file_format: StreamFormat,
    device_format: StreamFormat,
) -> Vec<f32> {
    if file_format == device_format {
        return samples.to_vec();
    }

    let mut mono = Vec::with_capacity(samples.len());
    let mut scratch = vec![0.0f32; samples.len().max(16)];
    let mono_len = downmix_into(samples, file_format.channels, &mut scratch);
    mono.extend_from_slice(&scratch[..mono_len]);

    if file_format.sample_rate != device_format.sample_rate {
        let mut resampler =
            LinearResampler::new(file_format.sample_rate, device_format.sample_rate);
        let frames = resampled_frame_count(
            mono.len(),
            file_format.sample_rate,
            device_format.sample_rate,
        );
        let resampled = resampler.process_vec(&mono, frames);
        mono = resampled;
    }

    expand(&mono, device_format.channels)
}

fn expand(mono: &[f32], channels: u16) -> Vec<f32> {
    let mut out = vec![0.0f32; mono.len().saturating_mul(channels.max(1) as usize)];
    expand_into(mono, channels, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_format_normalises_invalid_values() {
        let f = StreamFormat::new(0, 0);
        assert_eq!(f.sample_rate, 1);
        assert_eq!(f.channels, 1);
    }

    #[test]
    fn resampling_needed_only_when_rates_differ() {
        let a = StreamFormat::new(48000, 2);
        let b = StreamFormat::new(48000, 1);
        assert!(!a.needs_resampling(&b));
        let c = StreamFormat::new(44100, 2);
        assert!(a.needs_resampling(&c));
    }

    #[test]
    fn ring_capacity_is_four_seconds_of_mono() {
        assert_eq!(mono_ring_capacity(48000, 4), 192000);
    }

    #[test]
    fn adapt_playback_passthrough_on_matching_format() {
        let src = [0.1f32, -0.2, 0.3, -0.4];
        let f = StreamFormat::new(48000, 2);
        assert_eq!(adapt_playback(&src, f, f), src.to_vec());
    }

    #[test]
    fn adapt_playback_converts_channels() {
        let src = [1.0f32, 2.0, 3.0, 4.0];
        let out = adapt_playback(
            &src,
            StreamFormat::new(48000, 2),
            StreamFormat::new(48000, 1),
        );
        assert_eq!(out.len(), 2);
        assert!((out[0] - 1.5).abs() < 1e-6);
        assert!((out[1] - 3.5).abs() < 1e-6);
    }

    #[test]
    fn adapt_playback_changes_rate_and_channels() {
        let src: Vec<f32> = (0..4800).map(|i| (i as f32 * 0.01).sin()).collect();
        let out = adapt_playback(
            &src,
            StreamFormat::new(48000, 1),
            StreamFormat::new(96000, 2),
        );
        assert!(out.len() > src.len());
        assert_eq!(out.len() % 2, 0);
        assert!(out.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn resample_target_is_capped() {
        assert_eq!(resampled_frame_count(0, 1000, 48000), 8);
        assert_eq!(resampled_frame_count(48000, 48000, 48000), 48008);
        assert_eq!(
            resampled_frame_count(usize::MAX / 2, 1, 768_000),
            MAX_ADAPTED_FRAMES
        );
        assert_eq!(
            resampled_frame_count(1_000_000, 1, 1000),
            1000 * MAX_ADAPTED_SECONDS as usize
        );
    }

    #[test]
    fn prepare_output_without_resampling_expands_mono() {
        let mono = [0.5f32, -0.5];
        let mut resampler = LinearResampler::new(48000, 48000);
        let mut scratch_mono = [0.0f32; 16];
        let mut scratch_out = [0.0f32; 32];
        let mut output = [0.0f32; 4];
        let n = prepare_output_frames(
            &mono,
            &mut resampler,
            &mut scratch_mono,
            &mut scratch_out,
            &mut output,
            false,
            2,
        );
        assert_eq!(n, 4);
        assert_eq!(output, [0.5, 0.5, -0.5, -0.5]);
    }

    #[test]
    fn prepare_output_with_resampling_fills_output() {
        let mono = vec![0.25f32; 128];
        let mut resampler = LinearResampler::new(48000, 96000);
        let mut scratch_mono = [0.0f32; 256];
        let mut scratch_out = [0.0f32; 512];
        let mut output = vec![0.0f32; 16];
        let n = prepare_output_frames(
            &mono,
            &mut resampler,
            &mut scratch_mono,
            &mut scratch_out,
            &mut output,
            true,
            2,
        );
        assert!(n > 0 && n <= output.len());
        assert!(output[..n].iter().all(|v| *v > 0.2 && *v < 0.3));
    }

    #[test]
    fn input_frames_at_equal_rates_is_one_to_one() {
        assert_eq!(input_frames_for_output(0, 48000, 48000, 8192), (0, 0));
        assert_eq!(input_frames_for_output(256, 48000, 48000, 8192), (256, 256));
        assert_eq!(
            input_frames_for_output(9000, 48000, 48000, 8192),
            (8192, 8192)
        );
    }

    #[test]
    fn input_frames_during_downsampling_requests_more_input() {
        let (frames, needed) = input_frames_for_output(1000, 48000, 44100, 8192);
        assert_eq!(frames, 1000);
        assert_eq!(needed, 1089 + RESAMPLE_INPUT_MARGIN);
    }

    #[test]
    fn input_frames_during_upsampling_requests_less_input() {
        let (frames, needed) = input_frames_for_output(1000, 44100, 48000, 8192);
        assert_eq!(frames, 1000);
        assert_eq!(needed, 919 + RESAMPLE_INPUT_MARGIN);
    }

    #[test]
    fn input_frames_for_extreme_ratios_stay_within_cap() {
        for (sr_in, sr_out) in [(1, 48000), (48000, 1), (192000, 8000), (8000, 192000)] {
            for cap in [0usize, 1, 2, 3, 8, 64, 8192] {
                let (frames, needed) = input_frames_for_output(100_000, sr_in, sr_out, cap);
                assert!(needed <= cap, "{sr_in}->{sr_out} cap {cap}: {needed}");
                assert!(frames <= 100_000);
                if frames > 0 {
                    assert!(needed > 0);
                }
            }
        }
    }

    #[test]
    fn input_frames_cap_is_the_largest_affordable_chunk() {
        let cap = 256;
        let (frames, needed) = input_frames_for_output(10_000, 48000, 44100, cap);
        assert!(frames > 0 && frames < 10_000);
        assert!(needed <= cap);
        let (next_frames, next_needed) =
            input_frames_for_output(10_000 - frames, 48000, 44100, cap);
        assert!(next_frames > 0);
        assert!(next_needed <= cap);
        let needed_for_one_more = ((frames + 1) * 48000).div_ceil(44100) + RESAMPLE_INPUT_MARGIN;
        assert!(
            needed_for_one_more > cap,
            "chunk {frames} should be maximal for cap {cap}"
        );
    }

    #[test]
    fn input_frames_needed_is_monotonic() {
        for (sr_in, sr_out) in [
            (48000, 44100),
            (44100, 48000),
            (192000, 8000),
            (8000, 192000),
        ] {
            let mut previous = 0;
            for n in [1usize, 2, 7, 100, 1000] {
                let (_, needed) = input_frames_for_output(n, sr_in, sr_out, 1 << 20);
                assert!(needed >= previous, "{sr_in}->{sr_out} n {n}");
                previous = needed;
            }
        }
    }
}
