//! Engine-level MIDI routing tests.

use aurivo_audio_engine::control::ControlSource;
use aurivo_audio_engine::midi::MidiEvent;
use aurivo_audio_engine::AudioEngine;

#[test]
fn engine_parses_and_routes_control_change() {
    let engine = AudioEngine::new();
    engine.bind_control(0, 7, "gain_db", -24.0, 24.0);
    let route = engine.handle_midi(&[0xB0, 7, 127]);
    assert_eq!(route.bindings.len(), 1);
    assert_eq!(route.bindings[0].0, "gain_db");
    assert!((route.bindings[0].1 - 24.0).abs() < 1e-4);
}

#[test]
fn engine_router_survives_partial_and_garbage_messages() {
    let engine = AudioEngine::new();
    let route = engine.handle_midi(&[0xB0, 7]);
    assert!(route.bindings.is_empty());
    let route = engine.handle_midi(&[0xF0, 0x90, 1, 2, 0xF7]);
    assert!(route.bindings.is_empty());
    let route = engine.handle_midi(&[0xFF, 0x90, 60, 127]);
    assert!(route.bindings.is_empty());
}

#[test]
fn engine_tracks_tempo_from_footswitch_taps() {
    let engine = AudioEngine::new();
    engine.handle_midi(&[0x90, 36, 100]);
    std::thread::sleep(std::time::Duration::from_millis(120));
    let route = engine.handle_midi(&[0x90, 36, 100]);
    assert!(route.tap_tempo.is_some());
    assert!(route.tap_tempo.unwrap() > 0.0);
}

#[test]
fn engine_midi_learn_suppresses_one_event() {
    let engine = AudioEngine::new();
    assert!(engine.midi_learn("pitch"));
    let route = engine.handle_midi(&[0xB0, 1, 64]);
    assert!(route.bindings.is_empty());
    let route = engine.handle_midi(&[0xB0, 1, 64]);
    assert_eq!(route.bindings.len(), 1);
}

#[test]
fn engine_midi_learn_binds_the_next_control_change() {
    let engine = AudioEngine::new();
    assert!(engine.midi_learn("pitch"));
    let route = engine.handle_midi(&[0xB0, 5, 64]);
    assert_eq!(
        route.learned,
        Some(("pitch".to_string(), ControlSource::new(0, 5)))
    );
    assert!(engine
        .control_bindings()
        .iter()
        .any(|b| b.channel == 0 && b.controller == 5 && b.target == "pitch"));

    let route = engine.handle_midi(&[0xB0, 5, 127]);
    assert_eq!(route.bindings.len(), 1);
    assert_eq!(route.bindings[0].0, "pitch");
    assert!((engine.pitch_semitones() - 24.0).abs() < 1e-4);
}

#[test]
fn engine_forwards_transport_events() {
    let engine = AudioEngine::new();
    let route = engine.handle_midi(&[0xFA]);
    assert_eq!(route.transport, Some(MidiEvent::Start));
}
