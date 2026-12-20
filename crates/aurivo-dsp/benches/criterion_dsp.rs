//! Criterion benchmarks for the DSP chain.
//!
//! Run with `cargo bench -p aurivo-dsp --bench criterion_dsp`. Each processor is
//! measured on 128-sample blocks - the block size a typical audio callback
//! uses - with setup (processor construction, buffer copy) excluded from the
//! measurement. Reports per-block time with throughput in elements (samples).
//!
//! The dependency-free `dsp_chain` bench stays as the zero-dependency
//! fallback; this one adds statistical rigor and HTML reports.

use aurivo_dsp::{
    AudioProcessor, Biquad, Compressor, Delay, Distortion, Gain, LimiterParams, Modulation,
    NoiseGate, ParametricEq, PeakLimiter, PitchShifter, ProcessingPipeline, Reverb, Vocal,
};
use criterion::{criterion_group, criterion_main, BatchSize, Criterion, Throughput};
use std::hint::black_box;

const SR: u32 = 48_000;
const BLOCK: usize = 128;

fn signal() -> Vec<f32> {
    (0..BLOCK)
        .map(|i| {
            let t = i as f32 / SR as f32;
            0.25 * (std::f32::consts::TAU * 440.0 * t).sin()
                + 0.1 * (std::f32::consts::TAU * 2200.0 * t).sin()
        })
        .collect()
}

fn bench_processor<P>(c: &mut Criterion, name: &str, make: impl Fn() -> P + Copy)
where
    P: AudioProcessor,
{
    let samples = signal();
    let mut group = c.benchmark_group("dsp");
    group.throughput(Throughput::Elements(BLOCK as u64));
    group.bench_function(name, |b| {
        b.iter_batched(
            || (make(), samples.clone()),
            |(mut processor, mut buffer)| {
                processor.process(&mut buffer, SR);
                black_box(&buffer);
            },
            BatchSize::SmallInput,
        );
    });
    group.finish();
}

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

fn dsp(c: &mut Criterion) {
    bench_processor(c, "gain", || Gain::new(6.0));
    bench_processor(c, "gate", || NoiseGate::new(-40.0, 5.0, 50.0, SR as f32));
    bench_processor(c, "compressor", || {
        Compressor::new(-18.0, 3.0, 10.0, 100.0, 2.0, SR as f32)
    });
    bench_processor(c, "highpass", || {
        Biquad::new_highpass(80.0, 0.707, SR as f32)
    });
    bench_processor(c, "delay", || Delay::new(SR));
    bench_processor(c, "reverb", || Reverb::new(SR));
    bench_processor(c, "distortion", || Distortion::new(SR));
    bench_processor(c, "modulation", || Modulation::new(SR));
    bench_processor(c, "eq", || ParametricEq::new(SR));
    bench_processor(c, "pitch", || PitchShifter::new(SR));
    bench_processor(c, "vocal", || Vocal::new(SR));
    bench_processor(c, "limiter", || {
        PeakLimiter::with_params(
            SR,
            LimiterParams {
                threshold_db: -3.0,
                attack_ms: 2.0,
                release_ms: 120.0,
                ceiling: 0.98,
            },
        )
    });
    bench_processor(c, "full_chain", full_chain);
}

criterion_group!(benches, dsp);
criterion_main!(benches);
