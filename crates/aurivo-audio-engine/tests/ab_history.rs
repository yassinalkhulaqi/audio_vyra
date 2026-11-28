//! Engine undo/redo and A/B compare tests.

use aurivo_audio_engine::AudioEngine;

#[test]
fn history_restores_previous_gain() {
    let engine = AudioEngine::new();
    engine.set_input_gain_db(0.0);
    engine.push_history();
    engine.set_input_gain_db(12.0);
    assert!(engine.can_undo());
    assert!(engine.undo());
    assert!((engine.input_gain_db() - 0.0).abs() < 1e-4);
    assert!(engine.can_redo());
    assert!(engine.redo());
    assert!((engine.input_gain_db() - 12.0).abs() < 1e-4);
}

#[test]
fn ab_slots_switch_and_blend_gain() {
    let engine = AudioEngine::new();
    engine.set_input_gain_db(0.0);
    assert!(engine.ab_store(0));
    engine.set_input_gain_db(12.0);
    assert!(engine.ab_store(1));
    assert!(engine.ab_select(1));
    assert!((engine.input_gain_db() - 12.0).abs() < 1e-4);
    assert!(engine.ab_set_crossfade(0.25));
    assert!((engine.input_gain_db() - 3.0).abs() < 1e-3);
    assert_eq!(engine.ab_state().0, 1);
}

#[test]
fn ab_rejects_invalid_slot() {
    let engine = AudioEngine::new();
    assert!(!engine.ab_store(2));
    assert!(!engine.ab_select(9));
    assert!(engine.ab_set_crossfade(f32::NAN));
    assert_eq!(engine.ab_state().1, 0.0);
}
