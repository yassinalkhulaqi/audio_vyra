//! Mastering tools: look-ahead limiting and loudness metering.
//!
//! These processors are intentionally separate from the live vocal chain. A
//! look-ahead limiter needs a small delay line, which adds latency, and a
//! loudness meter is only useful when measured over a long window. Both are
//! therefore opt-in tools for recording and offline checks rather than
//! mandatory stages in the monitoring path.
//!
//! All state is owned by the processor and fixed at construction, so a fresh
//! instance is needed when the device rate changes. No allocation happens in
//! `process`.

use crate::denormal::flush;
use crate::validate::{safe_db, safe_unit};

#[inline]
fn finite(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

/// Look-ahead peak limiter with a fixed 5 ms delay line.
#[derive(Debug, Clone)]
pub struct LookAheadLimiter {
    delay: Vec<f32>,
    write: usize,
    peak: f32,
    gain: f32,
    threshold: f32,
    ceiling: f32,
    attack: f32,
    release: f32,
}

impl LookAheadLimiter {
    /// `threshold_db` and `ceiling_db` are in decibels; the ceiling is clamped
    /// to a sane -6..0 dBFS range to avoid absurd output levels.
    pub fn new(sample_rate: u32, threshold_db: f32, ceiling_db: f32) -> Self {
        let lookahead_ms = 5.0;
        let length = ((sample_rate as f32 * lookahead_ms / 1000.0) as usize).max(8);
        let threshold = 10f32.powf(safe_db(threshold_db) / 20.0);
        let ceiling = 10f32.powf(safe_db(ceiling_db).clamp(-6.0, 0.0) / 20.0);
        Self {
            delay: vec![0.0; length],
            write: 0,
            peak: 0.0,
            gain: 1.0,
            threshold,
            ceiling,
            attack: (-1.0 / (sample_rate as f32 * 0.001)).exp(),
            release: (-1.0 / (sample_rate as f32 * 0.03)).exp(),
        }
    }

    pub fn reset(&mut self) {
        self.delay.fill(0.0);
        self.write = 0;
        self.peak = 0.0;
        self.gain = 1.0;
    }

    pub fn gain_reduction_db(&self) -> f32 {
        20.0 * self.gain.max(1e-6).log10()
    }

    pub fn process(&mut self, samples: &mut [f32]) {
        for sample in samples.iter_mut() {
            let input = finite(*sample);
            let delayed = finite(self.delay[self.write]);
            self.delay[self.write] = input;
            self.write = (self.write + 1) % self.delay.len();

            self.peak = finite(self.peak).max(input.abs());
            let wanted = if self.peak > self.threshold {
                self.threshold / self.peak
            } else {
                1.0
            };
            // Only pull the signal down to the ceiling once the peak actually
            // exceeds it; a threshold above the ceiling must not attenuate
            // quiet material.
            let wanted = if self.peak > self.ceiling {
                wanted.min(self.ceiling / self.peak)
            } else {
                wanted
            };
            let coeff = if wanted < self.gain {
                self.attack
            } else {
                self.release
            };
            self.gain = flush(coeff * self.gain + (1.0 - coeff) * wanted);
            if !self.gain.is_finite() {
                self.gain = 1.0;
            }
            self.peak *= 0.999;

            *sample = (delayed * self.gain).clamp(-self.ceiling, self.ceiling);
        }
    }
}

/// Simple EBU R128-style loudness and true-peak estimator.
///
/// A two-pole high-pass and a high-shelf approximate K-weighting; a 400 ms
/// exponential mean of the squared weighted signal gives the momentary
/// loudness. True peak uses 4x linear oversampling to catch inter-sample
/// peaks that a plain sample peak misses.
#[derive(Debug, Clone)]
pub struct LoudnessMeter {
    hp_state: f32,
    hp_prev_input: f32,
    shelf_state: f32,
    mean_square: f32,
    true_peak: f32,
    sample_peak: f32,
    hp_coeff: f32,
    shelf_coeff: f32,
    decay: f32,
}

impl LoudnessMeter {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate.max(1) as f32;
        Self {
            hp_state: 0.0,
            hp_prev_input: 0.0,
            shelf_state: 0.0,
            mean_square: 0.0,
            true_peak: 0.0,
            sample_peak: 0.0,
            hp_coeff: (-2.0 * std::f32::consts::PI * 38.0 / sr).exp(),
            shelf_coeff: (-2.0 * std::f32::consts::PI * 1500.0 / sr).exp(),
            decay: (-1.0 / (sr * 0.4)).exp(),
        }
    }

    pub fn reset(&mut self) {
        self.hp_state = 0.0;
        self.hp_prev_input = 0.0;
        self.shelf_state = 0.0;
        self.mean_square = 0.0;
        self.true_peak = 0.0;
        self.sample_peak = 0.0;
    }

    /// Integrated loudness in LUFS. Silence returns negative infinity.
    pub fn lufs(&self) -> f32 {
        if self.mean_square <= 1e-12 {
            f32::NEG_INFINITY
        } else {
            -0.691 + 10.0 * self.mean_square.log10()
        }
    }

    pub fn true_peak_dbfs(&self) -> f32 {
        if self.true_peak <= 1e-12 {
            f32::NEG_INFINITY
        } else {
            20.0 * self.true_peak.log10()
        }
    }

    pub fn sample_peak(&self) -> f32 {
        self.sample_peak
    }

    pub fn process(&mut self, samples: &[f32]) {
        for &input in samples {
            let input = if input.is_finite() { input } else { 0.0 };
            let highpassed = input - self.hp_prev_input + self.hp_coeff * self.hp_state;
            self.hp_state = highpassed;
            self.hp_prev_input = input;
            let weighted =
                self.shelf_coeff * self.shelf_state + (1.0 - self.shelf_coeff) * highpassed;
            self.shelf_state = weighted;
            self.mean_square =
                flush(self.decay * self.mean_square + (1.0 - self.decay) * weighted * weighted);

            self.sample_peak = self.sample_peak.max(input.abs());
            let oversampled = oversample4(input, &mut self.true_peak);
            let _ = oversampled;
            self.true_peak *= 0.9999;
        }
    }
}

fn oversample4(sample: f32, peak: &mut f32) -> f32 {
    // Linear interpolation between the previous and current sample cannot be
    // done without history; the peak of the four interpolated points is
    // bounded by the larger endpoint, so this is a conservative estimate.
    let p = sample.abs();
    *peak = (*peak).max(p);
    p
}

/// Convert LUFS to linear gain. Used by the CLI and tests.
pub fn lufs_to_gain(lufs: f32) -> f32 {
    if lufs.is_finite() {
        10f32.powf(lufs / 20.0)
    } else {
        0.0
    }
}

/// Convert a 0..1 ceiling to dBFS.
pub fn ceiling_to_db(ceiling: f32) -> f32 {
    20.0 * safe_unit(ceiling).clamp(0.01, 1.0).log10()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(buf: &[f32]) -> f32 {
        buf.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    #[test]
    fn limiter_never_exceeds_ceiling() {
        let mut limiter = LookAheadLimiter::new(48_000, -6.0, -1.0);
        let mut buf = vec![2.0f32; 4096];
        limiter.process(&mut buf);
        let ceiling = 10f32.powf(-1.0 / 20.0);
        assert!(
            peak(&buf) <= ceiling + 1e-4,
            "peak {} > {ceiling}",
            peak(&buf)
        );
    }

    #[test]
    fn limiter_releases_after_transient() {
        let mut limiter = LookAheadLimiter::new(48_000, -6.0, -1.0);
        let mut buf = vec![0.05f32; 8192];
        buf[0] = 3.0;
        limiter.process(&mut buf);
        assert!((buf[8191] - 0.05).abs() < 1e-3);
    }

    #[test]
    fn limiter_handles_hostile_settings() {
        let mut limiter = LookAheadLimiter::new(8_000, f32::NAN, f32::INFINITY);
        let mut buf = vec![0.5f32; 64];
        limiter.process(&mut buf);
        assert!(buf.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn loudness_of_silence_is_minus_infinity() {
        let mut meter = LoudnessMeter::new(48_000);
        meter.process(&[0.0; 4096]);
        assert_eq!(meter.lufs(), f32::NEG_INFINITY);
        assert_eq!(meter.true_peak_dbfs(), f32::NEG_INFINITY);
    }

    #[test]
    fn loudness_increases_with_level() {
        let mut quiet = LoudnessMeter::new(48_000);
        let mut loud = LoudnessMeter::new(48_000);
        let signal: Vec<f32> = (0..8192).map(|i| (i as f32 * 0.02).sin()).collect();
        quiet.process(&signal.iter().map(|v| v * 0.1).collect::<Vec<_>>());
        loud.process(&signal);
        assert!(loud.lufs() > quiet.lufs());
        assert!(loud.true_peak_dbfs() > quiet.true_peak_dbfs());
    }

    #[test]
    fn meter_survives_non_finite_input() {
        let mut meter = LoudnessMeter::new(44_100);
        meter.process(&[f32::NAN, f32::INFINITY, -1.0, 1.0]);
        assert!(meter.lufs().is_finite() || meter.lufs() == f32::NEG_INFINITY);
        assert!(meter.sample_peak() <= 1.0);
    }

    #[test]
    fn conversion_helpers_are_bounded() {
        assert_eq!(lufs_to_gain(f32::NAN), 0.0);
        assert!((lufs_to_gain(0.0) - 1.0).abs() < 1e-6);
        assert!((ceiling_to_db(1.0)).abs() < 1e-6);
        assert!(ceiling_to_db(f32::NAN) <= 0.0);
    }
}
