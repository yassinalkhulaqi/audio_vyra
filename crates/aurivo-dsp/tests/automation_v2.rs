//! Tempo-synced automation tests.

use aurivo_dsp::{AutomationBank, AutomationRoute, BpmDivision, Lfo, LfoShape};

#[test]
fn bpm_divisions_convert_to_cycles_per_second() {
    let mut lfo = Lfo::new(LfoShape::Sine, 1.0, 0.5);
    lfo.set_rate_from_bpm(120.0, BpmDivision::Quarter);
    assert!((lfo.rate() - 2.0).abs() < 1e-6);
    lfo.set_rate_from_bpm(120.0, BpmDivision::Eighth);
    assert!((lfo.rate() - 4.0).abs() < 1e-6);
    lfo.set_rate_from_bpm(120.0, BpmDivision::Whole);
    assert!((lfo.rate() - 0.5).abs() < 1e-6);
    lfo.set_rate_from_bpm(120.0, BpmDivision::DottedEighth);
    assert!((lfo.rate() - 8.0 / 3.0).abs() < 1e-5);
}

#[test]
fn hostile_bpm_values_fall_back_to_a_safe_tempo() {
    let mut lfo = Lfo::new(LfoShape::Sine, 1.0, 0.5);
    for bpm in [f32::NAN, f32::INFINITY, -120.0, 0.0] {
        lfo.set_rate_from_bpm(bpm, BpmDivision::Quarter);
        assert!((lfo.rate() - 2.0).abs() < 1e-6);
    }
    lfo.set_rate(f32::NAN);
    assert!(lfo.rate().is_finite());
}

#[test]
fn bank_tempo_updates_every_synced_route() {
    let mut bank = AutomationBank::new();
    bank.add(AutomationRoute::new("gain_db", LfoShape::Sine, 3.0, 0.5));
    bank.add(AutomationRoute::new("pitch", LfoShape::Triangle, 5.0, 2.0));
    assert!(bank.sync_route("gain_db", Some(BpmDivision::Quarter)));
    assert!(bank.sync_route("pitch", Some(BpmDivision::Eighth)));
    assert!(!bank.sync_route("missing", Some(BpmDivision::Quarter)));

    bank.set_bpm(60.0);
    let info = bank
        .routes()
        .iter()
        .map(|r| (r.target.clone(), r.lfo.rate()))
        .collect::<Vec<_>>();
    assert_eq!(info[0].1, 1.0);
    assert_eq!(info[1].1, 2.0);

    bank.set_bpm(120.0);
    assert_eq!(bank.routes()[0].lfo.rate(), 2.0);
    assert_eq!(bank.bpm(), 120.0);
}

#[test]
fn clearing_sync_restores_the_free_rate() {
    let mut bank = AutomationBank::new();
    bank.add(AutomationRoute::new("gain_db", LfoShape::Sine, 3.0, 0.5));
    bank.sync_route("gain_db", Some(BpmDivision::Quarter));
    assert!(bank.sync_route("gain_db", None));
    assert!(bank.routes()[0].bpm_division().is_none());
    assert!((bank.routes()[0].lfo.rate() - 3.0).abs() < 1e-6);
}

#[test]
fn tempo_synced_offsets_stay_bounded() {
    let mut bank = AutomationBank::new();
    bank.add(AutomationRoute::new("pitch", LfoShape::Saw, 1.0, 12.0));
    bank.sync_route("pitch", Some(BpmDivision::Sixteenth));
    bank.set_bpm(180.0);
    for _ in 0..500 {
        let offsets = bank.sample_all(1.0 / 48000.0);
        for (_, value) in offsets {
            assert!(value.is_finite());
            assert!(value.abs() <= 12.0);
        }
    }
}
