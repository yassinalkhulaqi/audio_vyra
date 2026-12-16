//! Lightweight peak limiter for the master output.
//!
//! A feed-forward envelope detector tracks the recent peak. When the signal
//! exceeds the ceiling the processor applies a smooth gain reduction with a
//! short attack and a longer release. It is not a brick-wall look-ahead
//! limiter, but it prevents the obvious clipping introduced by reverb tails,
//! resonance and stacked distortion without adding latency.

use crate::denormal::flush;
use crate::validate::{safe_db, safe_ms, safe_unit};

#[inline]
fn finite(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

#[derive(Debug, Clone)]
pub struct LimiterParams {
    pub threshold_db: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub ceiling: f32,
}

impl Default for LimiterParams {
    fn default() -> Self {
        Self {
            threshold_db: -3.0,
            attack_ms: 2.0,
            release_ms: 120.0,
            ceiling: 0.98,
        }
    }
}

#[derive(Debug)]
pub struct PeakLimiter {
    params: LimiterParams,
    envelope: f32,
    gain: f32,
    sample_rate: f32,
    bypass: bool,
    /// Optional look-ahead window in samples. `0` keeps the original
    /// zero-latency feed-forward path bit-identical.
    lookahead_samples: usize,
    /// Preallocated delay line for the look-ahead path; never allocates in `process`.
    delay: Vec<f32>,
    write: usize,
    /// Slowly-decaying running peak for the look-ahead path.
    peak_hold: f32,
}

impl PeakLimiter {
    pub fn new(sample_rate: u32) -> Self {
        Self::with_params(sample_rate, LimiterParams::default())
    }

    pub fn with_params(sample_rate: u32, params: LimiterParams) -> Self {
        Self {
            params,
            envelope: 0.0,
            gain: 1.0,
            sample_rate: sample_rate.max(1) as f32,
            bypass: false,
            lookahead_samples: 0,
            delay: Vec::new(),
            write: 0,
            peak_hold: 0.0,
        }
    }

    /// Look-ahead window in milliseconds. `0` disables look-ahead (original
    /// zero-latency behaviour). Larger values add `ms` of latency but let gain
    /// reduction start *before* a peak, avoiding hard-clipping artefacts; the
    /// output ceiling is still never exceeded. Rebuilds the delay line; the
    /// name and chain position are unchanged. Non-finite/negative → 0.
    pub fn set_lookahead_ms(&mut self, ms: f32) {
        let ms = safe_ms(ms);
        let samples = (self.sample_rate * ms / 1000.0) as usize;
        if samples != self.lookahead_samples {
            self.lookahead_samples = samples;
            self.delay = vec![0.0; samples];
            self.write = 0;
            self.peak_hold = 0.0;
        }
    }

    /// Current look-ahead window in samples (`0` = disabled).
    pub fn lookahead_samples(&self) -> usize {
        self.lookahead_samples
    }

    /// Added latency in milliseconds introduced by look-ahead.
    pub fn added_latency_ms(&self) -> f32 {
        self.lookahead_samples as f32 / self.sample_rate * 1000.0
    }

    pub fn set_params(&mut self, params: LimiterParams) {
        self.params = params;
    }

    pub fn params(&self) -> &LimiterParams {
        &self.params
    }

    pub fn rebuild_at_rate(&self, sample_rate: u32) -> Self {
        let mut rebuilt = Self::with_params(sample_rate, self.params.clone());
        rebuilt.bypass = self.bypass;
        // Preserve the configured look-ahead window, rescaled to the new rate.
        rebuilt.set_lookahead_ms(self.added_latency_ms());
        rebuilt
    }

    pub fn set_bypass(&mut self, bypass: bool) {
        self.bypass = bypass;
    }

    pub fn is_bypassed(&self) -> bool {
        self.bypass
    }

    pub fn reset(&mut self) {
        self.envelope = 0.0;
        self.gain = 1.0;
        self.write = 0;
        self.peak_hold = 0.0;
        self.delay.fill(0.0);
    }

    pub fn gain_reduction_db(&self) -> f32 {
        20.0 * self.gain.max(1e-6).log10()
    }

    pub fn process(&mut self, samples: &mut [f32]) {
        if self.bypass {
            return;
        }
        let threshold = 10f32.powf(safe_db(self.params.threshold_db) / 20.0);
        let ceiling = safe_unit(self.params.ceiling).clamp(0.1, 1.0);
        let attack = envelope_coefficient(self.sample_rate, self.params.attack_ms);
        let release = envelope_coefficient(self.sample_rate, self.params.release_ms);

        // Optional brick-wall look-ahead path: emit a `lookahead`-delayed
        // signal, compute gain reduction from peaks seen ahead in time, and
        // clamp to the ceiling. Never exceeds `ceiling`. No allocation.
        if self.lookahead_samples > 0 {
            for sample in samples.iter_mut() {
                let input = finite(*sample);
                let delayed = finite(self.delay[self.write]);
                self.delay[self.write] = input;
                self.write = (self.write + 1) % self.delay.len();

                self.peak_hold = finite(self.peak_hold).max(input.abs());
                let wanted = if self.peak_hold > threshold {
                    threshold / self.peak_hold
                } else {
                    1.0
                };
                let ceiling_gain = (ceiling / threshold).min(1.0);
                let wanted = wanted.min(ceiling_gain);
                let coeff = if wanted < self.gain { attack } else { release };
                self.gain = flush(coeff * self.gain + (1.0 - coeff) * wanted);
                if !self.gain.is_finite() {
                    self.gain = 1.0;
                }
                self.peak_hold *= 0.999;

                *sample = flush((delayed * self.gain).clamp(-ceiling, ceiling));
            }
            return;
        }

        for sample in samples.iter_mut() {
            let input = finite(*sample);
            let level = input.abs();
            let coeff = if level > self.envelope {
                attack
            } else {
                release
            };
            self.envelope = flush(coeff * self.envelope + (1.0 - coeff) * level);
            if !self.envelope.is_finite() {
                self.envelope = 0.0;
            }

            let target = if self.envelope > threshold {
                threshold / self.envelope
            } else {
                1.0
            };
            let smoothing = if target < self.gain { attack } else { release };
            self.gain = smoothing * self.gain + (1.0 - smoothing) * target;
            self.gain = flush(self.gain);
            if !self.gain.is_finite() {
                self.gain = 1.0;
            }

            let limited = input * self.gain;
            *sample = limited.clamp(-ceiling, ceiling);
        }
    }
}

fn envelope_coefficient(sample_rate: f32, ms: f32) -> f32 {
    let ms = safe_ms(ms);
    if ms <= 0.0 {
        0.0
    } else {
        (-1.0 / (sample_rate * ms / 1000.0)).exp()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak(buf: &[f32]) -> f32 {
        buf.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    }

    #[test]
    fn limits_loud_signal() {
        let mut limiter = PeakLimiter::new(48000);
        let mut buf = vec![2.0f32; 4800];
        limiter.process(&mut buf);
        assert!(peak(&buf) <= 0.99);
    }

    #[test]
    fn leaves_quiet_signal_alone() {
        let mut limiter = PeakLimiter::new(48000);
        let mut buf = vec![0.05f32; 1024];
        limiter.process(&mut buf);
        assert!((buf[1023] - 0.05).abs() < 1e-4);
    }

    #[test]
    fn releases_after_loud_transient() {
        let mut limiter = PeakLimiter::new(48000);
        let mut loud = vec![3.0f32; 480];
        limiter.process(&mut loud);
        assert!(limiter.gain_reduction_db() < 0.0);
        let mut quiet = vec![0.0f32; 24000];
        limiter.process(&mut quiet);
        assert!(limiter.gain_reduction_db() > -0.5);
    }

    #[test]
    fn bypass_is_transparent() {
        let mut limiter = PeakLimiter::new(48000);
        limiter.set_bypass(true);
        let mut buf = vec![3.0f32; 64];
        let before = buf.clone();
        limiter.process(&mut buf);
        assert_eq!(buf, before);
    }

    #[test]
    fn hostile_parameters_stay_finite() {
        let mut limiter = PeakLimiter::with_params(
            48000,
            LimiterParams {
                threshold_db: f32::NAN,
                attack_ms: -1.0,
                release_ms: f32::INFINITY,
                ceiling: f32::NAN,
            },
        );
        let mut buf = vec![f32::MAX / 4.0; 32];
        limiter.process(&mut buf);
        assert!(buf.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn reset_restores_unity_gain() {
        let mut limiter = PeakLimiter::new(48000);
        let mut buf = vec![4.0f32; 1000];
        limiter.process(&mut buf);
        limiter.reset();
        assert_eq!(limiter.gain_reduction_db(), 0.0);
    }

    #[test]
    fn many_blocks_do_not_drift() {
        let mut limiter = PeakLimiter::new(48000);
        for _ in 0..100 {
            let mut buf = vec![0.2f32; 128];
            limiter.process(&mut buf);
            assert!(buf.iter().all(|v| v.is_finite()));
        }
    }

    // ---- optional look-ahead path ----

    #[test]
    fn lookahead_disabled_is_zero_latency_and_bit_identical() {
        let mut a = PeakLimiter::new(48000);
        let mut b = PeakLimiter::new(48000);
        b.set_lookahead_ms(0.0);
        let signal: Vec<f32> = (0..512).map(|i| (i as f32 * 0.1).sin() * 2.0).collect();
        let mut buf_a = signal.clone();
        let mut buf_b = signal.clone();
        a.process(&mut buf_a);
        b.process(&mut buf_b);
        assert_eq!(buf_a, buf_b);
        assert_eq!(a.lookahead_samples(), 0);
        assert_eq!(a.added_latency_ms(), 0.0);
    }

    #[test]
    fn lookahead_adds_expected_latency_and_delays_output() {
        let mut limiter = PeakLimiter::new(48_000);
        limiter.set_lookahead_ms(1.0); // 48 samples @ 48kHz
        assert_eq!(limiter.lookahead_samples(), 48);
        assert!((limiter.added_latency_ms() - 1.0).abs() < 1e-3);

        // Quiet signal passes through after exactly `lookahead` samples delay.
        let mut buf = vec![0.0f32; 256];
        buf[0] = 0.5;
        limiter.process(&mut buf);
        // The impulse is emitted at index == lookahead_samples (not reduced).
        assert!((buf[48] - 0.5).abs() < 1e-3, "impulse at {}", buf[48]);
    }

    #[test]
    fn lookahead_never_exceeds_ceiling_and_stays_finite() {
        let mut limiter = PeakLimiter::new(48_000);
        limiter.set_lookahead_ms(5.0);
        let ceiling = limiter.params().ceiling.clamp(0.1, 1.0);
        let mut buf: Vec<f32> = (0..4800).map(|i| (i as f32 * 0.3).sin() * 4.0).collect();
        limiter.process(&mut buf);
        assert!(buf.iter().all(|v| v.is_finite()));
        assert!(buf.iter().all(|v| v.abs() <= ceiling + 1e-6));
    }

    #[test]
    fn lookahead_survives_hostile_params_and_nan() {
        let mut limiter = PeakLimiter::with_params(
            48_000,
            LimiterParams {
                threshold_db: f32::NAN,
                attack_ms: -1.0,
                release_ms: f32::INFINITY,
                ceiling: f32::NAN,
            },
        );
        limiter.set_lookahead_ms(f32::NAN); // -> 0
        limiter.set_lookahead_ms(2.0);
        let mut buf = vec![f32::MAX / 4.0; 256];
        buf[10] = f32::NAN;
        buf[20] = f32::INFINITY;
        limiter.process(&mut buf);
        assert!(buf.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn lookahead_reset_clears_delay_line() {
        let mut limiter = PeakLimiter::new(48_000);
        limiter.set_lookahead_ms(1.0);
        let mut buf = vec![1.0f32; 128];
        limiter.process(&mut buf);
        limiter.reset();
        let mut silent = vec![0.0f32; 128];
        limiter.process(&mut silent);
        assert!(silent.iter().all(|v| v.abs() < 1e-6));
    }

    #[test]
    fn rebuild_at_rate_preserves_lookahead_and_bypass() {
        let mut limiter = PeakLimiter::new(48_000);
        limiter.set_lookahead_ms(5.0); // 240 samples @ 48k
        limiter.set_bypass(true);
        let rebuilt = limiter.rebuild_at_rate(96_000);
        assert!(rebuilt.is_bypassed());
        // Same window in ms rescaled to the new rate.
        assert!((rebuilt.added_latency_ms() - 5.0).abs() < 0.1);
    }
}
