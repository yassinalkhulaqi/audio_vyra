//! Long-run stability: the full chain must stay finite and bounded over
//! minutes of simulated audio, including hostile input.

use aurivo_dsp::{
    Biquad, Compressor, Delay, Distortion, Gain, Modulation, NoiseGate, ParametricEq, PeakLimiter,
    PitchShifter, ProcessingPipeline, Reverb, Vocal,
};

const SR: u32 = 48_000;
const BLOCK: usize = 128;

fn full_chain() -> ProcessingPipeline {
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
    pipeline
}

/// Process `seconds` of audio and return (peak, rms of the last second).
fn run(
    pipeline: &mut ProcessingPipeline,
    seconds: usize,
    source: impl Fn(usize) -> f32,
) -> (f32, f64) {
    let mut buf = vec![0.0f32; BLOCK];
    let mut peak = 0f32;
    let mut last_second_energy = 0f64;
    let mut last_second_len = 0usize;
    let total = seconds * SR as usize;
    let mut index = 0usize;
    while index < total {
        for sample in buf.iter_mut() {
            *sample = source(index);
            index += 1;
        }
        pipeline.process(&mut buf);
        for &v in &buf {
            assert!(v.is_finite(), "non-finite output at sample {index}");
            peak = peak.max(v.abs());
        }
        if index + BLOCK > total.saturating_sub(SR as usize) {
            last_second_energy += buf.iter().map(|v| (*v as f64) * (*v as f64)).sum::<f64>();
            last_second_len += buf.len();
        }
    }
    (
        peak,
        (last_second_energy / last_second_len.max(1) as f64).sqrt(),
    )
}

fn mix(i: usize) -> f32 {
    let t = i as f32 / SR as f32;
    0.4 * (std::f32::consts::TAU * 220.0 * t).sin()
        + 0.2 * (std::f32::consts::TAU * 1500.0 * t).sin()
}

#[test]
fn full_chain_stays_finite_and_bounded_over_minutes() {
    let mut pipeline = full_chain();
    let (peak, tail_rms) = run(&mut pipeline, 60, mix);
    assert!(peak < 4.0, "output peak {peak} is unbounded");
    assert!(tail_rms.is_finite());
}

#[test]
fn full_chain_survives_hostile_input() {
    let mut pipeline = full_chain();
    let (peak, _) = run(&mut pipeline, 10, |i| match (i / (SR as usize / 2)) % 4 {
        0 => 1.0,
        1 => -1.0,
        2 => {
            if i % 2 == 0 {
                1.0
            } else {
                -1.0
            }
        }
        _ => 0.0,
    });
    assert!(peak < 4.0, "hostile input drove the output to {peak}");
}
