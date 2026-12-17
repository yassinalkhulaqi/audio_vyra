//! Pure DSP building blocks for AURIVO: filters, dynamics, time-based
//! effects, mastering meters and automation primitives.
//!
//! No I/O or OS dependencies belong in this crate (see ADR-001). Effects are
//! written for real-time use: parameter updates go through shared atomics or
//! `try_lock`, and processing never blocks or allocates on the audio path.

pub mod analysis;
pub mod automation;
pub mod compressor;
pub mod delay;
pub mod denormal;
pub mod distortion;
pub mod eq;
pub mod filter;
pub mod gain;
pub mod gate;
pub mod limiter;
pub mod mastering;
pub mod meter;
pub mod modulation;
pub mod pipeline;
pub mod pitch;
pub mod reverb;
pub mod rt_param;
pub mod smoothing;
pub mod validate;
pub mod vocal;

pub use analysis::SpectrumAnalyzer;
pub use automation::{AutomationBank, AutomationRoute, BpmDivision, Lfo, LfoShape};
pub use compressor::Compressor;
pub use delay::{Delay, DelayParams};
pub use distortion::{Distortion, DistortionParams};
pub use eq::{EqBand, EqFilterKind, EqParams, ParametricEq};
pub use filter::{Biquad, BiquadType};
pub use gain::Gain;
pub use gate::NoiseGate;
pub use limiter::{LimiterParams, PeakLimiter};
pub use mastering::{ceiling_to_db, lufs_to_gain, LookAheadLimiter, LoudnessMeter};
pub use meter::LevelMeterProcessor;
pub use modulation::{Modulation, ModulationParams};
pub use pipeline::{AudioProcessor, ProcessingPipeline};
pub use pitch::PitchShifter;
pub use reverb::{Reverb, ReverbParams};
pub use smoothing::{Ramp, SmoothedGain, SmoothedValue};
pub use vocal::{Vocal, VocalParams};
