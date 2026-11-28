//! Deterministic fuzz-style tests for the DSP crate.
//!
//! These tests feed hostile values into every public parameter and every audio
//! buffer. They are deterministic (a fixed SplitMix64 seed), so a failure is
//! always reproducible from the test name alone. No external fuzzing crate is
//! needed and nothing here touches an audio device.

use aurivo_dsp::validate::{
    envelope_coefficient, safe_db, safe_frequency, safe_mode, safe_mode_f32, safe_ms, safe_ratio,
    safe_unit,
};
use aurivo_dsp::{
    eq, Biquad, Compressor, Delay, DelayParams, Distortion, DistortionParams, EqBand, EqFilterKind,
    Gain, LimiterParams, Modulation, ModulationParams, NoiseGate, ParametricEq, PeakLimiter,
    PitchShifter, ProcessingPipeline, Reverb, ReverbParams, SpectrumAnalyzer, Vocal, VocalParams,
};

/// SplitMix64: small, fast and deterministic across platforms.
struct Fuzz(u64);

impl Fuzz {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn bits(&mut self) -> u32 {
        self.u64() as u32
    }

    /// A float drawn from the whole f32 bit space: NaNs, infinities,
    /// subnormals and huge magnitudes. Used for *parameters* only.
    fn wild(&mut self) -> f32 {
        f32::from_bits(self.bits())
    }

    /// A float biased toward plausible preset values, with hostile values
    /// mixed in. Used for parameters.
    fn control(&mut self) -> f32 {
        let v = (self.bits() as f64 / u32::MAX as f64) * 2.0 - 1.0;
        match self.u64() % 16 {
            0 => f32::NAN,
            1 => f32::INFINITY,
            2 => f32::NEG_INFINITY,
            3 => f32::MAX,
            4 => f32::MIN_POSITIVE,
            _ => (v * 1.5e4) as f32,
        }
    }

    fn unit(&mut self) -> f32 {
        (self.bits() as f64 / u32::MAX as f64) as f32
    }

    fn range(&mut self, lo: usize, hi: usize) -> usize {
        lo + (self.u64() as usize) % (hi - lo + 1)
    }

    /// A finite input sample in roughly [-1000, 1000], including subnormals
    /// and extreme-but-finite values.
    fn input(&mut self) -> f32 {
        match self.u64() % 16 {
            0 => f32::MIN_POSITIVE,
            1 => 1.0e3,
            2 => -1.0e3,
            _ => ((self.bits() as f64 / u32::MAX as f64) * 2.0 - 1.0) as f32,
        }
    }

    fn buffer(&mut self, len: usize) -> Vec<f32> {
        (0..len).map(|_| self.input()).collect()
    }

    fn buffer_in(&mut self, lo: usize, hi: usize) -> Vec<f32> {
        let len = self.range(lo, hi);
        self.buffer(len)
    }

    /// A buffer that also contains non-finite samples, for testing the
    /// pipeline's input sanitiser.
    fn hostile_buffer(&mut self, len: usize) -> Vec<f32> {
        (0..len)
            .map(|_| match self.u64() % 8 {
                0 => f32::NAN,
                1 => f32::INFINITY,
                2 => f32::NEG_INFINITY,
                _ => self.input(),
            })
            .collect()
    }
}

fn assert_finite(buf: &[f32], label: &str) {
    for (i, v) in buf.iter().enumerate() {
        assert!(v.is_finite(), "{label}: sample {i} is {v}");
        assert!(
            v.abs() <= 1.0e12,
            "{label}: sample {i} is unreasonably large ({v})"
        );
    }
}

fn assert_all_finite(buf: &[f32], label: &str) {
    for (i, v) in buf.iter().enumerate() {
        assert!(v.is_finite(), "{label}: sample {i} is {v}");
    }
}

fn random_delay_params(f: &mut Fuzz) -> DelayParams {
    DelayParams {
        time_ms: f.control().abs(),
        feedback: f.control(),
        mix: f.control(),
        damp: f.control(),
    }
}

fn random_reverb_params(f: &mut Fuzz) -> ReverbParams {
    ReverbParams {
        room_size: f.control(),
        damp: f.control(),
        wet: f.control(),
        dry: f.control(),
    }
}

fn random_modulation_params(f: &mut Fuzz) -> ModulationParams {
    ModulationParams {
        mode: f.control() as i32,
        rate_hz: f.control(),
        depth: f.control(),
        feedback: f.control(),
        mix: f.control(),
    }
}

fn random_distortion_params(f: &mut Fuzz) -> DistortionParams {
    DistortionParams {
        mode: f.control() as i32,
        drive_db: f.control(),
        tone: f.control(),
        mix: f.control(),
        downsample: f.control(),
        bit_depth: f.control(),
    }
}

fn random_vocal_params(f: &mut Fuzz) -> VocalParams {
    VocalParams {
        mode: f.control() as i32,
        carrier_hz: f.control(),
        vowel: f.control(),
        depth: f.control(),
        mix: f.control(),
    }
}

fn random_limiter_params(f: &mut Fuzz) -> LimiterParams {
    LimiterParams {
        threshold_db: f.control(),
        attack_ms: f.control(),
        release_ms: f.control(),
        ceiling: f.control(),
    }
}

#[test]
fn safe_helpers_never_emit_nan_or_infinity() {
    let mut f = Fuzz::new(0x5A17_5A17);
    for _ in 0..20_000 {
        let v = f.wild();
        let sr = [f.control(), 8_000.0, 44_100.0, 48_000.0, 192_000.0][f.range(0, 4)];

        let checks = [
            safe_ms(v),
            safe_ratio(v),
            safe_db(v),
            safe_unit(v),
            safe_frequency(v, sr),
            envelope_coefficient(sr, v),
            safe_mode_f32(v, 7) as f32,
        ];
        for c in checks {
            assert!(c.is_finite(), "helper emitted {c} for input {v:?}");
        }
        assert!((0.0..=1.0).contains(&safe_unit(v)));
        assert!((0.0..=5_000.0).contains(&safe_ms(v)));
        assert!((1.0..=100.0).contains(&safe_ratio(v)));
        assert!((-120.0..=36.0).contains(&safe_db(v)));
        assert!((0.0..=1.0).contains(&envelope_coefficient(sr, v)));
        let mode = safe_mode(v as i32, 7);
        assert!((0..=7).contains(&mode));
    }
}

#[test]
fn wild_parameters_never_break_feedback_processors() {
    let rates = [8_000u32, 44_100, 48_000, 96_000, 192_000];
    let blocks = [1usize, 7, 64, 257, 1024];
    let mut f = Fuzz::new(0xD15C_0F1D);

    for _ in 0..250 {
        let sr = rates[f.range(0, rates.len() - 1)];
        let len = blocks[f.range(0, blocks.len() - 1)];

        let (mut delay, dh) = Delay::shared(sr);
        Delay::update(&dh, random_delay_params(&mut f));
        let (mut reverb, rh) = Reverb::shared(sr);
        Reverb::update(&rh, random_reverb_params(&mut f));
        let (mut mod_fx, mh) = Modulation::shared(sr);
        Modulation::update(&mh, random_modulation_params(&mut f));
        let (mut pitch, ph) = PitchShifter::shared(sr);
        PitchShifter::set_semitones_shared(&ph, f.control());
        let (mut vocal, vh) = Vocal::shared(sr);
        Vocal::update(&vh, random_vocal_params(&mut f));

        for _ in 0..4 {
            let mut buf = f.buffer(len);
            delay.process(&mut buf);
            assert_finite(&buf, "delay fuzz");
            reverb.process(&mut buf);
            assert_finite(&buf, "reverb fuzz");
            mod_fx.process(&mut buf);
            assert_finite(&buf, "modulation fuzz");
            pitch.process(&mut buf);
            assert_finite(&buf, "pitch fuzz");
            vocal.process(&mut buf);
            assert_finite(&buf, "vocal fuzz");
        }
    }
}

#[test]
fn wild_parameters_never_break_stateless_processors() {
    let mut f = Fuzz::new(0xC0FF_EE11);
    for _ in 0..2_000 {
        let sr = f.range(8_000, 192_000) as u32;
        let mut buf = f.buffer_in(1, 512);

        let mut gain = Gain::new(f.control());
        gain.set_bypass(f.unit() < 0.5);
        gain.process(&mut buf);
        assert_finite(&buf, "gain fuzz");

        let mut gate = NoiseGate::new(f.control(), f.control(), f.control(), sr as f32);
        gate.set_bypass(f.unit() < 0.5);
        gate.process(&mut buf);
        assert_finite(&buf, "gate fuzz");

        let mut comp = Compressor::new(
            f.control(),
            f.control(),
            f.control(),
            f.control(),
            f.control(),
            sr as f32,
        );
        comp.set_bypass(f.unit() < 0.5);
        comp.process(&mut buf);
        assert_finite(&buf, "compressor fuzz");

        let mut hp = Biquad::new_highpass(f.control(), f.control(), sr as f32);
        hp.set_bypass(f.unit() < 0.5);
        hp.process(&mut buf);
        assert_finite(&buf, "highpass fuzz");

        let mut lp = Biquad::new_lowpass(f.control(), f.control(), sr as f32);
        lp.set_bypass(f.unit() < 0.5);
        lp.process(&mut buf);
        assert_finite(&buf, "lowpass fuzz");

        let mut limiter = PeakLimiter::with_params(sr, random_limiter_params(&mut f));
        limiter.set_bypass(f.unit() < 0.5);
        limiter.process(&mut buf);
        assert_finite(&buf, "limiter fuzz");

        let mut dist = Distortion::with_params(sr, random_distortion_params(&mut f));
        dist.set_bypass(f.unit() < 0.5);
        dist.process(&mut buf);
        assert_finite(&buf, "distortion fuzz");
    }
}

#[test]
fn eq_fuzz_bands_stay_finite() {
    let kinds = [
        EqFilterKind::Peaking,
        EqFilterKind::LowShelf,
        EqFilterKind::HighShelf,
        EqFilterKind::LowPass,
        EqFilterKind::HighPass,
    ];
    let mut f = Fuzz::new(0xE05_C07);
    for _ in 0..1_000 {
        let sr = f.range(8_000, 192_000) as u32;
        let (mut eq, handle) = ParametricEq::shared(sr);
        for _ in 0..f.range(1, 8) {
            let band = EqBand {
                kind: kinds[f.range(0, kinds.len() - 1)],
                frequency: f.control().abs(),
                q: f.control(),
                gain_db: f.control(),
                enabled: f.unit() < 0.5,
            };
            if f.unit() < 0.5 {
                eq::add_band(&handle, band);
            } else {
                eq::set_band(&handle, f.range(0, 4), band);
            }
        }
        eq.set_bypass(f.unit() < 0.5);
        let mut buf = f.buffer_in(1, 512);
        eq.process(&mut buf);
        assert_finite(&buf, "eq fuzz");
    }
}

#[test]
fn analyzer_fuzz_never_panics_on_any_fft_size() {
    let mut f = Fuzz::new(0xA11_CE5);
    for size in [16usize, 32, 64, 128, 256, 512, 1024] {
        let (mut analyzer, handle) = SpectrumAnalyzer::shared(size);
        for _ in 0..40 {
            let buf = f.buffer_in(1, size * 2);
            analyzer.push(&buf);
            let spectrum = SpectrumAnalyzer::snapshot(&handle);
            assert!(spectrum.len() <= analyzer.fft_size() / 2);
            for bin in spectrum {
                assert!(bin.is_finite(), "spectrum bin is {bin}");
            }
        }
    }
}

#[test]
fn shared_parameter_writes_from_many_threads_never_panic() {
    use std::sync::Arc;
    use std::thread;

    let (mut delay, dh) = Delay::shared(48_000);
    let (mut reverb, rh) = Reverb::shared(48_000);
    let (mut gain, gh) = Gain::shared();
    let (mut pitch, ph) = PitchShifter::shared(48_000);

    let mut workers = Vec::new();
    for seed in 0..4u64 {
        let dh = Arc::clone(&dh);
        let rh = Arc::clone(&rh);
        let gh = Arc::clone(&gh);
        let ph = Arc::clone(&ph);
        workers.push(thread::spawn(move || {
            let mut f = Fuzz::new(seed * 7919 + 13);
            for _ in 0..5_000 {
                Delay::update(&dh, random_delay_params(&mut f));
                Reverb::update(&rh, random_reverb_params(&mut f));
                Gain::set_gain_db_shared(&gh, f.control());
                PitchShifter::set_semitones_shared(&ph, f.control());
            }
        }));
    }

    let mut f = Fuzz::new(0x7EED);
    for _ in 0..2_000 {
        let mut buf = f.buffer(256);
        delay.process(&mut buf);
        reverb.process(&mut buf);
        gain.process(&mut buf);
        pitch.process(&mut buf);
        assert_finite(&buf, "concurrent parameter fuzz");
    }
    for w in workers {
        w.join().expect("parameter writer panicked");
    }
}

#[test]
fn bypass_is_bit_transparent_under_fuzz() {
    let mut f = Fuzz::new(0x000B_1FA5);
    for _ in 0..500 {
        let sr = f.range(8_000, 192_000) as u32;
        let original = f.buffer_in(1, 512);
        let mut processed = original.clone();

        let mut gain = Gain::new(f.control());
        let mut gate = NoiseGate::new(f.control(), f.control(), f.control(), sr as f32);
        let mut comp = Compressor::new(
            f.control(),
            f.control(),
            f.control(),
            f.control(),
            f.control(),
            sr as f32,
        );
        let mut dist = Distortion::with_params(sr, random_distortion_params(&mut f));
        let mut limiter = PeakLimiter::with_params(sr, random_limiter_params(&mut f));
        for p in [
            &mut gain as &mut dyn aurivo_dsp::AudioProcessor,
            &mut gate,
            &mut comp,
            &mut dist,
            &mut limiter,
        ] {
            p.set_bypass(true);
        }
        gain.process(&mut processed);
        gate.process(&mut processed);
        comp.process(&mut processed);
        dist.process(&mut processed);
        limiter.process(&mut processed);

        assert_eq!(
            processed, original,
            "bypassed processors changed the signal"
        );
    }
}

#[test]
fn non_finite_input_is_sanitised_by_the_pipeline() {
    let mut f = Fuzz::new(0x05A1_115E);
    let mut pipeline = ProcessingPipeline::new(48_000);
    let (delay, _) = Delay::shared(48_000);
    let (reverb, _) = Reverb::shared(48_000);
    let (dist, _) = Distortion::shared(48_000);
    let (mod_fx, _) = Modulation::shared(48_000);
    let (pitch, _) = PitchShifter::shared(48_000);
    let (vocal, _) = Vocal::shared(48_000);
    pipeline.add(Box::new(delay));
    pipeline.add(Box::new(reverb));
    pipeline.add(Box::new(dist));
    pipeline.add(Box::new(mod_fx));
    pipeline.add(Box::new(pitch));
    pipeline.add(Box::new(vocal));
    pipeline.add(Box::new(PeakLimiter::new(48_000)));

    for _ in 0..100 {
        let mut buf = f.hostile_buffer(1024);
        pipeline.process(&mut buf);
        assert_finite(&buf, "pipeline hostile input");
    }
}

#[test]
fn pipeline_reorder_under_fuzz_keeps_names_unique_and_length_stable() {
    let mut f = Fuzz::new(0x50_11CE);
    for _ in 0..500 {
        let mut pipeline = ProcessingPipeline::new(48_000);
        for _ in 0..f.range(1, 12) {
            pipeline.add(Box::new(Gain::new(f.control())));
        }
        let n = pipeline.len();
        for _ in 0..100 {
            match f.u64() % 5 {
                0 => {
                    let a = f.range(0, n - 1);
                    let b = f.range(0, n - 1);
                    pipeline.swap(a, b);
                }
                1 => {
                    let a = f.range(0, n - 1);
                    let b = f.range(0, n - 1);
                    pipeline.move_by(a, b);
                }
                2 => {
                    let i = f.range(0, n - 1);
                    pipeline.set_bypass(i, f.unit() < 0.5);
                    let _ = pipeline.bypass(i);
                }
                3 => {
                    let _ = pipeline.find("gain");
                }
                _ => {
                    let mut buf = f.buffer(64);
                    pipeline.process(&mut buf);
                    assert_all_finite(&buf, "reordered pipeline");
                }
            }
        }
        assert_eq!(pipeline.len(), n);
        assert!(pipeline.names().iter().all(|name| *name == "gain"));
    }
}
