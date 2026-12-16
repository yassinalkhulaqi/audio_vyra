//! Tests for rebuilding DSP processors at a new device sample rate.
//!
//! The engine does not know the device rate until a stream starts. Every
//! rate-dependent processor must be able to rebuild its filters and buffers at
//! the real rate without losing the handles the UI writes to.

use aurivo_dsp::{
    eq, AudioProcessor, Delay, DelayParams, Distortion, Gain, Modulation, ModulationParams,
    ParametricEq, PitchShifter, ProcessingPipeline, Reverb, ReverbParams, SmoothedGain, Vocal,
    VocalParams,
};
use std::sync::Arc;

fn assert_finite(buf: &[f32], label: &str) {
    for (i, v) in buf.iter().enumerate() {
        assert!(v.is_finite(), "{label}: sample {i} is {v}");
    }
}

#[test]
fn delay_rebuild_keeps_handle_and_uses_new_rate() {
    let (_delay, handle) = Delay::shared(48_000);
    Delay::update(
        &handle,
        DelayParams {
            time_ms: 250.0,
            feedback: 0.4,
            mix: 0.5,
            damp: 0.2,
        },
    );
    let mut rebuilt = Delay::from_shared(Arc::clone(&handle), 96_000);
    assert!(Arc::ptr_eq(&handle, &rebuilt.params_handle()));

    let mut buf = vec![0.0f32; 30_000];
    buf[0] = 1.0;
    rebuilt.process(&mut buf);
    assert_finite(&buf, "delay 96k");

    let echo = buf
        .iter()
        .enumerate()
        .skip(100)
        .find(|(_, v)| v.abs() > 0.01)
        .map(|(i, _)| i)
        .expect("rebuilt delay must produce an echo");
    let expected = (0.25 * 96_000.0) as usize;
    assert!(
        (echo as isize - expected as isize).abs() < 64,
        "echo at {echo}, expected ~{expected}"
    );
}

#[test]
fn reverb_rebuild_keeps_tail_character() {
    let (_reverb, handle) = Reverb::shared(48_000);
    let params = ReverbParams {
        room_size: 0.7,
        damp: 0.3,
        wet: 0.4,
        dry: 0.8,
    };
    Reverb::update(&handle, params.clone());
    let mut rebuilt = Reverb::from_shared(handle, 96_000);
    let mut impulse = vec![0.0f32; 4096];
    impulse[0] = 1.0;
    rebuilt.process(&mut impulse);
    assert_finite(&impulse, "reverb 96k");
    let tail_energy: f32 = impulse[2048..].iter().map(|v| v.abs()).sum();
    assert!(
        tail_energy > 0.0,
        "reverb tail must persist across the block"
    );
}

#[test]
fn modulation_and_vocal_rebuild_keep_handles() {
    let (_mod_fx, mh) = Modulation::shared(48_000);
    Modulation::update(
        &mh,
        ModulationParams {
            mode: 2,
            rate_hz: 3.0,
            depth: 0.5,
            feedback: 0.2,
            mix: 0.6,
        },
    );
    let mut rebuilt_mod = Modulation::from_shared(Arc::clone(&mh), 96_000);
    let mut buf = vec![0.1f32; 512];
    rebuilt_mod.process(&mut buf);
    assert_finite(&buf, "modulation 96k");

    let (_vocal, vh) = Vocal::shared(48_000);
    Vocal::update(
        &vh,
        VocalParams {
            mode: 2,
            carrier_hz: 80.0,
            vowel: 2.5,
            depth: 0.6,
            mix: 0.7,
        },
    );
    let mut rebuilt_vocal = Vocal::from_shared(vh, 44_100);
    rebuilt_vocal.process(&mut buf);
    assert_finite(&buf, "vocal 44.1k");
}

#[test]
fn eq_rebuild_preserves_bands_and_version() {
    let (_eq, handle) = ParametricEq::shared(48_000);
    eq::set_band(&handle, 0, aurivo_dsp::EqBand::peaking(1200.0, 1.5, 6.0));
    let mut rebuilt = ParametricEq::from_shared(Arc::clone(&handle), 96_000);
    let mut buf = vec![0.2f32; 512];
    rebuilt.process(&mut buf);
    assert_finite(&buf, "eq 96k");
    assert_eq!(handle.lock().unwrap().bands.len(), rebuilt.band_count());
}

#[test]
fn pitch_and_gain_rebuild_keep_shared_controls() {
    let (_pitch, ph) = PitchShifter::shared(48_000);
    PitchShifter::set_semitones_shared(&ph, 7.0);
    let rebuilt = PitchShifter::from_shared(Arc::clone(&ph), 44_100);
    assert!((rebuilt.semitones() - 7.0).abs() < 1e-6);

    let (_gain, gh) = Gain::shared();
    Gain::set_gain_db_shared(&gh, 6.0);
    let mut rebuilt_gain = SmoothedGain::from_shared(gh, 96_000);
    let mut buf = vec![0.1f32; 512];
    rebuilt_gain.process(&mut buf);
    assert_finite(&buf, "gain 96k");
}

#[test]
fn gain_rebuild_keeps_the_same_handle() {
    let gain = Gain::new(0.0);
    let handle = gain.handle();
    let rebuilt = gain.rebuild_at_rate(96_000);
    assert!(Arc::ptr_eq(&handle, &rebuilt.handle()));
}

#[test]
fn smoothed_gain_rebuild_still_tracks_the_shared_control() {
    let (gain_proc, handle) = SmoothedGain::shared(48_000);
    let mut rebuilt = gain_proc.rebuild_at_rate(96_000);
    Gain::set_gain_db_shared(&handle, -6.0);

    let mut buf = vec![1.0f32; 4800];
    rebuilt.process(&mut buf);
    let expected = 10f32.powf(-6.0 / 20.0);
    let last = *buf.last().unwrap();
    assert!(
        (last - expected).abs() < 1e-2,
        "rebuilt smoothed gain ignored the shared handle: {last} != {expected}"
    );
}

#[test]
fn trait_rebuild_preserves_names_order_and_bypass() {
    let mut pipeline = ProcessingPipeline::new(48_000);
    let (gain, _) = SmoothedGain::shared(48_000);
    let (delay, _) = Delay::shared(48_000);
    let (reverb, _) = Reverb::shared(48_000);
    let (dist, _) = Distortion::shared(48_000);
    let (mod_fx, _) = Modulation::shared(48_000);
    let (eq, _) = ParametricEq::shared(48_000);
    let (pitch, _) = PitchShifter::shared(48_000);
    let (vocal, _) = Vocal::shared(48_000);
    pipeline.add(Box::new(gain));
    pipeline.add(Box::new(delay));
    pipeline.add(Box::new(reverb));
    pipeline.add(Box::new(dist));
    pipeline.add(Box::new(mod_fx));
    pipeline.add(Box::new(eq));
    pipeline.add(Box::new(pitch));
    pipeline.add(Box::new(vocal));
    pipeline.set_bypass(2, true);

    let old_names = pipeline.names();
    let mut rebuilt = ProcessingPipeline::new(96_000);
    for processor in pipeline.take() {
        rebuilt.add(
            processor
                .rebuild_at(96_000)
                .expect("processor must rebuild"),
        );
    }
    assert_eq!(rebuilt.names(), old_names);
    assert!(rebuilt.bypass(2));
    let mut buf = vec![0.05f32; 1024];
    rebuilt.process(&mut buf);
    assert_finite(&buf, "rebuilt pipeline");
}

#[test]
fn processors_without_shared_state_still_rebuild() {
    let gate = aurivo_dsp::NoiseGate::new(-40.0, 5.0, 50.0, 48_000.0);
    let rebuilt = gate.rebuild_at(96_000).expect("gate rebuilds");
    assert_eq!(rebuilt.name(), "gate");

    let comp = aurivo_dsp::Compressor::new(-18.0, 3.0, 10.0, 100.0, 2.0, 48_000.0);
    let rebuilt = comp.rebuild_at(96_000).expect("compressor rebuilds");
    assert_eq!(rebuilt.name(), "compressor");

    let lowpass = aurivo_dsp::Biquad::new_lowpass(1000.0, 0.707, 48_000.0);
    let rebuilt = lowpass.rebuild_at(96_000).expect("biquad rebuilds");
    assert_eq!(rebuilt.name(), "highpass");
}
