//! Dependency-free microbenchmarks for the DSP chain.
//!
//! Run with `cargo bench -p aurivo-dsp`. Each processor is measured on 128-sample
//! blocks, the same block size a typical audio callback uses. Numbers are
//! reported in nanoseconds per sample so effects can be compared regardless of
//! their internal state size.
//!
//! These are deliberately simple wall-clock measurements, not statistically
//! rigorous criterion benches: they exist to catch order-of-magnitude
//! regressions in CI or on a developer machine without adding dependencies.

use aurivo_dsp::{
    Biquad, Compressor, Delay, Distortion, Gain, LimiterParams, Modulation, NoiseGate,
    ParametricEq, PeakLimiter, PitchShifter, ProcessingPipeline, Reverb, Vocal,
};
use std::time::Instant;

const SR: u32 = 48_000;
const BLOCK: usize = 128;
const BLOCKS: usize = 8_000;

fn signal() -> Vec<f32> {
    (0..BLOCK)
        .map(|i| {
            let t = i as f32 / SR as f32;
            0.25 * (std::f32::consts::TAU * 440.0 * t).sin()
                + 0.1 * (std::f32::consts::TAU * 2200.0 * t).sin()
        })
        .collect()
}

fn bench_processor(name: &str, mut p: impl aurivo_dsp::AudioProcessor, samples: &[f32]) {
    let mut buf = vec![0.0; BLOCK];
    for _ in 0..64 {
        buf.copy_from_slice(samples);
        p.process(&mut buf, SR);
    }
    let start = Instant::now();
    for _ in 0..BLOCKS {
        buf.copy_from_slice(samples);
        p.process(&mut buf, SR);
        std::hint::black_box(&buf);
    }
    let elapsed = start.elapsed();
    let per_sample = elapsed.as_nanos() as f64 / (BLOCKS * BLOCK) as f64;
    println!("{name:<16} {per_sample:>8.1} ns/sample");
}

fn main() {
    let samples = signal();
    println!("DSP microbenchmark: {BLOCK}-sample blocks, {BLOCKS} blocks each");
    println!("(nanoseconds per sample, debug or release depending on build)");

    bench_processor("gain", Gain::new(6.0), &samples);
    bench_processor(
        "gate",
        NoiseGate::new(-40.0, 5.0, 50.0, SR as f32),
        &samples,
    );
    bench_processor(
        "compressor",
        Compressor::new(-18.0, 3.0, 10.0, 100.0, 2.0, SR as f32),
        &samples,
    );
    bench_processor(
        "highpass",
        Biquad::new_highpass(80.0, 0.707, SR as f32),
        &samples,
    );
    bench_processor("delay", Delay::new(SR), &samples);
    bench_processor("reverb", Reverb::new(SR), &samples);
    bench_processor("distortion", Distortion::new(SR), &samples);
    bench_processor("modulation", Modulation::new(SR), &samples);
    bench_processor("eq", ParametricEq::new(SR), &samples);
    bench_processor("pitch", PitchShifter::new(SR), &samples);
    bench_processor("vocal", Vocal::new(SR), &samples);
    bench_processor(
        "limiter",
        PeakLimiter::with_params(
            SR,
            LimiterParams {
                threshold_db: -3.0,
                attack_ms: 2.0,
                release_ms: 120.0,
                ceiling: 0.98,
            },
        ),
        &samples,
    );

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
    bench_processor("full chain", pipeline, &samples);
}
