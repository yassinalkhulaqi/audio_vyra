//! EQ real-time safety regressions: band cap enforcement, repeated parameter
//! version updates while processing, and rebuilds preserving the band list.

use aurivo_dsp::eq::{self, MAX_EQ_BANDS};
use aurivo_dsp::{EqBand, ParametricEq};
use std::sync::Arc;

fn sine(sr: u32, hz: f32, n: usize) -> Vec<f32> {
    (0..n)
        .map(|i| (2.0 * std::f32::consts::PI * hz * i as f32 / sr as f32).sin() * 0.5)
        .collect()
}

fn assert_finite(buf: &[f32]) {
    for &s in buf {
        assert!(s.is_finite(), "non-finite sample in output");
    }
}

#[test]
fn add_band_is_capped_at_max_eq_bands() {
    let (_eq, handle) = ParametricEq::shared(48_000);
    while eq::snapshot(&handle).len() < MAX_EQ_BANDS {
        assert!(eq::add_band(&handle, EqBand::peaking(1000.0, 1.0, 3.0)));
    }
    assert!(!eq::add_band(&handle, EqBand::peaking(2000.0, 1.0, 3.0)));
    assert_eq!(eq::snapshot(&handle).len(), MAX_EQ_BANDS);
}

#[test]
fn oversized_shared_band_list_is_clamped_when_processing() {
    let (mut fx, handle) = ParametricEq::shared(48_000);
    {
        let mut params = handle.lock().unwrap();
        for i in 0..MAX_EQ_BANDS + 8 {
            params
                .bands
                .push(EqBand::peaking(500.0 + i as f32 * 100.0, 1.0, 1.0));
            params.touch();
        }
    }
    let mut buf = sine(48_000, 440.0, 256);
    fx.process(&mut buf);
    assert_finite(&buf);
    assert_eq!(fx.band_count(), MAX_EQ_BANDS);
}

#[test]
fn many_version_updates_while_processing_keep_filtering_correct() {
    let sr = 48_000;
    let (mut fx, handle) = ParametricEq::shared(sr);
    while eq::snapshot(&handle).len() < MAX_EQ_BANDS {
        assert!(eq::add_band(&handle, EqBand::peaking(1000.0, 1.0, 0.0)));
    }
    // A 0 dB peaking band is the identity filter, so the output must track the
    // input exactly even though every iteration publishes a new version.
    let input = sine(sr, 440.0, 512);
    for i in 0..1000 {
        eq::set_band(
            &handle,
            i % MAX_EQ_BANDS,
            EqBand::peaking(100.0 + (i % 9000) as f32, 0.5 + (i % 8) as f32, 0.0),
        );
        let mut block = input.clone();
        fx.process(&mut block);
        assert_finite(&block);
        if i > 2 {
            for (out, inp) in block.iter().zip(input.iter()) {
                assert!(
                    (out - inp).abs() < 1e-3,
                    "identity EQ altered the signal: {out} vs {inp}"
                );
            }
        }
    }
    assert_eq!(fx.band_count(), MAX_EQ_BANDS);
}

#[test]
fn rebuild_at_rate_preserves_bands() {
    let (_eq, handle) = ParametricEq::shared(48_000);
    eq::set_band(&handle, 0, EqBand::peaking(1200.0, 1.5, 6.0));
    assert!(eq::add_band(&handle, EqBand::peaking(2500.0, 2.0, -4.0)));
    let expected = eq::snapshot(&handle);

    let mut rebuilt = ParametricEq::from_shared(Arc::clone(&handle), 96_000);
    assert_eq!(rebuilt.band_count(), expected.len());
    let mut buf = vec![0.2f32; 512];
    rebuilt.process(&mut buf);
    assert_finite(&buf);

    let mut again = rebuilt.rebuild_at_rate(44_100);
    assert_eq!(again.band_count(), expected.len());
    let mut buf = vec![0.2f32; 512];
    again.process(&mut buf);
    assert_finite(&buf);
}
