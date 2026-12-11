//! Linear resampler used when input and output devices run at different
//! sample rates. Keeps leftover source samples between callback blocks so
//! interpolation stays continuous across buffer boundaries.
//!
//! The resampler is frame-agnostic: feed it a single mono stream (or one
//! channel of an interleaved stream at a time). For multi-channel audio use
//! [`crate::channels::take_channel_into`] and
//! [`crate::channels::place_channel_into`] around it, or the higher-level
//! helpers in [`crate::audio_path`].

/// Short windowed-sinc low-pass used before decimation.
///
/// A linear interpolator alone aliases content above the destination Nyquist
/// frequency when downsampling. This filter removes most of that content with
/// a fixed 31-tap Hann-windowed sinc. It keeps its own history so filtering is
/// continuous across callback blocks, and it never allocates while running.
#[derive(Debug)]
struct FirLowpass {
    taps: Vec<f32>,
    history: Vec<f32>,
}

impl FirLowpass {
    /// `cutoff` is a fraction of the source Nyquist frequency (0..1).
    fn new(cutoff: f32, tap_count: usize) -> Self {
        let n = tap_count.max(5) | 1;
        let center = (n / 2) as f32;
        let cutoff = cutoff.clamp(0.05, 0.95);
        let mut taps = Vec::with_capacity(n);
        for i in 0..n {
            let x = i as f32 - center;
            let sinc = if x.abs() < 1e-6 {
                2.0 * cutoff
            } else {
                (std::f32::consts::PI * 2.0 * cutoff * x).sin() / (std::f32::consts::PI * x)
            };
            let window = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (n - 1) as f32).cos();
            taps.push(sinc * window);
        }
        let sum: f32 = taps.iter().sum();
        if sum.abs() > 1e-6 {
            for tap in &mut taps {
                *tap /= sum;
            }
        } else {
            taps[center as usize] = 1.0;
        }
        Self {
            taps,
            history: vec![0.0; n],
        }
    }

    fn process(&mut self, x: f32) -> f32 {
        self.history.rotate_right(1);
        self.history[0] = x;
        let mut acc = 0.0f32;
        for (tap, sample) in self.taps.iter().zip(self.history.iter()) {
            acc += *tap * *sample;
        }
        acc
    }

    fn reset(&mut self) {
        self.history.fill(0.0);
    }
}

/// Upper bound on buffered source samples. The buffer is allocated once at
/// construction and never grows in an audio callback; pathological rate
/// mismatches drop samples and increment [`LinearResampler::dropped`].
pub const MAX_PENDING: usize = 16_384;

/// Stateful linear interpolator with a fractional read position.
#[derive(Debug)]
pub struct LinearResampler {
    step: f64,
    pos: f64,
    pending: Vec<f32>,
    dropped: u64,
    anti_alias: Option<FirLowpass>,
    anti_alias_enabled: bool,
}

impl LinearResampler {
    /// Build a resampler converting `from_rate` Hz into `to_rate` Hz.
    pub fn new(from_rate: u32, to_rate: u32) -> Self {
        Self {
            step: ratio(from_rate, to_rate),
            pos: 0.0,
            pending: Vec::with_capacity(MAX_PENDING),
            dropped: 0,
            anti_alias: None,
            anti_alias_enabled: false,
        }
    }

    /// Change rates and discard all buffered audio. An active anti-alias
    /// filter is rebuilt for the new decimation ratio.
    pub fn set_rates(&mut self, from_rate: u32, to_rate: u32) {
        self.step = ratio(from_rate, to_rate);
        self.reset();
        self.rebuild_anti_alias();
    }

    /// Enable or disable the decimation filter. Enabling is idempotent; the
    /// filter is rebuilt whenever the conversion ratio changes.
    pub fn set_anti_alias(&mut self, enabled: bool) {
        if self.anti_alias_enabled == enabled {
            return;
        }
        self.anti_alias_enabled = enabled;
        self.rebuild_anti_alias();
    }

    /// Whether the anti-alias filter is active for the current rate pair.
    pub fn anti_alias_active(&self) -> bool {
        self.anti_alias.is_some()
    }

    fn rebuild_anti_alias(&mut self) {
        self.anti_alias = if self.anti_alias_enabled && self.step > 1.01 {
            let cutoff = (1.0 / self.step) as f32;
            Some(FirLowpass::new(cutoff, 31))
        } else {
            None
        };
    }

    /// Current conversion ratio (source samples per destination sample).
    pub fn step(&self) -> f64 {
        self.step
    }

    /// Number of source samples still buffered.
    pub fn pending_len(&self) -> usize {
        self.pending.len()
    }

    /// Allocated capacity of the pending buffer. It is fixed after
    /// construction and never grows while processing.
    pub fn pending_capacity(&self) -> usize {
        self.pending.capacity()
    }

    /// Source samples discarded because the pending buffer was full.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Discard buffered audio and reset the read position.
    pub fn reset(&mut self) {
        self.pos = 0.0;
        self.pending.clear();
        if let Some(filter) = &mut self.anti_alias {
            filter.reset();
        }
    }

    /// Interpolate as many destination samples as `dst` can hold.
    ///
    /// Source samples are fed and drained in rounds so the pending buffer
    /// never needs to hold the whole block. Returns the number of destination
    /// samples written. Unwritten slots are left untouched so callers can
    /// zero-fill them or count an underrun.
    pub fn process(&mut self, src: &[f32], dst: &mut [f32]) -> usize {
        let mut written = 0;
        let mut fed = 0;
        while fed < src.len() {
            let room = MAX_PENDING - self.pending.len();
            let take = room.min(src.len() - fed);
            for &sample in &src[fed..fed + take] {
                let value = match &mut self.anti_alias {
                    Some(filter) => filter.process(sample),
                    None => sample,
                };
                self.pending.push(value);
            }
            fed += take;
            while written < dst.len() && self.pos + 1.0 < self.pending.len() as f64 {
                let i = self.pos.floor() as usize;
                let frac = (self.pos - i as f64) as f32;
                let a = self.pending[i];
                let b = self.pending[i + 1];
                dst[written] = a + (b - a) * frac;
                written += 1;
                self.pos += self.step;
            }
            self.trim_consumed();
            if take == 0 && written >= dst.len() {
                self.dropped += (src.len() - fed) as u64;
                break;
            }
        }
        written
    }

    /// Produce exactly `count` destination samples into a freshly allocated
    /// buffer. Intended for setup code and tests, not audio callbacks.
    pub fn process_vec(&mut self, src: &[f32], count: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; count];
        let n = self.process(src, &mut out);
        out.truncate(n);
        out
    }

    fn trim_consumed(&mut self) {
        let len = self.pending.len();
        if len <= 1 {
            return;
        }
        let keep = self.pos.floor() as usize;
        let drop = keep.min(len - 1);
        if drop > 0 {
            self.pending.drain(..drop);
            self.pos -= drop as f64;
        }
    }
}

fn ratio(from: u32, to: u32) -> f64 {
    if to == 0 {
        return 1.0;
    }
    let r = from as f64 / to as f64;
    if r.is_finite() && r > 0.0 {
        r
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unity_rate_preserves_samples() {
        let mut r = LinearResampler::new(48000, 48000);
        let src: Vec<f32> = (0..64).map(|i| i as f32 / 64.0).collect();
        let out = r.process_vec(&src, 64);
        assert_eq!(out.len(), 63);
        for (i, &v) in out.iter().enumerate() {
            assert!((v - src[i]).abs() < 1e-5, "sample {i}: {v} != {}", src[i]);
        }
    }

    #[test]
    fn upsampling_doubles_length_and_interpolates() {
        let mut r = LinearResampler::new(48000, 96000);
        let src = [0.0f32, 1.0, 0.0, 1.0];
        let mut out = vec![0.0f32; 16];
        let n = r.process(&src, &mut out);
        assert!(n >= 6);
        assert!(out.iter().any(|v| *v > 0.1 && *v < 0.9));
    }

    #[test]
    fn downsampling_is_stable() {
        let mut r = LinearResampler::new(96000, 48000);
        let mut out = Vec::new();
        for block in 0..20 {
            let src: Vec<f32> = (0..32)
                .map(|i| ((block * 32 + i) as f32 * 0.01).sin())
                .collect();
            let mut dst = vec![0.0f32; 16];
            let n = r.process(&src, &mut dst);
            assert!(n <= 16);
            assert!(dst[..n].iter().all(|v| v.is_finite()));
            out.extend_from_slice(&dst[..n]);
        }
        assert!(!out.is_empty());
    }

    #[test]
    fn block_boundaries_match_single_block() {
        let src: Vec<f32> = (0..256).map(|i| (i as f32 * 0.05).sin()).collect();
        let mut one = LinearResampler::new(44100, 48000);
        let whole = one.process_vec(&src, 512);

        let mut split = LinearResampler::new(44100, 48000);
        let mut parts = Vec::new();
        for chunk in src.chunks(17) {
            let mut dst = vec![0.0f32; 32];
            let n = split.process(chunk, &mut dst);
            parts.extend_from_slice(&dst[..n]);
        }
        assert_eq!(whole.len(), parts.len());
        for (i, (a, b)) in whole.iter().zip(parts.iter()).enumerate() {
            assert!((a - b).abs() < 1e-4, "boundary sample {i}: {a} != {b}");
        }
    }

    #[test]
    fn extreme_ratios_do_not_hang() {
        for (from, to) in [(1, 48000), (48000, 1), (192000, 8000)] {
            let mut r = LinearResampler::new(from, to);
            let mut dst = vec![0.0f32; 8];
            let n = r.process(&[1.0, 0.5], &mut dst);
            assert!(n <= 8);
            assert!(dst.iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn reset_clears_state() {
        let mut r = LinearResampler::new(48000, 44100);
        let mut dst = vec![0.0f32; 8];
        r.process(&[1.0; 64], &mut dst);
        assert!(r.pending_len() > 0);
        r.reset();
        assert_eq!(r.pending_len(), 0);
        r.set_rates(44100, 48000);
        assert!((r.step() - 44100.0 / 48000.0).abs() < 1e-12);
    }

    #[test]
    fn pending_capacity_never_grows_under_pressure() {
        let mut r = LinearResampler::new(192_000, 8_000);
        let capacity = r.pending_capacity();
        assert!(capacity >= MAX_PENDING);
        let mut dst = [0.0f32; 64];
        for _ in 0..200 {
            let src = [0.5f32; 256];
            let _ = r.process(&src, &mut dst);
            assert!(r.pending_len() <= MAX_PENDING);
            assert_eq!(r.pending_capacity(), capacity);
        }
        assert_eq!(r.dropped(), 0, "a draining stream should not drop samples");
        let _ = r.process(&[0.5f32; MAX_PENDING * 2], &mut []);
        assert!(r.dropped() > 0, "a full buffer with no output counts drops");
    }

    fn rms(samples: &[f32]) -> f32 {
        (samples.iter().map(|v| v * v).sum::<f32>() / samples.len() as f32).sqrt()
    }

    #[test]
    fn fir_lowpass_rejects_stopband_and_passes_passband() {
        let stop: Vec<f32> = (0..2048)
            .map(|i| (i as f32 * std::f32::consts::TAU * 0.45).sin())
            .collect();
        let pass: Vec<f32> = (0..2048)
            .map(|i| (i as f32 * std::f32::consts::TAU * 0.02).sin())
            .collect();
        let mut filter = FirLowpass::new(0.4, 31);
        let stop_out: Vec<f32> = stop.iter().map(|&v| filter.process(v)).collect();
        filter.reset();
        let pass_out: Vec<f32> = pass.iter().map(|&v| filter.process(v)).collect();

        let stop_gain = rms(&stop_out[256..]) / rms(&stop[256..]);
        let pass_gain = rms(&pass_out[256..]) / rms(&pass[256..]);
        assert!(stop_gain < 0.25, "stopband gain too high: {stop_gain}");
        assert!(pass_gain > 0.8, "passband gain too low: {pass_gain}");
    }

    #[test]
    fn anti_alias_only_activates_when_decimating() {
        let mut r = LinearResampler::new(96000, 48000);
        r.set_anti_alias(true);
        assert!(r.anti_alias_active());
        r.set_rates(48000, 96000);
        assert!(!r.anti_alias_active());
        r.set_rates(48000, 48000);
        assert!(!r.anti_alias_active());
        r.set_rates(192000, 44100);
        assert!(r.anti_alias_active());
        r.set_anti_alias(false);
        assert!(!r.anti_alias_active());
    }

    #[test]
    fn anti_alias_filter_is_continuous_across_blocks() {
        let src: Vec<f32> = (0..1024)
            .map(|i| (i as f32 * 0.11).sin() * 0.4 + (i as f32 * 0.37).sin() * 0.2)
            .collect();
        let mut one = LinearResampler::new(96000, 48000);
        one.set_anti_alias(true);
        let whole = one.process_vec(&src, 2048);

        let mut split = LinearResampler::new(96000, 48000);
        split.set_anti_alias(true);
        let mut parts = Vec::new();
        for chunk in src.chunks(61) {
            let mut dst = vec![0.0; 128];
            let n = split.process(chunk, &mut dst);
            parts.extend_from_slice(&dst[..n]);
        }
        assert_eq!(whole.len(), parts.len());
        for (i, (a, b)) in whole.iter().zip(parts.iter()).enumerate() {
            assert!((a - b).abs() < 1e-4, "boundary sample {i}: {a} != {b}");
        }
    }

    #[test]
    fn zero_rate_falls_back_to_unity() {
        let r = LinearResampler::new(48000, 0);
        assert!((r.step() - 1.0).abs() < f64::EPSILON);
    }
}
