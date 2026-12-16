use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

#[derive(Debug)]
pub struct LevelMeterProcessor {
    peak: AtomicU32,
    rms_acc: AtomicU32,
    count: AtomicU32,
    clipped: AtomicBool,
}

impl LevelMeterProcessor {
    pub fn new() -> Self {
        Self {
            peak: AtomicU32::new(0),
            rms_acc: AtomicU32::new(0),
            count: AtomicU32::new(0),
            clipped: AtomicBool::new(false),
        }
    }
    pub fn process(&self, samples: &[f32]) {
        let mut peak = 0f32;
        // Accumulate in f64 so squaring f32::MAX cannot overflow to infinity.
        let mut sumsq = 0f64;
        for &raw in samples {
            let s = if raw.is_finite() { raw } else { 0.0 };
            let a = s.abs();
            if a > peak {
                peak = a;
            }
            if a >= 1.0 {
                self.clipped.store(true, Ordering::Relaxed);
            }
            sumsq += (s as f64) * (s as f64);
        }
        self.peak.store(peak.to_bits(), Ordering::Relaxed);
        let n = samples.len() as f64;
        let rms = if n > 0.0 {
            let rms = (sumsq / n).sqrt() as f32;
            if rms.is_finite() {
                rms
            } else {
                0.0
            }
        } else {
            0.0
        };
        self.rms_acc.store(rms.to_bits(), Ordering::Relaxed);
        self.count.store(samples.len() as u32, Ordering::Relaxed);
    }
    pub fn peak(&self) -> f32 {
        f32::from_bits(self.peak.load(Ordering::Relaxed))
    }
    pub fn rms(&self) -> f32 {
        f32::from_bits(self.rms_acc.load(Ordering::Relaxed))
    }
    pub fn clipped(&self) -> bool {
        self.clipped.load(Ordering::Relaxed)
    }
    pub fn reset_clip(&self) {
        self.clipped.store(false, Ordering::Relaxed);
    }
}
impl Default for LevelMeterProcessor {
    fn default() -> Self {
        Self::new()
    }
}
