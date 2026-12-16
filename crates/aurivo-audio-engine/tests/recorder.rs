use aurivo_audio_engine::recorder::{read_wav, write_wav, DecodedWav, RecorderState};
use std::fs;
use std::path::{Path, PathBuf};

fn temp_wav(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("aurivo-{}-{}.wav", name, std::process::id()))
}

/// Sibling temporary path that the atomic writer uses (`.wav.tmp`).
fn temp_path(path: &Path) -> PathBuf {
    let mut temp = path.to_path_buf();
    temp.set_extension("wav.tmp");
    temp
}

fn wav_bytes(sample_rate: u32, channels: u16, bits: u16, format: u16, data: &[u8]) -> Vec<u8> {
    let block_align = channels.wrapping_mul(bits / 8);
    let byte_rate = sample_rate.wrapping_mul(block_align as u32);
    let mut bytes = b"RIFF____WAVEfmt ".to_vec();
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&format.to_le_bytes());
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&byte_rate.to_le_bytes());
    bytes.extend_from_slice(&block_align.to_le_bytes());
    bytes.extend_from_slice(&bits.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
    bytes.extend_from_slice(data);
    let riff = (bytes.len() - 8) as u32;
    bytes[4..8].copy_from_slice(&riff.to_le_bytes());
    bytes
}

fn write_temp(name: &str, bytes: &[u8]) -> PathBuf {
    let path = temp_wav(name);
    fs::write(&path, bytes).unwrap();
    path
}

#[test]
fn recorder_captures_only_while_recording() {
    let mut rec = RecorderState::new(48000, 1);
    rec.push(&[0.1, 0.2]);
    assert!(rec.samples().is_empty());
    rec.start();
    assert!(rec.is_recording());
    rec.push(&[0.3, 0.4]);
    rec.stop();
    rec.push(&[0.5]);
    assert_eq!(rec.samples(), &[0.3, 0.4]);
    assert!(!rec.is_recording());
}

#[test]
fn recorder_start_clears_previous_take() {
    let mut rec = RecorderState::new(48000, 1);
    rec.start();
    rec.push(&[1.0, 1.0, 1.0]);
    rec.start();
    assert!(rec.samples().is_empty());
    rec.push(&[0.5]);
    assert_eq!(rec.samples(), &[0.5]);
}

#[test]
fn recorder_never_allocates_past_its_capacity() {
    let mut rec = RecorderState::new(1_000, 1); // 300_000 samples
    rec.start();
    let capacity = rec.capacity();
    assert_eq!(capacity, 300_000);
    assert_eq!(rec.reserved_capacity(), capacity);
    rec.push(&vec![0.1; capacity - 1]);
    rec.push(&[0.2; 5]);
    assert_eq!(rec.sample_count(), capacity);
    assert_eq!(rec.dropped(), 4);
    assert!(!rec.is_recording(), "recording stops when the buffer is full");
    assert_eq!(
        rec.reserved_capacity(),
        capacity,
        "push never grows the buffer"
    );
}

#[test]
fn recorder_push_stays_bounded_when_the_format_changes_mid_take() {
    let mut rec = RecorderState::new(48_000, 1);
    rec.start();
    let reserved = rec.reserved_capacity();
    // Misuse: a much higher rate without reserving more buffer.
    rec.set_format(768_000, 1);
    assert!(rec.capacity() > reserved);
    let block = [0.1f32; 1024];
    for _ in 0..(reserved / block.len() + 16) {
        rec.push(&block);
    }
    assert!(rec.sample_count() <= reserved);
    assert_eq!(
        rec.reserved_capacity(),
        reserved,
        "push never allocates past the reservation"
    );
}

#[test]
fn recorder_start_with_smaller_capacity_does_not_underflow() {
    let mut rec = RecorderState::new(48_000, 1);
    rec.start();
    assert!(rec.reserved_capacity() >= 48_000 * 300);
    // Lowering the rate makes the limit smaller than the existing reservation.
    rec.set_format(1_000, 1);
    assert_eq!(rec.capacity(), 300_000);
    rec.start(); // must not underflow (debug builds would panic)
    assert!(rec.is_recording());
    rec.push(&[0.5; 8]);
    assert_eq!(rec.sample_count(), 8);
}

#[test]
fn recorder_take_and_restore_round_trip() {
    let mut rec = RecorderState::new(48000, 1);
    rec.start();
    rec.push(&[0.1, 0.2]);
    let taken = rec.take_samples();
    assert_eq!(taken, vec![0.1, 0.2]);
    assert!(rec.samples().is_empty());
    assert!(!rec.is_recording(), "taking the samples stops the take");
    // Nothing new was recorded, so the buffer goes back.
    assert!(rec.restore_samples(taken));
    assert_eq!(rec.samples(), &[0.1, 0.2]);
    // A new take has priority over restoring an old buffer.
    rec.start();
    rec.push(&[0.3]);
    assert!(!rec.restore_samples(vec![9.0]));
    assert_eq!(rec.samples(), &[0.3]);
}

#[test]
fn wav_round_trip_mono_16bit() {
    let path = temp_wav("mono");
    let samples: Vec<f32> = (0..1000)
        .map(|i| (i as f32 / 1000.0 * std::f32::consts::TAU).sin() * 0.5)
        .collect();
    write_wav(&path, &samples, 48000, 1).unwrap();
    let decoded: DecodedWav = read_wav(&path).unwrap();
    assert_eq!(decoded.sample_rate, 48000);
    assert_eq!(decoded.channels, 1);
    assert_eq!(decoded.samples.len(), samples.len());
    for (a, b) in samples.iter().zip(decoded.samples.iter()) {
        assert!((a - b).abs() < 1e-4, "{a} != {b}");
    }
    fs::remove_file(path).unwrap();
}

#[test]
fn wav_round_trip_stereo() {
    let path = temp_wav("stereo");
    let samples: Vec<f32> = (0..2000).map(|i| (i % 7) as f32 / 7.0 - 0.5).collect();
    write_wav(&path, &samples, 44100, 2).unwrap();
    let decoded = read_wav(&path).unwrap();
    assert_eq!(decoded.channels, 2);
    assert_eq!(decoded.sample_rate, 44100);
    assert_eq!(decoded.samples.len(), samples.len());
    fs::remove_file(path).unwrap();
}

#[test]
fn wav_clamps_out_of_range_samples() {
    let path = temp_wav("clamp");
    write_wav(&path, &[2.0, -2.0, f32::NAN, f32::INFINITY], 48000, 1).unwrap();
    let decoded = read_wav(&path).unwrap();
    assert!(decoded.samples.iter().all(|v| v.is_finite()));
    assert!(decoded.samples.iter().all(|v| v.abs() <= 1.0));
    fs::remove_file(path).unwrap();
}

#[test]
fn wav_reader_rejects_non_wav_files() {
    let path = temp_wav("invalid");
    fs::write(&path, b"not a wav file").unwrap();
    assert!(read_wav(&path).is_err());
    fs::remove_file(path).unwrap();
}

#[test]
fn wav_reader_rejects_truncated_header() {
    let path = temp_wav("truncated");
    fs::write(&path, b"RIFF").unwrap();
    assert!(read_wav(&path).is_err());
    fs::remove_file(path).unwrap();
}

#[test]
fn wav_reader_rejects_unsupported_format() {
    let path = temp_wav("format");
    let mut bytes = b"RIFF____WAVEfmt \x10\x00\x00\x00".to_vec();
    bytes.extend_from_slice(&3u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&48000u32.to_le_bytes());
    bytes.extend_from_slice(&96000u32.to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data\x00\x00\x00\x00");
    fs::write(&path, bytes).unwrap();
    assert!(read_wav(&path).is_err());
    fs::remove_file(path).unwrap();
}

#[test]
fn wav_writer_handles_empty_recording() {
    let path = temp_wav("empty");
    write_wav(&path, &[], 48000, 1).unwrap();
    let decoded = read_wav(&path).unwrap();
    assert!(decoded.samples.is_empty());
    fs::remove_file(path).unwrap();
}

#[test]
fn wav_files_have_canonical_header_size() {
    let path = temp_wav("header");
    write_wav(&path, &[0.0; 64], 48000, 1).unwrap();
    let bytes = fs::read(&path).unwrap();
    assert_eq!(&bytes[0..4], b"RIFF");
    assert_eq!(&bytes[8..12], b"WAVE");
    assert_eq!(&bytes[12..16], b"fmt ");
    assert_eq!(&bytes[36..40], b"data");
    assert_eq!(u32::from_le_bytes(bytes[40..44].try_into().unwrap()), 128);
    assert_eq!(bytes.len(), 44 + 128);
    fs::remove_file(path).unwrap();
}

#[test]
fn multiple_recorders_are_independent() {
    let mut a = RecorderState::new(48000, 1);
    let mut b = RecorderState::new(44100, 2);
    a.start();
    b.start();
    a.push(&[1.0]);
    b.push(&[2.0, 3.0]);
    assert_eq!(a.samples(), &[1.0]);
    assert_eq!(b.samples(), &[2.0, 3.0]);
    assert_ne!(a.sample_rate(), b.sample_rate());
}

#[test]
fn wav_reader_rejects_invalid_sample_rates() {
    for rate in [0u32, 1, 10_000_000] {
        let path = write_temp(&format!("rate-{rate}"), &wav_bytes(rate, 1, 16, 1, &[0; 4]));
        assert!(
            read_wav(&path).is_err(),
            "sample rate {rate} should be rejected"
        );
        fs::remove_file(path).unwrap();
    }
}

#[test]
fn wav_reader_rejects_short_fmt_chunk() {
    let mut bytes = b"RIFF____WAVEfmt ".to_vec();
    bytes.extend_from_slice(&12u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&48000u32.to_le_bytes());
    bytes.extend_from_slice(&96000u32.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&0u32.to_le_bytes());
    let riff = (bytes.len() - 8) as u32;
    bytes[4..8].copy_from_slice(&riff.to_le_bytes());
    let path = write_temp("short-fmt", &bytes);
    assert!(read_wav(&path).is_err());
    fs::remove_file(path).unwrap();
}

#[test]
fn wav_reader_rejects_excessive_length() {
    // 1000 Hz mono allows 600_000 samples (MAX_WAV_SECONDS); one more is too many.
    let data = vec![0u8; 2 * 600_001];
    let path = write_temp("too-long", &wav_bytes(1000, 1, 16, 1, &data));
    assert!(read_wav(&path).is_err());
    fs::remove_file(path).unwrap();
}

#[test]
fn wav_reader_sanitizes_non_finite_float_samples() {
    let values = [
        f32::NAN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        1e30,
        -1e30,
        0.5,
    ];
    let mut data = Vec::new();
    for value in values {
        data.extend_from_slice(&value.to_bits().to_le_bytes());
    }
    let path = write_temp("float-nan", &wav_bytes(48000, 1, 32, 3, &data));
    let decoded = read_wav(&path).unwrap();
    assert_eq!(decoded.samples.len(), values.len());
    assert!(decoded.samples.iter().all(|v| v.is_finite()));
    assert!(decoded.samples.iter().all(|v| v.abs() <= 8.0));
    assert_eq!(decoded.samples[..5], [0.0, 0.0, 0.0, 8.0, -8.0]);
    assert_eq!(decoded.samples[5], 0.5);
    fs::remove_file(path).unwrap();
}

#[test]
fn wav_reader_decodes_24_bit_pcm() {
    let values: [i32; 4] = [0, 4_194_304, -4_194_304, 8_388_607];
    let mut data = Vec::new();
    for value in values {
        data.extend_from_slice(&value.to_le_bytes()[..3]);
    }
    let path = write_temp("pcm24", &wav_bytes(48000, 1, 24, 1, &data));
    let decoded = read_wav(&path).unwrap();
    assert_eq!(decoded.samples.len(), values.len());
    for (sample, expected) in decoded.samples.iter().zip(values.iter()) {
        assert!((sample - *expected as f32 / 8_388_608.0).abs() < 1e-6);
    }
    fs::remove_file(path).unwrap();
}

#[test]
fn wav_reader_decodes_wave_format_extensible() {
    let mut bytes = b"RIFF____WAVEfmt ".to_vec();
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&0xFFFEu16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&48000u32.to_le_bytes());
    bytes.extend_from_slice(&96000u32.to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(&22u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    // PCM subformat GUID.
    bytes.extend_from_slice(&[1, 0, 0, 0, 0, 0, 0x10, 0, 0x80, 0, 0, 0xAA, 0, 0x38, 0x9B, 0x71]);
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&4u32.to_le_bytes());
    bytes.extend_from_slice(&16384i16.to_le_bytes());
    bytes.extend_from_slice(&(-16384i16).to_le_bytes());
    let riff = (bytes.len() - 8) as u32;
    bytes[4..8].copy_from_slice(&riff.to_le_bytes());
    let path = write_temp("extensible", &bytes);
    let decoded = read_wav(&path).unwrap();
    assert_eq!(decoded.sample_rate, 48000);
    assert_eq!(decoded.channels, 1);
    assert_eq!(decoded.samples.len(), 2);
    assert!((decoded.samples[0] - 0.5).abs() < 1e-6);
    assert!((decoded.samples[1] + 0.5).abs() < 1e-6);
    fs::remove_file(path).unwrap();
}

#[test]
fn wav_writer_rejects_oversized_input() {
    let path = temp_wav("too-big");
    let _ = fs::remove_file(&path);
    let _ = fs::remove_file(temp_path(&path));
    let err = write_wav(&path, &[0.0; 4], 48000, u16::MAX).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
    let err = write_wav(&path, &[0.0; 4], u32::MAX, 2).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
    assert!(!path.exists(), "no file is created for rejected input");
    assert!(
        !temp_path(&path).exists(),
        "no temporary file is created for rejected input"
    );
}

#[test]
fn atomic_wav_write_replaces_destination_without_leaving_a_temp_file() {
    let path = temp_wav("atomic");
    let _ = fs::remove_file(&path);
    let _ = fs::remove_file(temp_path(&path));
    write_wav(&path, &[0.5; 32], 48000, 1).unwrap();
    write_wav(&path, &[0.25; 64], 48000, 1).unwrap();
    let decoded = read_wav(&path).unwrap();
    assert_eq!(decoded.samples.len(), 64);
    assert!(!temp_path(&path).exists(), "no .tmp file is left behind");
    fs::remove_file(path).unwrap();
}

#[test]
fn atomic_wav_write_preserves_destination_on_failure() {
    let path = temp_wav("atomic-fail");
    let temp = temp_path(&path);
    let _ = fs::remove_file(&path);
    let _ = fs::remove_file(&temp);
    let _ = fs::remove_dir(&temp);
    write_wav(&path, &[0.5; 16], 48000, 1).unwrap();
    let before = fs::read(&path).unwrap();
    // A directory at the temporary path makes creating the temp file fail.
    fs::create_dir(&temp).unwrap();
    let err = write_wav(&path, &[0.25; 16], 48000, 1);
    assert!(err.is_err());
    assert_eq!(
        fs::read(&path).unwrap(),
        before,
        "the destination is untouched when the write fails"
    );
    fs::remove_dir(&temp).unwrap();
    assert!(!temp.exists(), "no temporary file is left behind");
    fs::remove_file(path).unwrap();
}

#[test]
fn wav_round_trip_clamps_and_is_symmetric() {
    let path = temp_wav("roundtrip-clamp");
    let samples = [1.0f32, -1.0, 0.5, -0.5, 1.5, -1.5];
    write_wav(&path, &samples, 48000, 1).unwrap();
    let decoded = read_wav(&path).unwrap();
    assert!((decoded.samples[0] - 1.0).abs() < 1e-4);
    assert_eq!(decoded.samples[1], -1.0);
    assert!((decoded.samples[2] - 0.5).abs() < 1e-4);
    assert!((decoded.samples[3] + 0.5).abs() < 1e-4);
    assert!((decoded.samples[4] - 1.0).abs() < 1e-4);
    assert_eq!(decoded.samples[5], -1.0);
    fs::remove_file(path).unwrap();
}
