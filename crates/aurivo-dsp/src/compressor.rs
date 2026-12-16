use crate::denormal::flush;
use crate::validate::{envelope_coefficient, safe_db, safe_ratio};

#[inline]
fn finite(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

#[derive(Debug, Clone)]
pub struct Compressor {
    pub threshold_db: f32,
    pub ratio: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    pub makeup_db: f32,
    envelope: f32,
    sample_rate: f32,
    bypass: bool,
}

impl Compressor {
    pub fn new(
        threshold_db: f32,
        ratio: f32,
        attack_ms: f32,
        release_ms: f32,
        makeup_db: f32,
        sample_rate: f32,
    ) -> Self {
        Self {
            threshold_db,
            ratio,
            attack_ms,
            release_ms,
            makeup_db,
            envelope: 0.0,
            sample_rate,
            bypass: false,
        }
    }
    pub fn set_bypass(&mut self, b: bool) {
        self.bypass = b;
    }
    pub fn is_bypassed(&self) -> bool {
        self.bypass
    }
    pub fn rebuild_at_rate(&self, sample_rate: u32) -> Self {
        Self::new(
            self.threshold_db,
            self.ratio,
            self.attack_ms,
            self.release_ms,
            self.makeup_db,
            sample_rate as f32,
        )
    }
    pub fn process(&mut self, samples: &mut [f32]) {
        if self.bypass {
            return;
        }
        let thr = (10f32.powf(safe_db(self.threshold_db) / 20.0)).max(1e-6);
        let makeup = 10f32.powf(safe_db(self.makeup_db) / 20.0);
        let ratio = safe_ratio(self.ratio) as f64;
        // Exponent is always <= 0 (ratio >= 1), so the gain form
        // (env / thr)^(1/ratio - 1) can never overflow, even for f32::MAX.
        let exponent = 1.0 / ratio - 1.0;
        let attack = envelope_coefficient(self.sample_rate, self.attack_ms);
        let release = envelope_coefficient(self.sample_rate, self.release_ms);
        for s in samples.iter_mut() {
            let input = finite(*s);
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
            let gain = if self.envelope > thr {
                let compressed = (self.envelope as f64 / thr as f64).powf(exponent);
                compressed.clamp(0.0, 1.0) as f32
            } else {
                1.0
            };
            let out = input * gain * makeup;
            *s = finite(out);
        }
    }
}
