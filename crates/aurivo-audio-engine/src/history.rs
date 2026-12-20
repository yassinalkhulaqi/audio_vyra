//! Undo/redo history, A/B compare and recording latency compensation.
//!
//! All three tools operate on `AppState` snapshots, so A/B and undo work with
//! the same data as presets and session dumps. Crossfading blends numeric
//! parameters while discrete choices (chain order, bypass flags) switch at
//! the midpoint. Nothing here touches the audio callback.

use crate::state::AppState;
pub const DEFAULT_HISTORY_LIMIT: usize = 32;
pub const MAX_HISTORY_LIMIT: usize = 1024;

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    if a.is_finite() && b.is_finite() {
        a + (b - a) * t
    } else if t < 0.5 {
        a
    } else {
        b
    }
}

fn lerp_array<const N: usize>(a: [f32; N], b: [f32; N], t: f32) -> [f32; N] {
    let mut out = a;
    for i in 0..N {
        out[i] = lerp(a[i], b[i], t);
    }
    out
}

/// Blend two states. Discrete fields switch at `t >= 0.5`.
pub fn blend_states(a: &AppState, b: &AppState, t: f32) -> AppState {
    let mut out = if t < 0.5 { a.clone() } else { b.clone() };
    out.input_gain_db = lerp(a.input_gain_db, b.input_gain_db, t);
    out.output_gain_db = lerp(a.output_gain_db, b.output_gain_db, t);
    out.pitch_semitones = lerp(a.pitch_semitones, b.pitch_semitones, t);
    out.delay = lerp_array(a.delay, b.delay, t);
    out.reverb = lerp_array(a.reverb, b.reverb, t);
    out.distortion = lerp_array(a.distortion, b.distortion, t);
    out.modulation = lerp_array(a.modulation, b.modulation, t);
    out.vocal = lerp_array(a.vocal, b.vocal, t);

    let count = a.eq_bands.len().min(b.eq_bands.len());
    for i in 0..count {
        out.eq_bands[i].frequency = lerp(a.eq_bands[i].frequency, b.eq_bands[i].frequency, t);
        out.eq_bands[i].q = lerp(a.eq_bands[i].q, b.eq_bands[i].q, t);
        out.eq_bands[i].gain_db = lerp(a.eq_bands[i].gain_db, b.eq_bands[i].gain_db, t);
    }
    out
}

/// Bounded undo/redo stack of complete states.
#[derive(Debug, Clone)]
pub struct History {
    undo: Vec<AppState>,
    redo: Vec<AppState>,
    limit: usize,
}

impl Default for History {
    fn default() -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            limit: DEFAULT_HISTORY_LIMIT,
        }
    }
}

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    /// A history bounded to `limit` entries per stack.
    pub fn with_limit(limit: usize) -> Self {
        let mut history = Self::default();
        history.set_limit(limit);
        history
    }

    /// Current depth limit per stack.
    pub fn limit(&self) -> usize {
        self.limit
    }

    /// Resize the history at runtime. Clamped to `1..=MAX_HISTORY_LIMIT`;
    /// oldest entries are dropped when shrinking.
    pub fn set_limit(&mut self, limit: usize) {
        self.limit = limit.clamp(1, MAX_HISTORY_LIMIT);
        trim(&mut self.undo, self.limit);
        trim(&mut self.redo, self.limit);
    }

    pub fn push(&mut self, state: AppState) {
        self.undo.push(state);
        trim(&mut self.undo, self.limit);
        self.redo.clear();
    }

    /// Move the current state into the redo stack and return the previous one.
    pub fn undo(&mut self, current: AppState) -> Option<AppState> {
        let previous = self.undo.pop()?;
        self.redo.push(current);
        trim(&mut self.redo, self.limit);
        Some(previous)
    }

    pub fn redo(&mut self, current: AppState) -> Option<AppState> {
        let next = self.redo.pop()?;
        self.undo.push(current);
        trim(&mut self.undo, self.limit);
        Some(next)
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
    }

    pub fn len(&self) -> usize {
        self.undo.len()
    }

    pub fn is_empty(&self) -> bool {
        self.undo.is_empty()
    }
}

fn trim(stack: &mut Vec<AppState>, limit: usize) {
    if stack.len() > limit {
        stack.drain(..stack.len() - limit);
    }
}

/// Two named state slots with a crossfade position.
#[derive(Debug, Clone)]
pub struct AbCompare {
    slots: [Option<AppState>; 2],
    active: usize,
    crossfade: f32,
}

impl Default for AbCompare {
    fn default() -> Self {
        Self {
            slots: [None, None],
            active: 0,
            crossfade: 0.0,
        }
    }
}

impl AbCompare {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn store(&mut self, slot: usize, state: AppState) -> bool {
        if slot > 1 {
            return false;
        }
        self.slots[slot] = Some(state);
        true
    }

    pub fn slot(&self, slot: usize) -> Option<&AppState> {
        self.slots.get(slot).and_then(|s| s.as_ref())
    }

    pub fn active_slot(&self) -> usize {
        self.active
    }

    pub fn set_active(&mut self, slot: usize) -> bool {
        if slot > 1 {
            return false;
        }
        self.active = slot;
        self.crossfade = if slot == 0 { 0.0 } else { 1.0 };
        true
    }

    pub fn crossfade(&self) -> f32 {
        self.crossfade
    }

    /// 0 = full A, 1 = full B.
    pub fn set_crossfade(&mut self, value: f32) {
        self.crossfade = if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    /// The state the engine should apply right now.
    pub fn current(&self) -> Option<AppState> {
        match (&self.slots[0], &self.slots[1]) {
            (Some(a), Some(b)) if self.crossfade > 0.0 && self.crossfade < 1.0 => {
                Some(blend_states(a, b, self.crossfade))
            }
            (Some(a), Some(b)) => Some(if self.crossfade < 0.5 { a } else { b }.clone()),
            (Some(a), None) => Some(a.clone()),
            (None, Some(b)) => Some(b.clone()),
            (None, None) => None,
        }
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

/// Convert a buffered-latency estimate into whole recording samples.
pub fn recording_offset_samples(latency_ms: f32, sample_rate: u32) -> usize {
    if !latency_ms.is_finite() || latency_ms <= 0.0 {
        return 0;
    }
    (latency_ms * sample_rate as f32 / 1000.0).round().max(0.0) as usize
}

/// Trim a compensation offset from the front of a recording buffer.
pub fn compensate_buffer(samples: &mut Vec<f32>, offset: usize) {
    if offset == 0 || offset >= samples.len() {
        return;
    }
    samples.drain(..offset);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gain_state(db: f32) -> AppState {
        AppState {
            input_gain_db: db,
            output_gain_db: db,
            pitch_semitones: db,
            ..AppState::default()
        }
    }

    #[test]
    fn blend_interpolates_numeric_fields() {
        let a = gain_state(0.0);
        let b = gain_state(12.0);
        let mid = blend_states(&a, &b, 0.5);
        assert!((mid.input_gain_db - 6.0).abs() < 1e-6);
        assert!((mid.output_gain_db - 6.0).abs() < 1e-6);
        assert!((mid.pitch_semitones - 6.0).abs() < 1e-6);
        let clamped = blend_states(&a, &b, 5.0);
        assert!((clamped.input_gain_db - 12.0).abs() < 1e-6);
    }

    #[test]
    fn blend_switches_discrete_fields_at_midpoint() {
        let mut a = gain_state(0.0);
        let mut b = gain_state(12.0);
        a.chain = vec!["gain".into(), "eq".into()];
        b.chain = vec!["eq".into(), "gain".into()];
        a.enabled.insert("gain".into(), true);
        b.enabled.insert("gain".into(), false);
        assert_eq!(blend_states(&a, &b, 0.1).chain, a.chain);
        assert_eq!(blend_states(&a, &b, 0.9).chain, b.chain);
        assert!(!blend_states(&a, &b, 0.9).enabled[&"gain".to_string()]);
    }

    #[test]
    fn blend_tolerates_different_eq_band_counts() {
        let mut a = gain_state(0.0);
        let b = gain_state(12.0);
        a.eq_bands.push(crate::EqBandInfo {
            kind: 0,
            frequency: 100.0,
            q: 1.0,
            gain_db: 0.0,
            enabled: true,
        });
        let blended = blend_states(&a, &b, 0.5);
        assert!(blended.eq_bands.len() <= 1);
        assert!(blended
            .eq_bands
            .iter()
            .all(|band| band.frequency.is_finite()));
    }

    #[test]
    fn history_undo_redo_round_trip() {
        let mut history = History::new();
        let first = gain_state(0.0);
        let second = gain_state(6.0);
        history.push(first.clone());
        let previous = history
            .undo(second.clone())
            .expect("undo must return a state");
        assert!((previous.input_gain_db - first.input_gain_db).abs() < 1e-6);
        let next = history.redo(first).expect("redo must return a state");
        assert!((next.input_gain_db - second.input_gain_db).abs() < 1e-6);
    }

    #[test]
    fn history_is_bounded_and_clearable() {
        let mut history = History::new();
        for i in 0..100 {
            history.push(gain_state(i as f32));
        }
        assert!(history.len() <= DEFAULT_HISTORY_LIMIT);
        history.clear();
        assert!(history.is_empty());
        assert!(!history.can_undo());
    }

    #[test]
    fn history_limit_is_runtime_configurable() {
        let mut history = History::with_limit(4);
        assert_eq!(history.limit(), 4);
        for i in 0..10 {
            history.push(gain_state(i as f32));
        }
        assert_eq!(history.len(), 4);
        // Oldest entries were dropped: undo walks backwards from 9.
        assert_eq!(
            history.undo(gain_state(99.0)).map(|s| s.input_gain_db),
            Some(9.0)
        );
        assert_eq!(
            history.undo(gain_state(98.0)).map(|s| s.input_gain_db),
            Some(8.0)
        );

        history.set_limit(1);
        assert_eq!(history.len(), 1);
        history.set_limit(0);
        assert_eq!(history.limit(), 1);
        history.set_limit(usize::MAX);
        assert_eq!(history.limit(), MAX_HISTORY_LIMIT);
    }

    #[test]
    fn ab_compare_switches_and_crossfades() {
        let mut ab = AbCompare::new();
        assert!(ab.store(0, gain_state(0.0)));
        assert!(ab.store(1, gain_state(10.0)));
        assert!(!ab.store(2, gain_state(0.0)));
        assert!(!ab.set_active(2));
        ab.set_crossfade(0.25);
        let current = ab.current().unwrap();
        assert!((current.input_gain_db - 2.5).abs() < 1e-6);
        ab.set_crossfade(f32::NAN);
        assert_eq!(ab.crossfade(), 0.0);
        ab.clear();
        assert!(ab.current().is_none());
    }

    #[test]
    fn ab_compare_works_with_a_single_slot() {
        let mut ab = AbCompare::new();
        ab.store(0, gain_state(3.0));
        assert_eq!(ab.current().unwrap().input_gain_db, 3.0);
    }

    #[test]
    fn latency_compensation_converts_and_trims() {
        assert_eq!(recording_offset_samples(-1.0, 48_000), 0);
        assert_eq!(recording_offset_samples(f32::NAN, 48_000), 0);
        assert_eq!(recording_offset_samples(10.0, 48_000), 480);
        let mut samples = vec![0.0f32; 1000];
        compensate_buffer(&mut samples, 480);
        assert_eq!(samples.len(), 520);
        compensate_buffer(&mut samples, 5000);
        assert_eq!(samples.len(), 520);
    }
}
