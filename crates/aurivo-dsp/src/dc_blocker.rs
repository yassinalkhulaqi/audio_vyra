//! DC offset removal.
//!
//! A one-pole high-pass filter that tracks and subtracts any constant
//! (or slowly drifting) offset from the signal. DC offsets waste headroom,
//! trigger gates and compressors early and can make asymmetric waveforms
//! clip on one side first. The corner frequency is far below the audible
//! range, so musical content passes through untouched.

use crate::denormal::flush;

/// Default corner frequency in hertz. Low enough to keep a 20 Hz tone
/// essentially intact while removing offsets within a second or so.
pub const DEFAULT_CUTOFF_HZ: f32 = 10.0;

#[derive(Debug, Clone)]
pub struct DcBlocker {
    cutoff_hz: f32,
    coefficient: f32,
    last_input: f32,
    last_output: f32,
}

impl DcBlocker {
    pub fn new(cutoff_hz: f32) -> Self {
        let mut blocker = Self {
            cutoff_hz: DEFAULT_CUTOFF_HZ,
            coefficient: 0.0,
            last_input: 0.0,
            last_output: 0.0,
        };
        blocker.set_cutoff(cutoff_hz);
        blocker
    }

    pub fn cutoff_hz(&self) -> f32 {
        self.cutoff_hz
    }

    /// Corner frequency of the high-pass, clamped to a safe range.
    /// Recalculate with [`DcBlocker::prepare`] after changing the rate.
    pub fn set_cutoff(&mut self, cutoff_hz: f32) {
        self.cutoff_hz = if cutoff_hz.is_finite() {
            cutoff_hz.clamp(1.0, 40.0)
        } else {
            DEFAULT_CUTOFF_HZ
        };
    }

    /// Recompute the filter coefficient for a sample rate. Call once when
    /// the stream starts or the rate changes; cheap and allocation-free.
    pub fn prepare(&mut self, sample_rate: u32) {
        let sr = if sample_rate == 0 {
            48_000.0
        } else {
            sample_rate as f32
        };
        // One-pole high-pass: y[n] = x[n] - x[n-1] + R * y[n-1]
        // with R = exp(-2*pi*fc/sr) placing the -3 dB point at fc.
        self.coefficient = (-std::f32::consts::TAU * self.cutoff_hz / sr).exp();
    }

    /// Clear the filter state, e.g. after a seek or a device change.
    pub fn reset(&mut self) {
        self.last_input = 0.0;
        self.last_output = 0.0;
    }

    #[inline]
    pub fn process_sample(&mut self, input: f32) -> f32 {
        let output = input - self.last_input + self.coefficient * self.last_output;
        self.last_input = input;
        self.last_output = flush(output);
        self.last_output
    }

    pub fn process(&mut self, samples: &mut [f32]) {
        if self.coefficient == 0.0 {
            self.prepare(48_000);
        }
        for sample in samples {
            *sample = self.process_sample(*sample);
        }
    }
}

impl Default for DcBlocker {
    fn default() -> Self {
        Self::new(DEFAULT_CUTOFF_HZ)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: u32 = 48_000;

    fn settle(blocker: &mut DcBlocker, input: f32, seconds: f32) -> f32 {
        let frames = (SR as f32 * seconds) as usize;
        let mut last = 0.0;
        for _ in 0..frames {
            last = blocker.process_sample(input);
        }
        last
    }

    #[test]
    fn removes_constant_offset() {
        let mut blocker = DcBlocker::default();
        blocker.prepare(SR);
        let residue = settle(&mut blocker, 0.5, 2.0);
        assert!(residue.abs() < 1e-3, "residue was {}", residue);
    }

    #[test]
    fn passes_audible_tone_almost_unchanged() {
        let mut blocker = DcBlocker::default();
        blocker.prepare(SR);
        let mut peak = 0.0f32;
        for n in 0..SR {
            let x = (std::f32::consts::TAU * 440.0 * n as f32 / SR as f32).sin();
            peak = peak.max(blocker.process_sample(x).abs());
        }
        assert!(peak > 0.9, "440 Hz peak was {}", peak);
    }

    #[test]
    fn silence_stays_silent() {
        let mut blocker = DcBlocker::default();
        blocker.prepare(SR);
        for _ in 0..1000 {
            assert_eq!(blocker.process_sample(0.0), 0.0);
        }
    }

    #[test]
    fn output_is_always_finite_and_denormal_free() {
        let mut blocker = DcBlocker::default();
        blocker.prepare(SR);
        let mut buf = [1e-40, 0.25, -1e-40, 0.5, 0.0, -0.5];
        for _ in 0..100 {
            blocker.process(&mut buf);
        }
        for s in buf {
            assert!(s.is_finite());
            assert_eq!(s, flush(s));
        }
    }

    #[test]
    fn reset_clears_state() {
        let mut blocker = DcBlocker::default();
        blocker.prepare(SR);
        settle(&mut blocker, 1.0, 0.1);
        blocker.reset();
        assert_eq!(blocker.process_sample(0.0), 0.0);
    }

    #[test]
    fn cutoff_is_clamped_and_sanitised() {
        let mut blocker = DcBlocker::new(f32::NAN);
        assert_eq!(blocker.cutoff_hz(), DEFAULT_CUTOFF_HZ);
        blocker.set_cutoff(-5.0);
        assert_eq!(blocker.cutoff_hz(), 1.0);
        blocker.set_cutoff(1e9);
        assert_eq!(blocker.cutoff_hz(), 40.0);
    }
}
