//! Real-time audio engine for AURIVO: cpal streams, the effect chain,
//! MIDI routing, recording and persisted application state.
//!
//! The audio callbacks never block or allocate: shared state is reached
//! through preallocated buffers, atomics and `try_lock`, while the control
//! side (UI/CLI threads) may use blocking locks.

pub mod audio_path;
pub mod chain;
pub mod channels;
pub mod control;
pub mod history;
pub mod latency;
pub mod midi;
pub mod midi_input;
pub mod params;
pub mod recorder;
pub mod registry;
pub mod resampler;
pub mod rt_stats;
pub mod state;

mod engine;

pub use engine::{AudioEngine, EqBandInfo};
pub use state::AppState;
