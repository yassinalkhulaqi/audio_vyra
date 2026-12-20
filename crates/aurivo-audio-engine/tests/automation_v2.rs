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

#[test]
fn automation_state_round_trips_phase_and_tempo() {
    let engine = AudioEngine::new();
    engine.add_automation("gain_db", 1, 2.0, 5.0);
    engine.sync_automation_to_bpm("gain_db", 3);
    engine.set_automation_bpm(90.0);
    assert!(engine.set_automation_phase("gain_db", 0.25));

    let saved = engine.state();
    assert_eq!(saved.automation.routes.len(), 1);
    assert!((saved.automation.bpm - 90.0).abs() < 1e-6);
    assert!((saved.automation.routes[0].phase - 0.25).abs() < 1e-6);
    assert_eq!(saved.automation.routes[0].shape, 1);
    assert_eq!(saved.automation.routes[0].bpm_division, 3);

    let restored = AudioEngine::new();
    restored.apply_state(&saved);
    let again = restored.state();
    assert_eq!(again.automation.routes.len(), 1);
    assert!((again.automation.bpm - 90.0).abs() < 1e-6);
    assert!((again.automation.routes[0].phase - 0.25).abs() < 1e-6);
    assert_eq!(again.automation.routes[0].target, "gain_db");
    assert_eq!(again.automation.routes[0].bpm_division, 3);
}

#[test]
fn hostile_automation_state_is_sanitized() {
    use aurivo_audio_engine::{AutomationRouteState, AutomationState};
    let engine = AudioEngine::new();
    let hostile = AutomationState {
        bpm: f32::NAN,
        routes: (0..40)
            .map(|i| AutomationRouteState {
                target: if i % 2 == 0 {
                    "gain_db".into()
                } else {
                    "x".repeat(4096)
                },
                shape: i32::MAX,
                rate_hz: f32::INFINITY,
                depth: f32::NEG_INFINITY,
                phase: -0.25,
                enabled: true,
                bpm_division: i32::MIN,
            })
            .collect(),
    };
    engine.apply_state(&{
        let mut s = engine.state();
        s.automation = hostile;
        s
    });
    let snapshot = engine.state();
    assert!((snapshot.automation.bpm - 120.0).abs() < 1e-6);
    assert_eq!(snapshot.automation.routes.len(), 16);
    for route in &snapshot.automation.routes {
        assert_eq!(route.shape, 0);
        assert!(route.rate_hz.is_finite());
        assert!(route.depth.is_finite());
        assert!((0.0..1.0).contains(&route.phase));
        assert_eq!(route.bpm_division, -1);
        assert!(route.target.chars().count() <= 64);
    }
    assert!((snapshot.automation.routes[0].phase - 0.75).abs() < 1e-6);
}
