use aurivo_audio_engine::audio_path::{
    adapt_playback, input_frames_for_output, mono_ring_capacity, prepare_output_frames,
    StreamFormat, MAX_ADAPTED_FRAMES, MAX_ADAPTED_SECONDS,
};
use aurivo_audio_engine::channels::{downmix, expand, frame_count, sample_count};
use aurivo_audio_engine::resampler::LinearResampler;
use std::collections::VecDeque;

#[test]
fn input_and_output_channels_are_independent() {
    let input = StreamFormat::new(48000, 2);
    let output = StreamFormat::new(48000, 6);
    let mono = downmix(&[1.0, 3.0, 2.0, 4.0], input.channels);
    assert_eq!(mono, vec![2.0, 3.0]);
    let playback = expand(&mono, output.channels);
    assert_eq!(playback.len(), 12);
    for frame in playback.chunks(6) {
        assert!(frame.iter().all(|v| *v == frame[0]));
    }
}

#[test]
fn resampling_happens_before_channel_expansion() {
    let input = StreamFormat::new(48000, 2);
    let output = StreamFormat::new(96000, 2);
    assert!(input.needs_resampling(&output));
    let mono = vec![0.5f32; 128];
    let mut resampler = LinearResampler::new(input.sample_rate, output.sample_rate);
    let mut scratch = vec![0.0f32; 256];
    let mut pcm = vec![0.0f32; 32];
    let written = prepare_output_frames(
        &mono,
        &mut resampler,
        &mut [],
        &mut scratch,
        &mut pcm,
        true,
        2,
    );
    assert!(written > 0);
    assert_eq!(written % 2, 0);
    assert!(pcm[..written].iter().all(|v| (*v - 0.5).abs() < 0.01));
}

#[test]
fn ring_buffer_holds_mono_not_interleaved() {
    for channels in [1u16, 2, 6] {
        let capacity = mono_ring_capacity(48000, 4);
        assert_eq!(capacity, 192000);
        let interleaved = vec![0.0f32; sample_count(48, channels)];
        assert_eq!(frame_count(&interleaved, channels), 48);
        assert_eq!(downmix(&interleaved, channels).len(), 48);
    }
}

#[test]
fn playback_adapts_44k_mono_to_48k_stereo() {
    let samples: Vec<f32> = (0..44100).map(|i| (i as f32 * 0.01).sin()).collect();
    let adapted = adapt_playback(
        &samples,
        StreamFormat::new(44100, 1),
        StreamFormat::new(48000, 2),
    );
    assert!(adapted.len() > samples.len());
    assert_eq!(adapted.len() % 2, 0);
    assert!(adapted.iter().all(|v| v.is_finite()));
}

#[test]
fn playback_adapts_high_channel_count_to_mono() {
    let samples = vec![1.0f32; 60];
    let adapted = adapt_playback(
        &samples,
        StreamFormat::new(48000, 3),
        StreamFormat::new(48000, 1),
    );
    assert_eq!(adapted.len(), 20);
    assert!(adapted.iter().all(|v| (v - 1.0).abs() < 1e-6));
}

#[test]
fn playback_target_stays_bounded_for_extreme_rate_ratios() {
    let samples = vec![0.5f32; 4800];
    let adapted = adapt_playback(
        &samples,
        StreamFormat::new(1, 1),
        StreamFormat::new(1000, 1),
    );
    assert!(!adapted.is_empty());
    assert!(adapted.len() <= MAX_ADAPTED_FRAMES);
    assert!(adapted.len() <= 1000 * MAX_ADAPTED_SECONDS as usize);
    assert!(adapted.iter().all(|v| v.is_finite()));
}

#[test]
fn prepare_output_handles_empty_ring() {
    let mut resampler = LinearResampler::new(48000, 48000);
    let mut scratch = [0.0f32; 32];
    let mut out = [1.0f32; 8];
    let n = prepare_output_frames(
        &[],
        &mut resampler,
        &mut [],
        &mut scratch,
        &mut out,
        false,
        2,
    );
    assert_eq!(n, 0);
    assert_eq!(out, [1.0; 8]);
}

/// Replays the output callback loop over a queued input-rate signal:
/// pop `needed` samples per chunk, resample, expand to stereo.
/// Returns (interleaved output, dropped input, pending input, consumed input).
fn run_streaming(
    signal: &[f32],
    rate_in: u32,
    rate_out: u32,
    chunk_frames: usize,
    blocks: usize,
) -> (Vec<f32>, u64, usize, usize) {
    let cap = 512;
    let mut queue: VecDeque<f32> = signal.iter().copied().collect();
    let mut resampler = LinearResampler::new(rate_in, rate_out);
    if rate_in > rate_out {
        resampler.set_anti_alias(true);
    }
    let mut mono_in = vec![0.0f32; cap];
    let mut scratch = vec![0.0f32; cap * 2 + 8];
    let mut produced = Vec::with_capacity(blocks * chunk_frames * 2);
    let mut consumed = 0;
    for _ in 0..blocks {
        let mut offset = 0;
        while offset < chunk_frames {
            let (n, needed) =
                input_frames_for_output(chunk_frames - offset, rate_in, rate_out, cap);
            assert!(n > 0, "{rate_in}->{rate_out} made no progress");
            assert!(needed <= cap);
            let to_pop = needed.saturating_sub(resampler.pending_len());
            let got = to_pop.min(queue.len());
            for slot in &mut mono_in[..got] {
                *slot = queue.pop_front().unwrap();
            }
            consumed += got;
            let mut out = vec![0.0f32; n * 2];
            let written = prepare_output_frames(
                &mono_in[..got],
                &mut resampler,
                &mut [],
                &mut scratch,
                &mut out,
                true,
                2,
            );
            produced.extend_from_slice(&out[..written]);
            offset += n;
        }
    }
    (
        produced,
        resampler.dropped(),
        resampler.pending_len(),
        consumed,
    )
}

#[test]
fn streaming_resample_keeps_up_in_both_directions() {
    for (rate_in, rate_out) in [(48000u32, 44100u32), (44100, 48000)] {
        let chunk = 256;
        let blocks = 256;
        let signal: Vec<f32> = (0..blocks * chunk * 3)
            .map(|i| (i as f32 * 0.02).sin() * 0.5)
            .collect();
        let (produced, dropped, pending, consumed) =
            run_streaming(&signal, rate_in, rate_out, chunk, blocks);
        assert_eq!(dropped, 0, "{rate_in}->{rate_out} dropped input");
        assert!(
            pending < 64,
            "{rate_in}->{rate_out} pending grew to {pending}"
        );
        assert_eq!(
            produced.len(),
            blocks * chunk * 2,
            "{rate_in}->{rate_out} starved"
        );

        let mut reference = LinearResampler::new(rate_in, rate_out);
        if rate_in > rate_out {
            reference.set_anti_alias(true);
        }
        let mut expected = vec![0.0f32; blocks * chunk];
        let written = reference.process(&signal[..consumed], &mut expected);
        assert_eq!(written, blocks * chunk);
        for (i, &value) in expected.iter().enumerate() {
            assert!(
                (produced[2 * i] - value).abs() < 1e-4,
                "{rate_in}->{rate_out} frame {i}: {} != {value}",
                produced[2 * i]
            );
            assert_eq!(produced[2 * i], produced[2 * i + 1]);
        }
    }
}

#[test]
fn streaming_resample_survives_extreme_ratios() {
    for (rate_in, rate_out) in [(192000u32, 8000u32), (8000, 192000)] {
        let chunk = 64;
        let blocks = 8;
        let signal: Vec<f32> = (0..blocks * chunk * 32)
            .map(|i| (i as f32 * 0.05).sin())
            .collect();
        let (produced, dropped, pending, _) =
            run_streaming(&signal, rate_in, rate_out, chunk, blocks);
        assert_eq!(dropped, 0, "{rate_in}->{rate_out} dropped input");
        assert!(pending < 64, "{rate_in}->{rate_out} pending {pending}");
        assert_eq!(produced.len(), blocks * chunk * 2);
    }
}
