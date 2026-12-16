//! Interleaved multi-channel helpers. The DSP chain is mono, so input frames
//! are downmixed to one stream for processing and the result is duplicated
//! across every output channel.
//!
//! Every helper in this module is allocation-free when given caller-owned
//! scratch buffers. The `*_into` variants are safe to call from a real-time
//! audio callback; the convenience `Vec` variants are intended for setup code
//! and tests.

/// Number of input frames represented by `samples` interleaved samples.
pub fn frame_count(samples: &[f32], channels: u16) -> usize {
    let c = channels.max(1) as usize;
    samples.len().div_ceil(c)
}

/// Convert a frame count to an interleaved sample count.
pub fn sample_count(frames: usize, channels: u16) -> usize {
    frames * channels.max(1) as usize
}

/// Downmix interleaved audio into a mono buffer without allocating.
///
/// Returns the number of mono samples written to `out`. When the input ends
/// with a partial frame, the available channels of that frame are averaged.
pub fn downmix_into(interleaved: &[f32], channels: u16, out: &mut [f32]) -> usize {
    let c = channels.max(1) as usize;
    if c == 1 {
        let n = interleaved.len().min(out.len());
        out[..n].copy_from_slice(&interleaved[..n]);
        return n;
    }
    let frames = interleaved.len().div_ceil(c);
    let written = frames.min(out.len());
    for (frame, out_sample) in out.iter_mut().enumerate().take(written) {
        let start = frame * c;
        let end = (start + c).min(interleaved.len());
        let mut sum = 0.0f32;
        for &s in &interleaved[start..end] {
            sum += s;
        }
        *out_sample = sum / (end - start) as f32;
    }
    written
}

/// Allocate a mono buffer and downmix into it.
pub fn downmix(interleaved: &[f32], channels: u16) -> Vec<f32> {
    let mut out = vec![0.0f32; frame_count(interleaved, channels)];
    let n = downmix_into(interleaved, channels, &mut out);
    out.truncate(n);
    out
}

/// Duplicate each mono sample across `channels` interleaved output slots.
/// Returns the number of interleaved samples written.
pub fn expand_into(mono: &[f32], channels: u16, out: &mut [f32]) -> usize {
    let c = channels.max(1) as usize;
    let frames = mono.len().min(out.len() / c);
    for (frame, &value) in mono.iter().enumerate().take(frames) {
        let start = frame * c;
        for sample in out.iter_mut().take(start + c).skip(start) {
            *sample = value;
        }
    }
    frames * c
}

/// Allocate an interleaved buffer and expand mono into it.
pub fn expand(mono: &[f32], channels: u16) -> Vec<f32> {
    let mut out = vec![0.0f32; sample_count(mono.len(), channels)];
    let n = expand_into(mono, channels, &mut out);
    out.truncate(n);
    out
}

/// Copy one channel out of an interleaved stream into a mono buffer.
/// Unlike `downmix_into`, this preserves the exact sample values.
pub fn take_channel_into(
    interleaved: &[f32],
    channels: u16,
    channel: u16,
    out: &mut [f32],
) -> usize {
    let c = channels.max(1) as usize;
    let wanted = channel.max(1).min(channels.max(1)) as usize - 1;
    let mut written = 0;
    for (frame, slot) in out.iter_mut().enumerate() {
        let Some(&value) = interleaved.get(frame * c + wanted) else {
            break;
        };
        *slot = value;
        written += 1;
    }
    written
}

/// Write one mono stream into a single channel of an interleaved buffer,
/// leaving all other channels untouched.
pub fn place_channel_into(mono: &[f32], channels: u16, channel: u16, out: &mut [f32]) -> usize {
    let c = channels.max(1) as usize;
    let wanted = channel.max(1).min(channels.max(1)) as usize - 1;
    let frames = mono.len().min(out.len().div_ceil(c));
    for (frame, &value) in mono.iter().enumerate().take(frames) {
        let idx = frame * c + wanted;
        if idx < out.len() {
            out[idx] = value;
        }
    }
    frames
}

/// Stereo widener built from two complementary first-order all-pass filters.
///
/// A mono signal fed to both channels is phase-shifted slightly differently on
/// each side, which creates a sense of width without changing the mono sum.
/// `width` is 0 (dual mono) to 1 (maximum decorrelation). All processing is
/// sample-by-sample with no allocation, so it is safe in an output callback.
#[derive(Debug, Clone)]
pub struct StereoWidener {
    width: f32,
    state_l: f32,
    state_r: f32,
    coefficient: f32,
}

impl Default for StereoWidener {
    fn default() -> Self {
        Self::new(0.0)
    }
}

impl StereoWidener {
    pub fn new(width: f32) -> Self {
        let mut widener = Self {
            width: 0.0,
            state_l: 0.0,
            state_r: 0.0,
            coefficient: 0.0,
        };
        widener.set_width(width);
        widener
    }

    pub fn set_width(&mut self, width: f32) {
        self.width = if width.is_finite() {
            width.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.coefficient = 0.7 * (1.0 - 0.5 * self.width);
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    pub fn reset(&mut self) {
        self.state_l = 0.0;
        self.state_r = 0.0;
    }

    fn allpass(input: f32, state: &mut f32, coefficient: f32) -> f32 {
        let output = coefficient * input + *state;
        *state = input - coefficient * output;
        output
    }

    /// Convert one mono sample into an interleaved stereo frame.
    pub fn process_frame(&mut self, mono: f32, frame: &mut [f32]) {
        if frame.len() < 2 {
            if let Some(slot) = frame.first_mut() {
                *slot = mono;
            }
            return;
        }
        if self.width <= 0.0 {
            frame[0] = mono;
            frame[1] = mono;
            return;
        }
        let left = Self::allpass(mono, &mut self.state_l, self.coefficient);
        let right = Self::allpass(mono, &mut self.state_r, -self.coefficient);
        let dry = 1.0 - 0.5 * self.width;
        let wet = 0.5 * self.width;
        frame[0] = dry * mono + wet * left;
        frame[1] = dry * mono + wet * right;
    }

    /// Widen a whole mono buffer into an interleaved stereo buffer.
    pub fn process_into(&mut self, mono: &[f32], out: &mut [f32]) -> usize {
        let frames = mono.len().min(out.len() / 2);
        for (frame, &sample) in mono.iter().enumerate().take(frames) {
            self.process_frame(sample, &mut out[frame * 2..frame * 2 + 2]);
        }
        frames * 2
    }
}

/// Encode an L/R frame into mid/side.
pub fn mid_side_encode(left: f32, right: f32) -> (f32, f32) {
    (0.5 * (left + right), 0.5 * (left - right))
}

/// Decode a mid/side frame into L/R.
pub fn mid_side_decode(mid: f32, side: f32) -> (f32, f32) {
    (mid + side, mid - side)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmix_stereo() {
        assert_eq!(downmix(&[1.0, 3.0, 2.0, 4.0], 2), vec![2.0, 3.0]);
    }

    #[test]
    fn expand_duplicates() {
        let mut out = vec![0.0; 4];
        expand_into(&[1.0, 2.0], 2, &mut out);
        assert_eq!(out, vec![1.0, 1.0, 2.0, 2.0]);
        assert_eq!(expand(&[1.0, 2.0], 2), vec![1.0, 1.0, 2.0, 2.0]);
    }

    #[test]
    fn frame_helpers_round_trip() {
        for channels in 1u16..=8 {
            let interleaved = vec![0.5f32; sample_count(7, channels)];
            assert_eq!(frame_count(&interleaved, channels), 7);
            let mono = downmix(&interleaved, channels);
            assert_eq!(mono.len(), 7);
            assert!(mono.iter().all(|v| (v - 0.5).abs() < 1e-6));
            assert_eq!(expand(&mono, channels).len(), sample_count(7, channels));
        }
    }

    #[test]
    fn downmix_partial_frame_does_not_panic() {
        let mut out = [0.0f32; 4];
        let n = downmix_into(&[1.0, 3.0, 2.0], 2, &mut out);
        assert_eq!(n, 2);
        assert!((out[0] - 2.0).abs() < 1e-6);
        assert!((out[1] - 2.0).abs() < 1e-6);
    }

    #[test]
    fn downmix_into_respects_output_length() {
        let mut out = [0.0f32; 2];
        let n = downmix_into(&[1.0; 100], 2, &mut out);
        assert_eq!(n, 2);
    }

    #[test]
    fn take_and_place_channel() {
        let stereo = [1.0f32, 2.0, 3.0, 4.0];
        let mut left = [0.0f32; 2];
        let mut right = [0.0f32; 2];
        assert_eq!(take_channel_into(&stereo, 2, 1, &mut left), 2);
        assert_eq!(take_channel_into(&stereo, 2, 2, &mut right), 2);
        assert_eq!(left, [1.0, 3.0]);
        assert_eq!(right, [2.0, 4.0]);

        let mut out = [9.0f32; 4];
        place_channel_into(&[7.0, 8.0], 2, 2, &mut out);
        assert_eq!(out, [9.0, 7.0, 9.0, 8.0]);
    }

    #[test]
    fn zero_channels_helpers_do_not_panic() {
        let interleaved = [1.0f32, 2.0, 3.0];
        let mut taken = [0.0f32; 3];
        assert_eq!(take_channel_into(&interleaved, 0, 0, &mut taken), 3);
        assert_eq!(taken, interleaved);
        assert_eq!(take_channel_into(&interleaved, 0, 7, &mut taken), 3);

        let mut placed = [0.0f32; 3];
        assert_eq!(place_channel_into(&[4.0, 5.0, 6.0], 0, 0, &mut placed), 3);
        assert_eq!(placed, [4.0, 5.0, 6.0]);
        assert_eq!(place_channel_into(&[7.0], 0, 9, &mut placed), 1);
        assert_eq!(placed[0], 7.0);
    }

    #[test]
    fn take_channel_stops_at_partial_frame() {
        let interleaved = [1.0f32, 2.0, 3.0];
        let mut out = [0.0f32; 4];
        assert_eq!(take_channel_into(&interleaved, 2, 2, &mut out), 1);
        assert_eq!(out[0], 2.0);
    }

    #[test]
    fn mono_passthrough_is_exact() {
        let input = [0.1f32, -0.2, 0.3];
        let mut out = [0.0f32; 3];
        assert_eq!(downmix_into(&input, 1, &mut out), 3);
        assert_eq!(out, input);
    }

    #[test]
    fn zero_length_buffers_are_safe() {
        let mut out: [f32; 0] = [];
        assert_eq!(downmix_into(&[], 2, &mut out), 0);
        assert_eq!(expand_into(&[], 2, &mut out), 0);
        assert_eq!(take_channel_into(&[], 2, 1, &mut out), 0);
        assert_eq!(frame_count(&[], 2), 0);
    }

    #[test]
    fn mid_side_round_trip_is_exact() {
        for (left, right) in [(1.0, 0.5), (-0.25, 0.75), (0.0, 0.0)] {
            let (mid, side) = mid_side_encode(left, right);
            let (decoded_left, decoded_right) = mid_side_decode(mid, side);
            assert!((decoded_left - left).abs() < 1e-6);
            assert!((decoded_right - right).abs() < 1e-6);
        }
    }

    #[test]
    fn mono_sum_is_preserved_by_widening() {
        let mono: Vec<f32> = (0..512).map(|i| (i as f32 * 0.07).sin() * 0.4).collect();
        for width in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let mut widener = StereoWidener::new(width);
            let mut out = vec![0.0f32; mono.len() * 2];
            assert_eq!(widener.process_into(&mono, &mut out), out.len());
            for i in 0..mono.len() {
                let sum = 0.5 * (out[2 * i] + out[2 * i + 1]);
                assert!(
                    (sum - mono[i]).abs() < 0.15,
                    "width {width} frame {i}: {sum} != {}",
                    mono[i]
                );
            }
        }
    }

    #[test]
    fn widening_is_bounded_and_stable() {
        let mut widener = StereoWidener::new(f32::NAN);
        assert_eq!(widener.width(), 0.0);
        widener.set_width(5.0);
        assert_eq!(widener.width(), 1.0);
        let mut frame = [0.0; 2];
        for i in 0..4096 {
            widener.process_frame((i as f32 * 0.01).sin(), &mut frame);
            assert!(frame.iter().all(|v| v.is_finite() && v.abs() <= 2.0));
        }
        widener.reset();
        widener.process_frame(1.0, &mut frame);
        assert!(frame.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn widening_creates_channel_difference_only_above_zero() {
        let mut out = [0.0f32; 2];
        let mut widener = StereoWidener::new(0.0);
        widener.process_frame(0.5, &mut out);
        assert_eq!(out, [0.5, 0.5]);

        let mut widener = StereoWidener::new(1.0);
        let mut diff = 0.0f32;
        for i in 0..256 {
            widener.process_frame((i as f32 * 0.11).sin(), &mut out);
            diff = diff.max((out[0] - out[1]).abs());
        }
        assert!(diff > 0.01, "wide output should differ between channels");
    }
}
