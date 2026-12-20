//! Complete serializable snapshot of everything the UI can change. Used for
//! get_state / set_state commands and as the basis for full-state presets.

use crate::params;
use crate::EqBandInfo;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Maximum number of automation routes kept in a state snapshot.
pub const MAX_AUTOMATION_ROUTES: usize = 16;

/// Serializable snapshot of one automation route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutomationRouteState {
    pub target: String,
    pub shape: i32,
    pub rate_hz: f32,
    pub depth: f32,
    pub phase: f32,
    pub enabled: bool,
    /// `-1` free-running, `0..=5` Whole..DottedEighth.
    pub bpm_division: i32,
}

impl Default for AutomationRouteState {
    fn default() -> Self {
        Self {
            target: "gain_db".into(),
            shape: 0,
            rate_hz: 1.0,
            depth: 0.5,
            phase: 0.0,
            enabled: true,
            bpm_division: -1,
        }
    }
}

impl AutomationRouteState {
    fn sanitized(&self, bpm: f32) -> Self {
        let bpm_division = if (-1..=5).contains(&self.bpm_division) {
            self.bpm_division
        } else {
            -1
        };
        // A tempo-synced route derives its rate from the tempo and division;
        // keep the stored rate consistent so snapshots round-trip exactly.
        let rate_hz = match aurivo_dsp::BpmDivision::from_index(bpm_division) {
            Some(division) => (bpm / 60.0 / division.beats()).clamp(0.01, 40.0),
            None if self.rate_hz.is_finite() => self.rate_hz.clamp(0.01, 40.0),
            None => 1.0,
        };
        Self {
            target: sanitize_target(&self.target),
            shape: if (0..=4).contains(&self.shape) {
                self.shape
            } else {
                0
            },
            rate_hz,
            depth: if self.depth.is_finite() {
                self.depth.clamp(0.0, 100.0)
            } else {
                0.0
            },
            phase: if self.phase.is_finite() {
                let wrapped = self.phase.rem_euclid(1.0);
                if wrapped >= 1.0 {
                    0.0
                } else {
                    wrapped
                }
            } else {
                0.0
            },
            enabled: self.enabled,
            bpm_division,
        }
    }
}

fn sanitize_target(target: &str) -> String {
    target
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect()
}

/// Serializable snapshot of the automation bank: shared tempo plus routes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AutomationState {
    pub bpm: f32,
    pub routes: Vec<AutomationRouteState>,
}

impl Default for AutomationState {
    fn default() -> Self {
        Self {
            bpm: 120.0,
            routes: Vec::new(),
        }
    }
}

impl AutomationState {
    pub fn sanitized(&self) -> Self {
        let bpm = if self.bpm.is_finite() {
            self.bpm.clamp(20.0, 300.0)
        } else {
            120.0
        };
        Self {
            bpm,
            routes: self
                .routes
                .iter()
                .take(MAX_AUTOMATION_ROUTES)
                .map(|route| route.sanitized(bpm))
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppState {
    pub input_gain_db: f32,
    pub output_gain_db: f32,
    pub output_muted: bool,
    pub chain: Vec<String>,
    pub enabled: BTreeMap<String, bool>,
    pub delay: [f32; 4],
    pub reverb: [f32; 4],
    pub distortion: [f32; 6],
    pub modulation: [f32; 5],
    pub pitch_semitones: f32,
    pub eq_bands: Vec<EqBandInfo>,
    pub vocal: [f32; 5],
    /// Automation tempo and routes; older configs and presets omit it.
    #[serde(default)]
    pub automation: AutomationState,
}

impl Default for AppState {
    fn default() -> Self {
        let chain: Vec<String> = vec![
            "gain",
            "gate",
            "compressor",
            "highpass",
            "delay",
            "reverb",
            "distortion",
            "modulation",
            "eq",
            "pitch",
            "vocal",
            "limiter",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        let enabled = chain.iter().map(|n| (n.clone(), true)).collect();
        Self {
            input_gain_db: 0.0,
            output_gain_db: 0.0,
            output_muted: false,
            chain,
            enabled,
            delay: [300.0, 0.35, 0.3, 0.2],
            reverb: [0.6, 0.4, 0.25, 0.85],
            distortion: [0.0, 12.0, 0.6, 0.5, 1.0, 8.0],
            modulation: [0.0, 1.5, 0.4, 0.3, 0.5],
            pitch_semitones: 0.0,
            eq_bands: Vec::new(),
            vocal: [0.0, 40.0, 0.0, 0.6, 0.6],
            automation: AutomationState::default(),
        }
    }
}

impl AppState {
    /// Return a copy with every numeric field clamped to its parameter
    /// descriptor. Untrusted JSON never reaches DSP math unsanitised.
    pub fn sanitized(&self) -> Self {
        let clamp = params::clamp;
        Self {
            input_gain_db: clamp("input_gain_db", self.input_gain_db),
            output_gain_db: clamp("output_gain_db", self.output_gain_db),
            output_muted: self.output_muted,
            chain: self.chain.clone(),
            enabled: self.enabled.clone(),
            delay: [
                clamp("delay_time_ms", self.delay[0]),
                clamp("delay_feedback", self.delay[1]),
                clamp("delay_mix", self.delay[2]),
                clamp("delay_damp", self.delay[3]),
            ],
            reverb: [
                clamp("reverb_room", self.reverb[0]),
                clamp("reverb_damp", self.reverb[1]),
                clamp("reverb_wet", self.reverb[2]),
                clamp("reverb_dry", self.reverb[3]),
            ],
            distortion: [
                clamp("distortion_mode", self.distortion[0]),
                clamp("distortion_drive_db", self.distortion[1]),
                clamp("distortion_tone", self.distortion[2]),
                clamp("distortion_mix", self.distortion[3]),
                clamp("distortion_downsample", self.distortion[4]),
                clamp("distortion_bits", self.distortion[5]),
            ],
            modulation: [
                clamp("modulation_mode", self.modulation[0]),
                clamp("modulation_rate_hz", self.modulation[1]),
                clamp("modulation_depth", self.modulation[2]),
                clamp("modulation_feedback", self.modulation[3]),
                clamp("modulation_mix", self.modulation[4]),
            ],
            pitch_semitones: clamp("pitch_semitones", self.pitch_semitones),
            eq_bands: self
                .eq_bands
                .iter()
                .map(|band| EqBandInfo {
                    kind: band.kind.clamp(0, 4),
                    frequency: clamp("eq_band_frequency", band.frequency),
                    q: clamp("eq_band_q", band.q),
                    gain_db: clamp("eq_band_gain_db", band.gain_db),
                    enabled: band.enabled,
                })
                .collect(),
            vocal: [
                clamp("vocal_mode", self.vocal[0]),
                clamp("vocal_carrier_hz", self.vocal[1]),
                clamp("vocal_vowel", self.vocal[2]),
                clamp("vocal_depth", self.vocal[3]),
                clamp("vocal_mix", self.vocal[4]),
            ],
            automation: self.automation.sanitized(),
        }
    }
}
