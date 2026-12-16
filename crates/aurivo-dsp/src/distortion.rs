//! Distortion effects: tanh soft clipping, hard clipping, fuzz and
//! bitcrushing (sample-and-hold decimation + quantization), with a post-tone
//! filter and wet/dry mix. All parameters live in a shared handle.

use crate::rt_param::{try_snapshot, try_update, RtParam};
use crate::validate::{safe_bit_depth, safe_db, safe_downsample, safe_unit};
use std::sync::{Arc, Mutex};

#[inline]
fn finite(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

#[derive(Debug, Clone)]
pub struct DistortionParams {
    pub mode: i32,
    pub drive_db: f32,
    pub tone: f32,
    pub mix: f32,
    pub downsample: f32,
    pub bit_depth: f32,
}

impl Default for DistortionParams {
    fn default() -> Self {
        Self {
            mode: 0,
            drive_db: 12.0,
            tone: 0.6,
            mix: 0.5,
            downsample: 1.0,
            bit_depth: 8.0,
        }
    }
}

#[derive(Debug)]
pub struct Distortion {
    params: RtParam<DistortionParams>,
    hold_counter: f32,
    held: f32,
    tone_state: f32,
    bypass: bool,
}

impl Distortion {
    pub fn new(sample_rate: u32) -> Self {
        Self::with_params(sample_rate, DistortionParams::default())
    }

    pub fn with_params(_sample_rate: u32, params: DistortionParams) -> Self {
        Self {
            params: RtParam::new(Arc::new(Mutex::new(params.clone())), params),
            hold_counter: 0.0,
            held: 0.0,
            tone_state: 0.0,
            bypass: false,
        }
    }

    pub fn shared(sample_rate: u32) -> (Self, Arc<Mutex<DistortionParams>>) {
        let dist = Self::new(sample_rate);
        let handle = dist.params.handle();
        (dist, handle)
    }

    pub fn from_shared(handle: Arc<Mutex<DistortionParams>>, sample_rate: u32) -> Self {
        let params = Self::snapshot(&handle);

        let _ = sample_rate;

        Self {
            params: RtParam::new(handle, params),

            hold_counter: 0.0,

            held: 0.0,

            tone_state: 0.0,

            bypass: false,
        }
    }

    pub fn rebuild_at_rate(&self, sample_rate: u32) -> Self {
        Self::from_shared(self.params.handle(), sample_rate)
    }

    pub fn set_bypass(&mut self, bypass: bool) {
        self.bypass = bypass;
    }

    pub fn is_bypassed(&self) -> bool {
        self.bypass
    }

    pub fn reset(&mut self) {
        self.hold_counter = 0.0;
        self.held = 0.0;
        self.tone_state = 0.0;
    }

    pub fn snapshot(handle: &Arc<Mutex<DistortionParams>>) -> DistortionParams {
        try_snapshot(handle, DistortionParams::default())
    }

    pub fn update(handle: &Arc<Mutex<DistortionParams>>, params: DistortionParams) {
        try_update(handle, params);
    }

    pub fn skipped_polls(&self) -> u64 {
        self.params.skipped()
    }

    fn shape(x: f32, mode: i32) -> f32 {
        match mode {
            1 => x.clamp(-1.0, 1.0),
            2 => {
                let a = x.abs();
                if a < 1e-9 {
                    0.0
                } else {
                    x.signum() * (1.0 - (-4.0 * a).exp())
                }
            }
            _ => x.tanh(),
        }
    }

    pub fn process(&mut self, samples: &mut [f32]) {
        if self.bypass {
            return;
        }
        let (mode, drive_db, tone, mix, downsample, bit_depth) = {
            let p = self.params.poll();
            (p.mode, p.drive_db, p.tone, p.mix, p.downsample, p.bit_depth)
        };
        let drive = 10f32.powf(safe_db(drive_db).clamp(-12.0, 36.0) / 20.0);
        let mix = safe_unit(mix);
        let steps = (2f32.powf(safe_bit_depth(bit_depth) - 1.0)).max(1.0);
        let hold = safe_downsample(downsample);
        let tone = safe_unit(tone);
        let alpha = 0.05 + 0.94 * tone;

        for sample in samples.iter_mut() {
            let dry = finite(*sample);
            // The shapers saturate long before this bound, so clamping here
            // only tames overflow from extreme inputs and keeps the bitcrusher
            // quantisation finite.
            let mut wet = (dry * drive).clamp(-1.0e6, 1.0e6);

            if hold > 1.0 {
                self.hold_counter += 1.0;
                if !self.hold_counter.is_finite() {
                    self.hold_counter = 0.0;
                }
                if self.hold_counter >= hold {
                    self.hold_counter -= hold;
                    self.held = wet;
                }
                wet = finite(self.held);
            }

            wet = (wet * steps).round() / steps;
            wet = Self::shape(wet, mode) / drive.max(1.0).sqrt();

            self.tone_state = alpha * wet + (1.0 - alpha) * finite(self.tone_state);
            if !self.tone_state.is_finite() {
                self.tone_state = 0.0;
            }
            wet = self.tone_state;

            *sample = finite((1.0 - mix) * dry + mix * wet);
        }
    }
}
