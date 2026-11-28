//! Golden-vector tests for deterministic DSP behaviour.
//!
//! Each test renders a fixed signal through a fixed processor and compares a
//! quantised FNV-1a checksum of the output with a stored value. Quantising to
//! milliseconds keeps the vectors stable across platforms whose `sin`, `powf`
//! and `tanh` implementations differ in the last bits, while still detecting
//! any meaningful change in filter coefficients, envelopes or gain staging.
//!
//! If a processor is intentionally changed, update the constant and explain
//! why in the commit message. Never regenerate a vector just to make a test
//! pass.

use aurivo_dsp::{
    Biquad, Compressor, Delay, DelayParams, Distortion, DistortionParams, Gain, Modulation,
    NoiseGate, ParametricEq, PeakLimiter, PitchShifter, ProcessingPipeline, Reverb, Vocal,
};

const SR: u32 = 48_000;

fn checksum(buf: &[f32]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &v in buf {
        let q = (v.clamp(-1000.0, 1000.0) * 1000.0).round() as i32;
        h ^= q as u32 as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

fn tone(len: usize, freq: f32, amp: f32) -> Vec<f32> {
    (0..len)
        .map(|i| amp * (std::f32::consts::TAU * freq * i as f32 / SR as f32).sin())
        .collect()
}

fn impulse(len: usize) -> Vec<f32> {
    let mut buf = vec![0.0; len];
    buf[0] = 1.0;
    buf
}

fn mixed(len: usize) -> Vec<f32> {
    (0..len)
        .map(|i| {
            let t = i as f32 / SR as f32;
            0.35 * (std::f32::consts::TAU * 220.0 * t).sin()
                + 0.2 * (std::f32::consts::TAU * 1000.0 * t).sin()
                + 0.05 * (std::f32::consts::TAU * 5000.0 * t).sin()
        })
        .collect()
}

fn run<P: aurivo_dsp::AudioProcessor>(mut p: P, mut buf: Vec<f32>) -> Vec<f32> {
    p.process(&mut buf, SR);
    buf
}

#[test]
fn gain_plus_six_db_is_stable() {
    let out = run(Gain::new(6.0), tone(4096, 1000.0, 0.25));
    assert_eq!(
        checksum(&out),
        0x1039_6050_60de_0aef,
        "gain +6 dB checksum = {:#x}",
        checksum(&out)
    );
}

#[test]
fn highpass_eighty_hz_is_stable() {
    let out = run(
        Biquad::new_highpass(80.0, 0.707, SR as f32),
        tone(4096, 1000.0, 0.25),
    );
    assert_eq!(
        checksum(&out),
        0xeee9_67bc_da98_da27,
        "highpass checksum = {:#x}",
        checksum(&out)
    );
}

#[test]
fn delay_tail_is_stable() {
    let p = Delay::with_params(
        SR,
        DelayParams {
            time_ms: 250.0,
            feedback: 0.35,
            mix: 0.4,
            damp: 0.2,
        },
    );
    let out = run(p, impulse(4096));
    assert_eq!(
        checksum(&out),
        0x2f11_28d5_bb51_617d,
        "delay checksum = {:#x}",
        checksum(&out)
    );
}

#[test]
fn distortion_tanh_is_stable() {
    let p = Distortion::with_params(
        SR,
        DistortionParams {
            mode: 0,
            drive_db: 12.0,
            tone: 0.6,
            mix: 0.5,
            downsample: 1.0,
            bit_depth: 8.0,
        },
    );
    let out = run(p, tone(2048, 440.0, 0.8));
    assert_eq!(
        checksum(&out),
        0xc6b8_9243_5003_1c62,
        "distortion checksum = {:#x}",
        checksum(&out)
    );
}

#[test]
fn compressor_envelope_is_stable() {
    let p = Compressor::new(-18.0, 3.0, 10.0, 100.0, 2.0, SR as f32);
    let out = run(p, tone(4096, 220.0, 0.9));
    assert_eq!(
        checksum(&out),
        0xd3c5_2cbd_a54e_61a9,
        "compressor checksum = {:#x}",
        checksum(&out)
    );
}

#[test]
fn limiter_ceiling_is_stable() {
    let out = run(PeakLimiter::new(SR), tone(2048, 1000.0, 2.0));
    assert_eq!(
        checksum(&out),
        0x8bf1_4677_cdd4_37d2,
        "limiter checksum = {:#x}",
        checksum(&out)
    );
}

#[test]
fn full_default_chain_is_stable() {
    let input = mixed(8192);
    let mut buf = input.clone();
    let mut pipeline = ProcessingPipeline::new(SR);
    pipeline.add(Box::new(Gain::new(3.0)));
    pipeline.add(Box::new(NoiseGate::new(-40.0, 5.0, 50.0, SR as f32)));
    pipeline.add(Box::new(Compressor::new(
        -18.0, 3.0, 10.0, 100.0, 2.0, SR as f32,
    )));
    pipeline.add(Box::new(Biquad::new_highpass(80.0, 0.707, SR as f32)));
    pipeline.add(Box::new(Delay::new(SR)));
    pipeline.add(Box::new(Reverb::new(SR)));
    pipeline.add(Box::new(Distortion::new(SR)));
    pipeline.add(Box::new(Modulation::new(SR)));
    pipeline.add(Box::new(ParametricEq::new(SR)));
    pipeline.add(Box::new(PitchShifter::new(SR)));
    pipeline.add(Box::new(Vocal::new(SR)));
    pipeline.add(Box::new(PeakLimiter::new(SR)));
    pipeline.process(&mut buf);

    assert_eq!(
        checksum(&buf),
        0x6077_9048_86f8_dbea,
        "full chain checksum = {:#x}",
        checksum(&buf)
    );
}

#[test]
fn silence_stays_silent_through_golden_chain() {
    let mut pipeline = ProcessingPipeline::new(SR);
    pipeline.add(Box::new(Gain::new(12.0)));
    pipeline.add(Box::new(NoiseGate::new(-40.0, 5.0, 50.0, SR as f32)));
    pipeline.add(Box::new(Delay::new(SR)));
    pipeline.add(Box::new(Reverb::new(SR)));
    pipeline.add(Box::new(PeakLimiter::new(SR)));
    let mut buf = vec![0.0; 4096];
    pipeline.process(&mut buf);
    assert_eq!(
        checksum(&buf),
        0xb93a_0c83_ce3b_6325,
        "silence checksum = {:#x}",
        checksum(&buf)
    );
}
