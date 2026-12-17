//! Multiband parametric equalizer.
//!
//! Implements an RBJ-cookbook biquad filter with peaking, low-shelf,
//! high-shelf, low-pass and high-pass modes. Bands are stored in a shared
//! handle so the UI thread can change them while the audio thread renders.

use crate::validate::{safe_db, safe_frequency, safe_q};
use std::sync::{Arc, Mutex};

/// Upper bound on the number of bands a single EQ instance will render.
pub const MAX_EQ_BANDS: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EqFilterKind {
    Peaking,
    LowShelf,
    HighShelf,
    LowPass,
    HighPass,
}

impl EqFilterKind {
    pub fn from_i32(v: i32) -> Self {
        match v {
            0 => EqFilterKind::Peaking,
            1 => EqFilterKind::LowShelf,
            2 => EqFilterKind::HighShelf,
            3 => EqFilterKind::LowPass,
            4 => EqFilterKind::HighPass,
            _ => EqFilterKind::Peaking,
        }
    }

    pub fn as_i32(self) -> i32 {
        match self {
            EqFilterKind::Peaking => 0,
            EqFilterKind::LowShelf => 1,
            EqFilterKind::HighShelf => 2,
            EqFilterKind::LowPass => 3,
            EqFilterKind::HighPass => 4,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct EqBand {
    pub kind: EqFilterKind,
    pub frequency: f32,
    pub q: f32,
    pub gain_db: f32,
    pub enabled: bool,
}

impl EqBand {
    const IDLE: Self = Self {
        kind: EqFilterKind::Peaking,
        frequency: 1000.0,
        q: 1.0,
        gain_db: 0.0,
        enabled: false,
    };

    pub fn peaking(frequency: f32, q: f32, gain_db: f32) -> Self {
        Self {
            kind: EqFilterKind::Peaking,
            frequency,
            q,
            gain_db,
            enabled: true,
        }
    }

    pub fn low_shelf(frequency: f32, gain_db: f32) -> Self {
        Self {
            kind: EqFilterKind::LowShelf,
            frequency,
            q: 0.707,
            gain_db,
            enabled: true,
        }
    }

    pub fn high_shelf(frequency: f32, gain_db: f32) -> Self {
        Self {
            kind: EqFilterKind::HighShelf,
            frequency,
            q: 0.707,
            gain_db,
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Coefficients {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
}

fn coefficients(band: &EqBand, sample_rate: f32) -> Coefficients {
    let freq = safe_frequency(band.frequency, sample_rate);
    let q = safe_q(band.q);
    let w0 = 2.0 * std::f32::consts::PI * freq / sample_rate.max(64.0);
    let cosw = w0.cos();
    let sinw = w0.sin();
    let alpha = sinw / (2.0 * q);
    let a = 10f32.powf(safe_db(band.gain_db) / 40.0);
    let sqrt_a_2 = 2.0 * a.sqrt() * alpha;

    let (b0, b1, b2, a0, a1, a2) = match band.kind {
        EqFilterKind::Peaking => (
            1.0 + alpha * a,
            -2.0 * cosw,
            1.0 - alpha * a,
            1.0 + alpha / a,
            -2.0 * cosw,
            1.0 - alpha / a,
        ),
        EqFilterKind::LowShelf => (
            a * ((a + 1.0) - (a - 1.0) * cosw + sqrt_a_2),
            2.0 * a * ((a - 1.0) - (a + 1.0) * cosw),
            a * ((a + 1.0) - (a - 1.0) * cosw - sqrt_a_2),
            (a + 1.0) + (a - 1.0) * cosw + sqrt_a_2,
            -2.0 * ((a - 1.0) + (a + 1.0) * cosw),
            (a + 1.0) + (a - 1.0) * cosw - sqrt_a_2,
        ),
        EqFilterKind::HighShelf => (
            a * ((a + 1.0) + (a - 1.0) * cosw + sqrt_a_2),
            -2.0 * a * ((a - 1.0) + (a + 1.0) * cosw),
            a * ((a + 1.0) + (a - 1.0) * cosw - sqrt_a_2),
            (a + 1.0) - (a - 1.0) * cosw + sqrt_a_2,
            2.0 * ((a - 1.0) - (a + 1.0) * cosw),
            (a + 1.0) - (a - 1.0) * cosw - sqrt_a_2,
        ),
        EqFilterKind::LowPass => {
            let b0 = (1.0 - cosw) / 2.0;
            (b0, 1.0 - cosw, b0, 1.0 + alpha, -2.0 * cosw, 1.0 - alpha)
        }
        EqFilterKind::HighPass => {
            let b0 = (1.0 + cosw) / 2.0;
            (b0, -(1.0 + cosw), b0, 1.0 + alpha, -2.0 * cosw, 1.0 - alpha)
        }
    };

    let inv = 1.0 / a0;
    Coefficients {
        b0: b0 * inv,
        b1: b1 * inv,
        b2: b2 * inv,
        a1: a1 * inv,
        a2: a2 * inv,
    }
}

#[derive(Debug, Clone, Copy)]
struct BiquadState {
    coeffs: Coefficients,
    z1: f32,
    z2: f32,
}

impl BiquadState {
    const IDLE: Self = Self {
        coeffs: Coefficients {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
        },
        z1: 0.0,
        z2: 0.0,
    };

    fn new(band: &EqBand, sample_rate: f32) -> Self {
        Self {
            coeffs: coefficients(band, sample_rate),
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn set_band(&mut self, band: &EqBand, sample_rate: f32) {
        self.coeffs = coefficients(band, sample_rate);
    }

    fn process(&mut self, x: f32) -> f32 {
        let c = &self.coeffs;
        let y = c.b0 * x + self.z1;
        self.z1 = c.b1 * x - c.a1 * y + self.z2;
        self.z2 = c.b2 * x - c.a2 * y;
        y
    }
}

#[derive(Debug, Clone)]
pub struct EqParams {
    pub bands: Vec<EqBand>,
    pub version: u64,
}

impl EqParams {
    pub fn with_defaults(sample_rate: f32) -> Self {
        let bands = vec![
            EqBand::low_shelf(120.0, 0.0),
            EqBand::peaking(350.0, 1.0, 0.0),
            EqBand::peaking(1000.0, 1.0, 0.0),
            EqBand::peaking(3500.0, 1.0, 0.0),
            EqBand::high_shelf(9000.0, 0.0),
        ];
        let _ = sample_rate;
        Self { bands, version: 1 }
    }

    pub fn touch(&mut self) {
        self.version = self.version.wrapping_add(1);
    }
}

#[derive(Debug)]
pub struct ParametricEq {
    shared: Arc<Mutex<EqParams>>,
    states: [BiquadState; MAX_EQ_BANDS],
    bands: [EqBand; MAX_EQ_BANDS],
    band_count: usize,
    last_version: u64,
    sample_rate: f32,
    bypass: bool,
    skipped_polls: u64,
}

impl ParametricEq {
    pub fn new(sample_rate: u32) -> Self {
        let sr = sample_rate as f32;
        let params = EqParams::with_defaults(sr);
        let mut eq = Self {
            shared: Arc::new(Mutex::new(params.clone())),
            states: [BiquadState::IDLE; MAX_EQ_BANDS],
            bands: [EqBand::IDLE; MAX_EQ_BANDS],
            band_count: 0,
            last_version: 0,
            sample_rate: sr,
            bypass: false,
            skipped_polls: 0,
        };
        eq.apply_params(&params);
        eq
    }

    pub fn shared(sample_rate: u32) -> (Self, Arc<Mutex<EqParams>>) {
        let eq = Self::new(sample_rate);
        let shared = eq.shared.clone();
        (eq, shared)
    }

    /// Rebuild at a new rate with the same parameter handle and the same band
    /// list. Filter states are reset because their coefficients change.
    pub fn from_shared(handle: Arc<Mutex<EqParams>>, sample_rate: u32) -> Self {
        let params = handle
            .lock()
            .map(|p| p.clone())
            .unwrap_or_else(|_| EqParams::with_defaults(sample_rate as f32));
        let mut eq = Self {
            shared: handle,
            states: [BiquadState::IDLE; MAX_EQ_BANDS],
            bands: [EqBand::IDLE; MAX_EQ_BANDS],
            band_count: 0,
            last_version: 0,
            sample_rate: sample_rate as f32,
            bypass: false,
            skipped_polls: 0,
        };
        eq.apply_params(&params);
        eq
    }

    pub fn band_count(&self) -> usize {
        self.band_count
    }
    pub fn rebuild_at_rate(&self, sample_rate: u32) -> Self {
        Self::from_shared(self.shared.clone(), sample_rate)
    }

    pub fn set_bypass(&mut self, bypass: bool) {
        self.bypass = bypass;
    }

    pub fn is_bypassed(&self) -> bool {
        self.bypass
    }

    pub fn reset(&mut self) {
        for state in &mut self.states[..self.band_count] {
            state.z1 = 0.0;
            state.z2 = 0.0;
        }
    }

    /// Copy the shared band list into the fixed-capacity cache and refresh
    /// coefficients. Runs on the audio callback, so it never allocates.
    fn apply_params(&mut self, params: &EqParams) {
        let count = params.bands.len().min(MAX_EQ_BANDS);
        let sample_rate = self.sample_rate;
        if count != self.band_count {
            for (state, band) in self.states[..count]
                .iter_mut()
                .zip(params.bands[..count].iter())
            {
                *state = BiquadState::new(band, sample_rate);
            }
        } else {
            for (state, band) in self.states[..count]
                .iter_mut()
                .zip(params.bands[..count].iter())
            {
                state.set_band(band, sample_rate);
            }
        }
        self.bands[..count].copy_from_slice(&params.bands[..count]);
        self.band_count = count;
        self.last_version = params.version;
    }

    /// Refresh cached coefficients with a single non-blocking poll. When the
    /// UI holds the lock we keep the last known good bands and states, so the
    /// audio callback never waits and never observes a half-updated band list.
    fn sync_params(&mut self) {
        // Cloning the Arc keeps the guard's borrow off `self`, so the cached
        // bands can be updated while the guard is alive. This is an atomic
        // increment, not an allocation.
        let shared = Arc::clone(&self.shared);
        match shared.try_lock() {
            Ok(params) => {
                if params.version != self.last_version {
                    self.apply_params(&params);
                }
            }
            Err(_) => self.skipped_polls += 1,
        };
    }

    pub fn skipped_polls(&self) -> u64 {
        self.skipped_polls
    }

    pub fn process(&mut self, samples: &mut [f32]) {
        if self.bypass {
            return;
        }
        self.sync_params();
        let count = self.band_count;
        for s in samples.iter_mut() {
            let mut value = *s;
            for (state, band) in self.states[..count]
                .iter_mut()
                .zip(self.bands[..count].iter())
            {
                if band.enabled {
                    value = state.process(value);
                }
            }
            *s = value;
        }
    }
}

pub fn set_band(shared: &Arc<Mutex<EqParams>>, index: usize, band: EqBand) {
    if let Ok(mut params) = shared.lock() {
        if index < params.bands.len() {
            params.bands[index] = band;
            params.touch();
        }
    }
}

/// Add a band when there is room. Returns `false` once the EQ already holds
/// [`MAX_EQ_BANDS`] bands.
pub fn add_band(shared: &Arc<Mutex<EqParams>>, band: EqBand) -> bool {
    match shared.lock() {
        Ok(mut params) => {
            if params.bands.len() >= MAX_EQ_BANDS {
                return false;
            }
            params.bands.push(band);
            params.touch();
            true
        }
        Err(_) => false,
    }
}

pub fn remove_band(shared: &Arc<Mutex<EqParams>>, index: usize) {
    if let Ok(mut params) = shared.lock() {
        if index < params.bands.len() {
            params.bands.remove(index);
            params.touch();
        }
    }
}

pub fn snapshot(shared: &Arc<Mutex<EqParams>>) -> Vec<EqBand> {
    shared.lock().map(|p| p.bands.clone()).unwrap_or_default()
}
