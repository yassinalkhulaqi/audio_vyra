//! Non-finite input must not poison processor state.
//!
//! For every stateful processor: feed a block of NaN, then a block of Inf,
//! then a normal signal, and check (a) every output sample is finite and
//! (b) the effect still does its job afterwards.

use aurivo_dsp::*;

const SR: u32 = 48_000;

fn assert_finite(buf: &[f32], label: &str) {
    for (i, v) in buf.iter().enumerate() {
        assert!(v.is_finite(), "{label}: sample {i} is {v}");
    }
}

fn assert_bounded(buf: &[f32], bound: f32, label: &str) {
    for (i, v) in buf.iter().enumerate() {
        assert!(v.is_finite(), "{label}: sample {i} is {v}");
        assert!(v.abs() <= bound, "{label}: sample {i} is {v} > {bound}");
    }
}

fn sine(hz: f32, n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / SR as f32).sin() * 0.5)
        .collect()
}

fn poison(f: impl Fn(&mut [f32])) -> Vec<f32> {
    let mut buf = vec![0.0f32; 512];
    f(&mut buf);
    buf
}

fn nan_block() -> Vec<f32> {
    poison(|b| b.fill(f32::NAN))
}

fn inf_block() -> Vec<f32> {
    poison(|b| b.fill(f32::INFINITY))
}

fn rms(buf: &[f32]) -> f32 {
    (buf.iter().map(|s| s * s).sum::<f32>() / buf.len() as f32).sqrt()
}

// ---- PeakLimiter (zero-latency path) ----

#[test]
fn peak_limiter_survives_nan_and_inf_and_still_limits() {
    let mut limiter = PeakLimiter::new(SR);
    let mut nan = nan_block();
    limiter.process(&mut nan);
    assert_finite(&nan, "limiter nan block");
    let mut inf = inf_block();
    limiter.process(&mut inf);
    assert_finite(&inf, "limiter inf block");

    let mut loud = vec![2.0f32; 4800];
    limiter.process(&mut loud);
    assert_finite(&loud, "limiter after poison");
    assert!(loud.iter().fold(0.0f32, |m, v| m.max(v.abs())) <= 0.99);

    let mut quiet = vec![0.05f32; 4096];
    limiter.process(&mut quiet);
    assert!(
        quiet.iter().all(|&s| s.abs() > 0.0),
        "limiter muted forever"
    );
}

#[test]
fn peak_limiter_lookahead_survives_nan_and_inf() {
    let mut limiter = PeakLimiter::new(SR);
    limiter.set_lookahead_ms(5.0);
    let mut nan = nan_block();
    limiter.process(&mut nan);
    assert_finite(&nan, "lookahead nan block");
    let mut inf = inf_block();
    limiter.process(&mut inf);
    assert_finite(&inf, "lookahead inf block");

    let mut loud = vec![2.0f32; 4800];
    limiter.process(&mut loud);
    assert_finite(&loud, "lookahead after poison");
    assert!(loud.iter().fold(0.0f32, |m, v| m.max(v.abs())) <= 0.99);
}

#[test]
fn peak_limiter_extreme_finite_input_stays_bounded() {
    for extreme in [f32::MAX, 1.0e30] {
        let mut limiter = PeakLimiter::new(SR);
        let mut buf = vec![extreme; 1024];
        limiter.process(&mut buf);
        assert_bounded(&buf, 1.0, "limiter extreme input");

        let mut lookahead = PeakLimiter::new(SR);
        lookahead.set_lookahead_ms(5.0);
        let mut buf = vec![extreme; 1024];
        lookahead.process(&mut buf);
        assert_bounded(&buf, 1.0, "lookahead limiter extreme input");
    }
}

// ---- LookAheadLimiter ----

#[test]
fn lookahead_limiter_survives_nan_and_inf_and_still_limits() {
    let mut limiter = LookAheadLimiter::new(SR, -6.0, -1.0);
    let mut nan = nan_block();
    limiter.process(&mut nan);
    assert_finite(&nan, "mastering limiter nan block");
    let mut inf = inf_block();
    limiter.process(&mut inf);
    assert_finite(&inf, "mastering limiter inf block");

    let mut loud = vec![2.0f32; 4096];
    limiter.process(&mut loud);
    let ceiling = 10f32.powf(-1.0 / 20.0);
    assert_bounded(&loud, ceiling + 1e-4, "mastering limiter after poison");
}

#[test]
fn lookahead_limiter_leaves_quiet_signal_when_threshold_above_ceiling() {
    // threshold 0 dB > ceiling -6 dB: quiet material must pass untouched.
    let mut limiter = LookAheadLimiter::new(SR, 0.0, -6.0);
    let mut buf = vec![0.25f32; 8192];
    limiter.process(&mut buf);
    assert!(
        (buf[8191] - 0.25).abs() < 1e-3,
        "quiet signal attenuated: {}",
        buf[8191]
    );
}

// ---- Compressor ----

#[test]
fn compressor_survives_nan_and_inf_and_still_compresses() {
    let mut comp = Compressor::new(-30.0, 8.0, 1.0, 100.0, 0.0, SR as f32);
    let mut nan = nan_block();
    comp.process(&mut nan);
    assert_finite(&nan, "compressor nan block");
    let mut inf = inf_block();
    comp.process(&mut inf);
    assert_finite(&inf, "compressor inf block");

    let mut loud = vec![0.9f32; 4096];
    comp.process(&mut loud);
    assert_finite(&loud, "compressor after poison");
    assert!(loud[4095] < 0.9, "compressor no longer reduces gain");
}

#[test]
fn compressor_extreme_finite_input_stays_bounded() {
    for extreme in [f32::MAX, 1.0e30] {
        let mut comp = Compressor::new(-30.0, 8.0, 1.0, 100.0, 0.0, SR as f32);
        let mut buf = vec![extreme; 4096];
        comp.process(&mut buf);
        assert_bounded(&buf, extreme, "compressor extreme input");
    }
}

// ---- NoiseGate ----

#[test]
fn gate_survives_nan_and_inf_and_still_gates() {
    let mut gate = NoiseGate::new(-20.0, 1.0, 50.0, SR as f32);
    let mut nan = nan_block();
    gate.process(&mut nan);
    assert_finite(&nan, "gate nan block");
    let mut inf = inf_block();
    gate.process(&mut inf);
    assert_finite(&inf, "gate inf block");

    let mut quiet = vec![0.0001f32; 4096];
    gate.process(&mut quiet);
    assert!(quiet.iter().all(|&s| s == 0.0), "gate no longer closes");

    let mut loud = vec![0.5f32; 4096];
    gate.process(&mut loud);
    assert!(rms(&loud) > 0.1, "gate no longer opens");
}

// ---- Delay ----

#[test]
fn delay_survives_nan_and_inf_and_still_echoes() {
    let (mut delay, handle) = Delay::shared(SR);
    Delay::update(
        &handle,
        DelayParams {
            time_ms: 5.0,
            feedback: 0.6,
            mix: 1.0,
            damp: 0.0,
        },
    );
    let mut nan = nan_block();
    delay.process(&mut nan);
    assert_finite(&nan, "delay nan block");
    let mut inf = inf_block();
    delay.process(&mut inf);
    assert_finite(&inf, "delay inf block");

    let mut buf = vec![0.0f32; 2048];
    buf[0] = 1.0;
    delay.process(&mut buf);
    assert_finite(&buf, "delay after poison");
    assert!(
        buf.iter().skip(300).any(|&s| s.abs() > 1e-4),
        "delay no longer echoes"
    );
}

// ---- Reverb ----

#[test]
fn reverb_survives_nan_and_inf_and_still_produces_tail() {
    let mut reverb = Reverb::new(SR);
    let mut nan = nan_block();
    reverb.process(&mut nan);
    assert_finite(&nan, "reverb nan block");
    let mut inf = inf_block();
    reverb.process(&mut inf);
    assert_finite(&inf, "reverb inf block");

    let mut buf = vec![0.0f32; 8192];
    buf[0] = 1.0;
    reverb.process(&mut buf);
    assert_finite(&buf, "reverb after poison");
    assert!(
        buf.iter().skip(1000).any(|&s| s.abs() > 1e-5),
        "reverb no longer produces a tail"
    );
}

#[test]
fn reverb_extreme_finite_input_stays_bounded() {
    for extreme in [f32::MAX, 1.0e30] {
        let mut reverb = Reverb::new(SR);
        let mut buf = vec![extreme; 4096];
        reverb.process(&mut buf);
        for (i, v) in buf.iter().enumerate() {
            assert!(v.is_finite(), "reverb extreme input: sample {i} is {v}");
            // dry + 2 * wet gain is at most 3x; compare in f64 so f32::MAX
            // cannot overflow the bound.
            assert!(
                (*v as f64).abs() <= extreme as f64 * 3.0,
                "reverb extreme input: sample {i} is {v}"
            );
        }
    }
}

// ---- Distortion ----

#[test]
fn distortion_survives_nan_and_inf_and_still_shapes() {
    let (mut fx, handle) = Distortion::shared(SR);
    Distortion::update(
        &handle,
        DistortionParams {
            mode: 0,
            drive_db: 12.0,
            tone: 0.5,
            mix: 1.0,
            downsample: 1.0,
            bit_depth: 16.0,
        },
    );
    let mut nan = nan_block();
    fx.process(&mut nan);
    assert_finite(&nan, "distortion nan block");
    let mut inf = inf_block();
    fx.process(&mut inf);
    assert_finite(&inf, "distortion inf block");

    let mut buf = sine(440.0, 2048);
    let original = buf.clone();
    fx.process(&mut buf);
    assert_finite(&buf, "distortion after poison");
    assert!(
        buf.iter().zip(&original).any(|(a, b)| (a - b).abs() > 1e-3),
        "distortion no longer shapes"
    );
}

// ---- Modulation ----

#[test]
fn modulation_survives_nan_and_inf_and_still_modulates() {
    let (mut fx, handle) = Modulation::shared(SR);
    Modulation::update(
        &handle,
        ModulationParams {
            mode: 3,
            rate_hz: 2.0,
            depth: 0.8,
            feedback: 0.0,
            mix: 1.0,
        },
    );
    let mut nan = nan_block();
    fx.process(&mut nan);
    assert_finite(&nan, "modulation nan block");
    let mut inf = inf_block();
    fx.process(&mut inf);
    assert_finite(&inf, "modulation inf block");

    let mut buf = sine(440.0, 4096);
    let original = buf.clone();
    fx.process(&mut buf);
    assert_finite(&buf, "modulation after poison");
    assert!(
        buf.iter().zip(&original).any(|(a, b)| (a - b).abs() > 1e-3),
        "modulation no longer modulates"
    );
}

// ---- Vocal ----

#[test]
fn vocal_survives_nan_and_inf_and_still_processes() {
    let (mut fx, handle) = Vocal::shared(SR);
    Vocal::update(
        &handle,
        VocalParams {
            mode: 0,
            carrier_hz: 40.0,
            vowel: 0.0,
            depth: 0.6,
            mix: 1.0,
        },
    );
    let mut nan = nan_block();
    fx.process(&mut nan);
    assert_finite(&nan, "vocal nan block");
    let mut inf = inf_block();
    fx.process(&mut inf);
    assert_finite(&inf, "vocal inf block");

    let mut buf = sine(440.0, 4096);
    let original = buf.clone();
    fx.process(&mut buf);
    assert_finite(&buf, "vocal after poison");
    assert!(
        buf.iter().zip(&original).any(|(a, b)| (a - b).abs() > 1e-3),
        "vocal no longer processes"
    );
}

#[test]
fn vocal_formant_mode_survives_nan_and_inf() {
    let (mut fx, handle) = Vocal::shared(SR);
    Vocal::update(
        &handle,
        VocalParams {
            mode: 2,
            carrier_hz: 40.0,
            vowel: 2.0,
            depth: 0.6,
            mix: 1.0,
        },
    );
    let mut nan = nan_block();
    fx.process(&mut nan);
    assert_finite(&nan, "vocal formant nan block");
    let mut inf = inf_block();
    fx.process(&mut inf);
    assert_finite(&inf, "vocal formant inf block");

    let mut buf = sine(220.0, 4096);
    fx.process(&mut buf);
    assert_finite(&buf, "vocal formant after poison");
    assert!(rms(&buf) > 1e-6, "formant filter dead after poison");
}

// ---- LevelMeter ----

#[test]
fn meter_reports_finite_peak_and_rms_after_non_finite_input() {
    let meter = LevelMeterProcessor::new();
    meter.process(&[f32::NAN, f32::INFINITY, f32::NEG_INFINITY]);
    assert!(meter.peak().is_finite(), "peak {}", meter.peak());
    assert!(meter.rms().is_finite(), "rms {}", meter.rms());

    meter.process(&[f32::MAX]);
    assert!(meter.peak().is_finite(), "peak {}", meter.peak());
    assert!(meter.rms().is_finite(), "rms {}", meter.rms());

    meter.process(&[0.5, -0.5]);
    assert!((meter.peak() - 0.5).abs() < 1e-6);
    assert!((meter.rms() - 0.5).abs() < 1e-6);
}

// ---- Zero sample rate ----

#[test]
fn zero_sample_rate_does_not_poison_modulation_or_vocal() {
    let (mut mod_fx, mod_handle) = Modulation::shared(0);
    Modulation::update(
        &mod_handle,
        ModulationParams {
            mode: 1,
            rate_hz: 2.0,
            depth: 0.5,
            feedback: 0.5,
            mix: 0.5,
        },
    );
    let mut buf = sine(440.0, 1024);
    mod_fx.process(&mut buf);
    assert_finite(&buf, "modulation at rate 0");

    let (mut vocal, vocal_handle) = Vocal::shared(0);
    Vocal::update(
        &vocal_handle,
        VocalParams {
            mode: 2,
            carrier_hz: 40.0,
            vowel: 1.0,
            depth: 0.6,
            mix: 1.0,
        },
    );
    let mut buf = sine(220.0, 1024);
    vocal.process(&mut buf);
    assert_finite(&buf, "vocal at rate 0");
}
