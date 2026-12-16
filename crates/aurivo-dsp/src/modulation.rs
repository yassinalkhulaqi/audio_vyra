//! Modulation effects driven by a shared LFO: chorus, flanger, phaser and
//! vibrato. Chorus/flanger/vibrato use a modulated delay line; the phaser
//! uses a cascade of first-order all-pass filters whose coefficient sweeps.

use crate::rt_param::{try_snapshot, try_update, RtParam};
use crate::validate::{safe_rate_hz, safe_unit};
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
pub struct ModulationParams {
    pub mode: i32,
    pub rate_hz: f32,
    pub depth: f32,
    pub feedback: f32,
    pub mix: f32,
}

impl Default for ModulationParams {
    fn default() -> Self {
        Self {
            mode: 0,
            rate_hz: 1.5,
            depth: 0.4,
            feedback: 0.3,
            mix: 0.5,
        }
    }
}

#[derive(Debug)]
pub struct Modulation {
    buffer: Vec<f32>,
    write: usize,
    phase: f32,
    allpass: Vec<f32>,
    sample_rate: f32,
    params: RtParam<ModulationParams>,
    bypass: bool,
}

impl Modulation {
    pub fn new(sample_rate: u32) -> Self {
        Self::with_params(sample_rate, ModulationParams::default())
    }

    pub fn with_params(sample_rate: u32, params: ModulationParams) -> Self {
        Self {
            buffer: vec![0.0; (sample_rate as f32 * 0.1) as usize + 8],
            write: 0,
            phase: 0.0,
            allpass: vec![0.0; 4],
            sample_rate: (sample_rate as f32).max(1.0),
            params: RtParam::new(Arc::new(Mutex::new(params.clone())), params),
            bypass: false,
        }
    }

    pub fn shared(sample_rate: u32) -> (Self, Arc<Mutex<ModulationParams>>) {
        let fx = Self::new(sample_rate);
        let handle = fx.params.handle();
        (fx, handle)
    }

    pub fn from_shared(handle: Arc<Mutex<ModulationParams>>, sample_rate: u32) -> Self {
        let params = Self::snapshot(&handle);

        Self {
            buffer: vec![0.0; (sample_rate as f32 * 0.1) as usize + 8],

            write: 0,

            phase: 0.0,

            allpass: vec![0.0; 4],

            sample_rate: (sample_rate as f32).max(1.0),

            params: RtParam::new(handle, params),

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
        self.buffer.fill(0.0);
        self.allpass.fill(0.0);
        self.phase = 0.0;
    }

    pub fn snapshot(handle: &Arc<Mutex<ModulationParams>>) -> ModulationParams {
        try_snapshot(handle, ModulationParams::default())
    }

    pub fn update(handle: &Arc<Mutex<ModulationParams>>, params: ModulationParams) {
        try_update(handle, params);
    }

    pub fn skipped_polls(&self) -> u64 {
        self.params.skipped()
    }

    pub fn process(&mut self, samples: &mut [f32]) {
        if self.bypass {
            return;
        }
        let (mode, rate, depth, feedback, mix) = {
            let p = self.params.poll();
            (p.mode, p.rate_hz, p.depth, p.feedback, p.mix)
        };
        let rate = safe_rate_hz(rate);
        let depth = safe_unit(depth);
        let feedback = safe_unit(feedback).min(0.95);
        let mix = safe_unit(mix);
        let phase_step = rate / self.sample_rate;
        let len = self.buffer.len();
        let is_vibrato = mode == 3;
        let is_phaser = mode == 2;
        let wet_mix = if is_vibrato { 1.0 } else { mix };

        for sample in samples.iter_mut() {
            let input = finite(*sample);
            self.phase += phase_step;
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            if !self.phase.is_finite() {
                self.phase = 0.0;
            }
            let lfo = (std::f32::consts::TAU * self.phase).sin();

            let wet = if is_phaser {
                let coeff = 0.5 + 0.5 * depth * lfo;
                let mut y = input;
                for state in self.allpass.iter_mut() {
                    let out = finite(coeff * y + *state);
                    *state = finite(y - coeff * out);
                    y = out;
                }
                y
            } else {
                let base_ms = match mode {
                    1 => 2.0,
                    _ => 20.0,
                };
                let mod_ms = depth * 12.0 * lfo;
                let delay_ms = (base_ms + mod_ms).max(0.5);
                let delay = ((delay_ms * self.sample_rate / 1000.0) as usize).clamp(1, len - 1);
                let read = (self.write + len - delay) % len;
                let delayed = finite(self.buffer[read]);
                let stored = if mode == 1 {
                    finite(input + feedback * delayed)
                } else {
                    input
                };
                self.buffer[self.write] = stored;
                self.write = (self.write + 1) % len;
                delayed
            };

            *sample = finite((1.0 - wet_mix) * input + wet_mix * wet);
        }
    }
}
