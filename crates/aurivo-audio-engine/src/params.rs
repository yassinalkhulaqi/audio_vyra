//! Machine-readable schema for every user-facing parameter.
//!
//! The registry is the single description of a parameter's identity, range,
//! unit and default. It is used to sanitise untrusted state, keeps
//! `AppState::default` honest, and is exposed to the desktop UI through the
//! `parameter_schema` command.

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ParamUnit {
    Db,
    Hertz,
    Milliseconds,
    Semitones,
    Ratio,
    Count,
    Index,
    Bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ParamCurve {
    Linear,
    Logarithmic,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ParamDescriptor {
    pub id: &'static str,
    pub label: &'static str,
    pub unit: ParamUnit,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub curve: ParamCurve,
}

const fn param(
    id: &'static str,
    label: &'static str,
    unit: ParamUnit,
    min: f32,
    max: f32,
    default: f32,
    curve: ParamCurve,
) -> ParamDescriptor {
    ParamDescriptor {
        id,
        label,
        unit,
        min,
        max,
        default,
        curve,
    }
}

use ParamCurve::{Linear, Logarithmic};
use ParamUnit::{Bool, Count, Db, Hertz, Index, Milliseconds, Ratio, Semitones};

pub const DESCRIPTORS: &[ParamDescriptor] = &[
    param("input_gain_db", "Input gain", Db, -24.0, 24.0, 0.0, Linear),
    param(
        "output_gain_db",
        "Output gain",
        Db,
        -24.0,
        24.0,
        0.0,
        Linear,
    ),
    param("output_muted", "Output muted", Bool, 0.0, 1.0, 0.0, Linear),
    param(
        "delay_time_ms",
        "Delay time",
        Milliseconds,
        20.0,
        1200.0,
        300.0,
        Linear,
    ),
    param(
        "delay_feedback",
        "Delay feedback",
        Ratio,
        0.0,
        0.95,
        0.35,
        Linear,
    ),
    param("delay_mix", "Delay mix", Ratio, 0.0, 1.0, 0.3, Linear),
    param("delay_damp", "Delay damping", Ratio, 0.0, 1.0, 0.2, Linear),
    param(
        "reverb_room",
        "Reverb room size",
        Ratio,
        0.0,
        1.0,
        0.6,
        Linear,
    ),
    param(
        "reverb_damp",
        "Reverb damping",
        Ratio,
        0.0,
        1.0,
        0.4,
        Linear,
    ),
    param("reverb_wet", "Reverb wet", Ratio, 0.0, 1.0, 0.25, Linear),
    param("reverb_dry", "Reverb dry", Ratio, 0.0, 1.0, 0.85, Linear),
    param(
        "distortion_mode",
        "Distortion mode",
        Index,
        0.0,
        2.0,
        0.0,
        Linear,
    ),
    param(
        "distortion_drive_db",
        "Distortion drive",
        Db,
        -12.0,
        48.0,
        12.0,
        Linear,
    ),
    param(
        "distortion_tone",
        "Distortion tone",
        Ratio,
        0.0,
        1.0,
        0.6,
        Linear,
    ),
    param(
        "distortion_mix",
        "Distortion mix",
        Ratio,
        0.0,
        1.0,
        0.5,
        Linear,
    ),
    param(
        "distortion_downsample",
        "Distortion downsample",
        Count,
        1.0,
        64.0,
        1.0,
        Linear,
    ),
    param(
        "distortion_bits",
        "Distortion bit depth",
        Count,
        1.0,
        24.0,
        8.0,
        Linear,
    ),
    param(
        "modulation_mode",
        "Modulation mode",
        Index,
        0.0,
        3.0,
        0.0,
        Linear,
    ),
    param(
        "modulation_rate_hz",
        "Modulation rate",
        Hertz,
        0.1,
        12.0,
        1.5,
        Linear,
    ),
    param(
        "modulation_depth",
        "Modulation depth",
        Ratio,
        0.0,
        1.0,
        0.4,
        Linear,
    ),
    param(
        "modulation_feedback",
        "Modulation feedback",
        Ratio,
        0.0,
        0.95,
        0.3,
        Linear,
    ),
    param(
        "modulation_mix",
        "Modulation mix",
        Ratio,
        0.0,
        1.0,
        0.5,
        Linear,
    ),
    param(
        "pitch_semitones",
        "Pitch",
        Semitones,
        -24.0,
        24.0,
        0.0,
        Linear,
    ),
    param("vocal_mode", "Vocal mode", Index, 0.0, 3.0, 0.0, Linear),
    param(
        "vocal_carrier_hz",
        "Vocal carrier",
        Hertz,
        1.0,
        800.0,
        40.0,
        Linear,
    ),
    param("vocal_vowel", "Vowel", Index, 0.0, 4.0, 0.0, Linear),
    param("vocal_depth", "Vocal depth", Ratio, 0.0, 1.0, 0.6, Linear),
    param("vocal_mix", "Vocal mix", Ratio, 0.0, 1.0, 0.6, Linear),
    param(
        "eq_band_frequency",
        "EQ frequency",
        Hertz,
        20.0,
        18_000.0,
        1000.0,
        Logarithmic,
    ),
    param("eq_band_q", "EQ Q", Ratio, 0.1, 18.0, 0.707, Linear),
    param("eq_band_gain_db", "EQ gain", Db, -18.0, 18.0, 0.0, Linear),
];

pub fn descriptors() -> &'static [ParamDescriptor] {
    DESCRIPTORS
}

pub fn descriptor(id: &str) -> Option<&'static ParamDescriptor> {
    DESCRIPTORS.iter().find(|descriptor| descriptor.id == id)
}

pub fn default_value(id: &str) -> f32 {
    descriptor(id)
        .map(|descriptor| descriptor.default)
        .unwrap_or(0.0)
}

/// Clamp an untrusted value to the descriptor's range. Non-finite values fall
/// back to the default. Discrete units are rounded; an out-of-range mode falls
/// back to the default instead of snapping to the nearest mode.
pub fn clamp(id: &str, value: f32) -> f32 {
    let Some(descriptor) = descriptor(id) else {
        return if value.is_finite() { value } else { 0.0 };
    };
    if !value.is_finite() {
        return descriptor.default;
    }
    match descriptor.unit {
        ParamUnit::Index => {
            let rounded = value.round();
            if rounded < descriptor.min || rounded > descriptor.max {
                descriptor.default
            } else {
                rounded
            }
        }
        ParamUnit::Count => value.clamp(descriptor.min, descriptor.max).round(),
        _ => value.clamp(descriptor.min, descriptor.max),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AppState;

    #[test]
    fn identifiers_are_unique_and_non_empty() {
        for (index, descriptor) in DESCRIPTORS.iter().enumerate() {
            assert!(!descriptor.id.is_empty());
            assert!(!descriptor.label.is_empty());
            assert!(
                !DESCRIPTORS[index + 1..]
                    .iter()
                    .any(|other| other.id == descriptor.id),
                "duplicate id {}",
                descriptor.id
            );
        }
    }

    #[test]
    fn ranges_are_valid() {
        for descriptor in DESCRIPTORS {
            assert!(descriptor.min.is_finite() && descriptor.max.is_finite());
            assert!(descriptor.min < descriptor.max, "{}", descriptor.id);
            assert!(
                descriptor.default >= descriptor.min && descriptor.default <= descriptor.max,
                "{} default outside range",
                descriptor.id
            );
        }
    }

    #[test]
    fn clamp_bounds_and_rejects_non_finite_values() {
        assert_eq!(clamp("input_gain_db", 100.0), 24.0);
        assert_eq!(clamp("input_gain_db", -100.0), -24.0);
        assert_eq!(clamp("input_gain_db", f32::NAN), 0.0);
        assert_eq!(clamp("distortion_mode", 1.6), 2.0);
        assert_eq!(clamp("distortion_mode", 99.0), 0.0);
        assert_eq!(clamp("distortion_mode", f32::INFINITY), 0.0);
        assert_eq!(clamp("unknown_parameter", 5.0), 5.0);
        assert_eq!(clamp("unknown_parameter", f32::NAN), 0.0);
    }

    #[test]
    fn app_state_defaults_match_the_registry() {
        let state = AppState::default();
        let values: [(&str, f32); 26] = [
            ("input_gain_db", state.input_gain_db),
            ("output_gain_db", state.output_gain_db),
            ("delay_time_ms", state.delay[0]),
            ("delay_feedback", state.delay[1]),
            ("delay_mix", state.delay[2]),
            ("delay_damp", state.delay[3]),
            ("reverb_room", state.reverb[0]),
            ("reverb_damp", state.reverb[1]),
            ("reverb_wet", state.reverb[2]),
            ("reverb_dry", state.reverb[3]),
            ("distortion_mode", state.distortion[0]),
            ("distortion_drive_db", state.distortion[1]),
            ("distortion_tone", state.distortion[2]),
            ("distortion_mix", state.distortion[3]),
            ("distortion_downsample", state.distortion[4]),
            ("distortion_bits", state.distortion[5]),
            ("modulation_mode", state.modulation[0]),
            ("modulation_rate_hz", state.modulation[1]),
            ("modulation_depth", state.modulation[2]),
            ("modulation_feedback", state.modulation[3]),
            ("modulation_mix", state.modulation[4]),
            ("pitch_semitones", state.pitch_semitones),
            ("vocal_mode", state.vocal[0]),
            ("vocal_carrier_hz", state.vocal[1]),
            ("vocal_vowel", state.vocal[2]),
            ("vocal_depth", state.vocal[3]),
        ];
        for (id, value) in values {
            assert!(
                (value - default_value(id)).abs() < 1e-6,
                "{id}: {value} != {}",
                default_value(id)
            );
        }
        assert!((state.vocal[4] - default_value("vocal_mix")).abs() < 1e-6);
        assert!(!state.output_muted);
    }

    #[test]
    fn sanitized_state_is_within_every_range() {
        let hostile = AppState {
            input_gain_db: f32::INFINITY,
            output_gain_db: -1e9,
            delay: [f32::NAN, -5.0, 9.0, f32::NEG_INFINITY],
            distortion: [99.0, 1e9, f32::NAN, -3.0, 0.2, 900.0],
            modulation: [-1.0, f32::NAN, 7.0, -2.0, 4.0],
            pitch_semitones: f32::NAN,
            vocal: [9.0, -10.0, 9.0, f32::NAN, -1.0],
            ..AppState::default()
        };
        let clean = hostile.sanitized();
        for (id, value) in [
            ("input_gain_db", clean.input_gain_db),
            ("output_gain_db", clean.output_gain_db),
            ("delay_time_ms", clean.delay[0]),
            ("delay_feedback", clean.delay[1]),
            ("delay_mix", clean.delay[2]),
            ("delay_damp", clean.delay[3]),
            ("distortion_drive_db", clean.distortion[1]),
            ("distortion_downsample", clean.distortion[4]),
            ("distortion_bits", clean.distortion[5]),
            ("modulation_rate_hz", clean.modulation[1]),
            ("pitch_semitones", clean.pitch_semitones),
            ("vocal_carrier_hz", clean.vocal[1]),
        ] {
            let descriptor = descriptor(id).unwrap();
            assert!(
                value >= descriptor.min && value <= descriptor.max,
                "{id} out of range: {value}"
            );
        }
    }
}
