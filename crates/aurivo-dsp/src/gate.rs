use crate::denormal::flush;
use crate::validate::{envelope_coefficient, safe_db};

#[inline]
fn finite(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

#[derive(Debug, Clone)]
pub struct NoiseGate {
    pub threshold_db: f32,
    pub attack_ms: f32,
    pub release_ms: f32,
    envelope: f32,
    sample_rate: f32,
    bypass: bool,
}

impl NoiseGate {
    pub fn new(threshold_db: f32, attack_ms: f32, release_ms: f32, sample_rate: f32) -> Self {
        Self {
            threshold_db,
            attack_ms,
            release_ms,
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
            self.attack_ms,
            self.release_ms,
            sample_rate as f32,
        )
    }
    pub fn process(&mut self, samples: &mut [f32]) {
        if self.bypass {
            return;
        }
        let thr = 10f32.powf(safe_db(self.threshold_db) / 20.0);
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
            *s = if self.envelope < thr { 0.0 } else { input };
        }
    }
}
