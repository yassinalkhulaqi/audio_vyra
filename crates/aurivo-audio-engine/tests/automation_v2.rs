//! Engine tests for tempo-synced automation.

use aurivo_audio_engine::AudioEngine;

#[test]
fn automation_tempo_is_shared_and_route_synced() {
    let engine = AudioEngine::new();
    assert!(engine.add_automation("gain_db", 0, 3.0, 6.0));
    assert!(engine.sync_automation_to_bpm("gain_db", 2));
    engine.set_automation_bpm(60.0);

    assert!((engine.automation_bpm() - 60.0).abs() < 1e-6);
    let info = engine.automation_sync_info();
    assert_eq!(info.len(), 1);
    assert_eq!(info[0].0, "gain_db");
    assert_eq!(info[0].1, 2);
    assert!((info[0].2 - 1.0).abs() < 1e-6);
}

#[test]
fn automation_sync_rejects_unknown_targets_and_divisions() {
    let engine = AudioEngine::new();
    assert!(!engine.sync_automation_to_bpm("missing", 2));
    assert!(!engine.sync_automation_to_bpm("gain_db", 99));
    assert!(engine.add_automation("gain_db", 0, 3.0, 6.0));
    assert!(!engine.sync_automation_to_bpm("gain_db", 99));
    assert!(engine.sync_automation_to_bpm("gain_db", -1));
    let info = engine.automation_sync_info();
    assert_eq!(info[0].1, -1);
}

#[test]
fn hostile_tempo_does_not_break_routes() {
    let engine = AudioEngine::new();
    engine.add_automation("pitch", 0, 1.0, 12.0);
    engine.sync_automation_to_bpm("pitch", 4);
    engine.set_automation_bpm(f32::NAN);
    assert!((engine.automation_bpm() - 120.0).abs() < 1e-6);
    let info = engine.automation_sync_info();
    assert!(info[0].2.is_finite());
}
