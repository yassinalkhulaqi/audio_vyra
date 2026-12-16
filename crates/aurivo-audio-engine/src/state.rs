//! Complete serializable snapshot of everything the UI can change. Used for
//! get_state / set_state commands and as the basis for full-state presets.
//!
//! The JSON form is versioned and forward compatible: unknown fields are
//! ignored and missing fields fall back to [`AppState::default`], so a
//! snapshot written by an older build still loads after a new parameter is
//! added. [`STATE_FORMAT_VERSION`] is bumped only for incompatible changes
//! (a field renamed or given a different meaning).

use crate::params;
use crate::EqBandInfo;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Current JSON schema version of [`AppState`].
pub const STATE_FORMAT_VERSION: u32 = 1;

// Container-level `default`: every missing field is filled from
// `AppState::default`, so a newly added parameter gets its documented default
// (a field-level default would give e.g. `[0.0; 4]` for `delay`). Unknown
// fields are ignored by serde, which keeps newer snapshots loadable.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppState {
    /// Schema version of this snapshot; written as [`STATE_FORMAT_VERSION`].
    pub version: u32,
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
            version: STATE_FORMAT_VERSION,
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
        }
    }
}

impl AppState {
    /// Return a copy with every numeric field clamped to its parameter
    /// descriptor. Untrusted JSON never reaches DSP math unsanitised.
    pub fn sanitized(&self) -> Self {
        let clamp = params::clamp;
        Self {
            version: self.version,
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_state_json_without_new_fields_uses_defaults() {
        // A snapshot written before `version`, `vocal`, ... existed.
        let old = r#"{"input_gain_db": 3.0, "output_muted": true}"#;
        let state: AppState = serde_json::from_str(old).unwrap();
        let default = AppState::default();
        assert_eq!(state.input_gain_db, 3.0);
        assert!(state.output_muted);
        assert_eq!(state.version, STATE_FORMAT_VERSION);
        assert_eq!(state.chain, default.chain);
        assert_eq!(state.enabled, default.enabled);
        assert_eq!(state.delay, default.delay);
        assert_eq!(state.reverb, default.reverb);
        assert_eq!(state.vocal, default.vocal);
    }

    #[test]
    fn unknown_fields_are_ignored_for_forward_compatibility() {
        let future = r#"{"version": 99, "input_gain_db": 1.0, "future_param": 7.5}"#;
        let state: AppState = serde_json::from_str(future).unwrap();
        assert_eq!(state.version, 99);
        assert_eq!(state.input_gain_db, 1.0);
    }

    #[test]
    fn default_state_round_trips_through_json() {
        let state = AppState::default();
        let text = serde_json::to_string(&state).unwrap();
        let back: AppState = serde_json::from_str(&text).unwrap();
        assert_eq!(back.version, state.version);
        assert_eq!(back.chain, state.chain);
        assert_eq!(back.enabled, state.enabled);
        assert_eq!(back.delay, state.delay);
        assert_eq!(back.reverb, state.reverb);
        assert_eq!(back.distortion, state.distortion);
        assert_eq!(back.modulation, state.modulation);
        assert_eq!(back.vocal, state.vocal);
    }

    #[test]
    fn sanitized_state_has_no_non_finite_values_to_serialize_as_null() {
        let hostile = AppState {
            input_gain_db: f32::NAN,
            output_gain_db: f32::INFINITY,
            delay: [f32::NAN; 4],
            reverb: [f32::NEG_INFINITY; 4],
            distortion: [f32::NAN; 6],
            modulation: [f32::NAN; 5],
            pitch_semitones: f32::NAN,
            vocal: [f32::NAN; 5],
            ..AppState::default()
        };
        let clean = hostile.sanitized();
        let text = serde_json::to_string(&clean).unwrap();
        assert!(!text.contains("null"), "{text}");
        let back: AppState = serde_json::from_str(&text).unwrap();
        assert_eq!(back.chain, clean.chain);
        assert_eq!(back.delay, clean.delay);
    }
}
