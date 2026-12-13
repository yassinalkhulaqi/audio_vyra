//! Golden-vector tests for deterministic DSP behaviour.
//!
//! Each test renders a fixed signal through a fixed processor and compares a
//! tolerant fingerprint (peak, RMS and per-block RMS) with a stored value.
//!
//! Exact bit checksums are deliberately not used: `sin`, `cos`, `tanh` and
//! `powf` differ between platforms in the last bits, and a hash of quantised
//! samples flips completely when a single sample lands on the other side of a
//! rounding boundary. That made the previous checksum vectors fail on Linux
//! even though the DSP output differed by less than one ulp per sample. The
//! fingerprint keeps the intent - detect meaningful changes in filter
//! coefficients, envelopes or gain staging - while tolerating platform math
//! differences (relative tolerance of 0.1%).
//!
//! If a processor is intentionally changed, update the values and explain why
//! in the commit message. Never regenerate a vector just to make a test pass.

use aurivo_dsp::{
    Biquad, Compressor, Delay, DelayParams, Distortion, DistortionParams, Gain, Modulation,
    NoiseGate, ParametricEq, PeakLimiter, PitchShifter, ProcessingPipeline, Reverb, Vocal,
};

const SR: u32 = 48_000;
const BLOCKS: usize = 8;
const TOLERANCE: f64 = 1e-3;

#[derive(Debug, Clone, Copy)]
struct Fingerprint {
    peak: f32,
    rms: f64,
    blocks: [f64; BLOCKS],
}

fn fingerprint(buf: &[f32]) -> Fingerprint {
    let peak = buf.iter().fold(0f32, |m, v| m.max(v.abs()));
    let energy = |slice: &[f32]| {
        if slice.is_empty() {
            return 0.0;
        }
        let sum: f64 = slice.iter().map(|v| (*v as f64) * (*v as f64)).sum();
        (sum / slice.len() as f64).sqrt()
    };
    let rms = energy(buf);
    let chunk = buf.len().div_ceil(BLOCKS).max(1);
    let mut blocks = [0f64; BLOCKS];
    for (index, block) in blocks.iter_mut().enumerate() {
        let start = index * chunk;
        let end = ((index + 1) * chunk).min(buf.len());
        if start < end {
            *block = energy(&buf[start..end]);
        }
    }
    Fingerprint { peak, rms, blocks }
}

fn close(actual: f64, golden: f64) -> bool {
    (actual - golden).abs() <= TOLERANCE * actual.abs().max(golden.abs()) + 1e-9
}

fn assert_fingerprint(out: &[f32], golden: Fingerprint, label: &str) {
    let actual = fingerprint(out);
    assert!(
        close(actual.peak as f64, golden.peak as f64),
        "{label}: peak {} != golden {}",
        actual.peak,
        golden.peak
    );
    assert!(
        close(actual.rms, golden.rms),
        "{label}: rms {} != golden {}",
        actual.rms,
        golden.rms
    );
    for (index, (actual, golden)) in actual.blocks.iter().zip(golden.blocks).enumerate() {
        assert!(
            close(*actual, golden),
            "{label}: block {index} rms {actual} != golden {golden}"
        );
    }
}

macro_rules! golden {
    ($peak:expr, $rms:expr, [$($block:expr),* $(,)?]) => {
        Fingerprint { peak: $peak, rms: $rms, blocks: [$($block),*] }
    };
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
    assert_fingerprint(
        &out,
        golden!(
            0.4988156,
            0.35282518336369695,
            [
                0.35132187810895005,
                0.35497449367892253,
                0.3518401310347006,
                0.3513218754504274,
                0.35497455195651684,
                0.3518402122482029,
                0.3513219847404902,
                0.3549743434310226,
            ]
        ),
        "gain +6 dB",
    );
}

#[test]
fn highpass_eighty_hz_is_stable() {
    let out = run(
        Biquad::new_highpass(80.0, 0.707, SR as f32),
        tone(4096, 1000.0, 0.25),
    );
    assert_fingerprint(
        &out,
        golden!(
            0.2709871,
            0.17680876939195575,
            [
                0.17592578797064282,
                0.1779032125377497,
                0.17610647283424474,
                0.17629662483622718,
                0.17790915232315888,
                0.17610647048926675,
                0.17629664277352922,
                0.17790907841457312,
            ]
        ),
        "highpass 80 Hz",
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
    assert_fingerprint(
        &out,
        golden!(
            0.6,
            0.00937500037252903,
            [0.026516505348166745, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,]
        ),
        "delay tail",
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
    assert_fingerprint(
        &out,
        golden!(
            0.64972603,
            0.5009178205556207,
            [
                0.505687351910126,
                0.490997579866634,
                0.5016855553609457,
                0.510552577698574,
                0.49272507564608375,
                0.49655892466151474,
                0.5125142878631135,
                0.4961642773689222,
            ]
        ),
        "distortion tanh",
    );
}

#[test]
fn compressor_envelope_is_stable() {
    let p = Compressor::new(-18.0, 3.0, 10.0, 100.0, 2.0, SR as f32);
    let out = run(p, tone(4096, 220.0, 0.9));
    assert_fingerprint(
        &out,
        golden!(
            1.1329359,
            0.3239810094667105,
            [
                0.5949376141623313,
                0.31680224675333823,
                0.2800554411370774,
                0.26576163017320775,
                0.24466643718870862,
                0.2421854153997621,
                0.24808071406153726,
                0.23722426494006432,
            ]
        ),
        "compressor envelope",
    );
}

#[test]
fn limiter_ceiling_is_stable() {
    let out = run(PeakLimiter::new(SR), tone(2048, 1000.0, 2.0));
    assert_fingerprint(
        &out,
        golden!(
            0.98,
            0.6146916304727511,
            [
                0.8511963256565831,
                0.7123103592766383,
                0.6003136519714783,
                0.5565810212333457,
                0.5318577992741795,
                0.5358644998956956,
                0.5304264734994986,
                0.5189513784691706,
            ]
        ),
        "limiter ceiling",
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

    assert_fingerprint(
        &buf,
        golden!(
            0.30281088,
            0.07051408486192286,
            [
                0.0,
                0.0,
                0.09152814504820779,
                0.08123223569699639,
                0.07306132398220244,
                0.08167704513296245,
                0.0790353793424026,
                0.08090812015821074,
            ]
        ),
        "full default chain",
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
    assert_fingerprint(
        &buf,
        golden!(0.0, 0.0, [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
        "silence",
    );
}
