//! Minimal RIFF/WAVE reader and writer plus a shared recorder state used by
//! the audio callback to capture the processed signal.

use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

/// Default maximum recording length in seconds. The callback buffer is
/// preallocated for this much audio so the real-time callback never allocates;
/// recording stops (and counts dropped samples) beyond it.
pub const DEFAULT_MAX_RECORD_SECONDS: u32 = 300;

/// Smallest sample rate accepted by [`read_wav`]. A crafted header declaring a
/// tiny rate could otherwise inflate the resampled playback size enormously.
pub const MIN_WAV_SAMPLE_RATE: u32 = 1_000;

/// Largest sample rate accepted by [`read_wav`] (768 kHz is the highest rate
/// exposed by common audio hardware).
pub const MAX_WAV_SAMPLE_RATE: u32 = 768_000;

/// Longest WAV accepted by [`read_wav`], in seconds of audio.
pub const MAX_WAV_SECONDS: u32 = 600;

/// Absolute cap on decoded samples regardless of rate, so even a worst-case
/// header cannot request more than 200M f32 (800 MiB) of memory.
pub const MAX_WAV_SAMPLES: usize = 200_000_000;

/// Largest absolute value trusted from a float WAV. Anything louder is treated
/// as corrupt and clamped; non-finite samples are decoded as 0.
pub const MAX_ABS_FLOAT_SAMPLE: f32 = 8.0;

/// Upper bound on the bytes read into memory: the widest supported sample is
/// 4 bytes, plus room for headers and unknown chunks.
const MAX_WAV_FILE_BYTES: u64 = 4 * MAX_WAV_SAMPLES as u64 + 1_048_576;

const WAVE_FORMAT_PCM: u16 = 1;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

/// Recorder state shared between the audio callback (which only calls
/// [`RecorderState::push`]) and the UI thread.
///
/// All fields are private: the invariants that keep `push` allocation-free
/// (recording only runs after `start` reserved the buffer, and the sample
/// limit is never larger than the reserved buffer) are enforced by the
/// methods, not by callers.
#[derive(Debug)]
pub struct RecorderState {
    recording: bool,
    samples: Vec<f32>,
    sample_rate: u32,
    channels: u16,
    /// Preallocated capacity in samples. `push` never grows past it.
    capacity: usize,
    /// Samples dropped because the preallocated buffer was full.
    dropped: u64,
}

impl RecorderState {
    pub fn new(sample_rate: u32, channels: u16) -> Self {
        let mut state = Self {
            recording: false,
            samples: Vec::new(),
            sample_rate,
            channels,
            capacity: 0,
            dropped: 0,
        };
        state.capacity = state.max_samples();
        state
    }

    /// Sample limit for the current format: [`DEFAULT_MAX_RECORD_SECONDS`] at
    /// the current rate.
    fn max_samples(&self) -> usize {
        (self.sample_rate as usize).saturating_mul(DEFAULT_MAX_RECORD_SECONDS as usize)
    }

    pub fn is_recording(&self) -> bool {
        self.recording
    }

    pub fn samples(&self) -> &[f32] {
        &self.samples
    }

    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }

    /// Capacity actually reserved in the sample buffer.
    pub fn reserved_capacity(&self) -> usize {
        self.samples.capacity()
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    pub fn channels(&self) -> u16 {
        self.channels
    }

    /// Configured limit in samples for the current format.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Samples dropped because the buffer was full.
    pub fn dropped(&self) -> u64 {
        self.dropped
    }

    /// Update the stream format after the audio streams were (re)configured.
    /// The limit follows the new rate; the buffer itself is only resized by
    /// [`Self::start`] on the UI thread.
    pub fn set_format(&mut self, sample_rate: u32, channels: u16) {
        self.sample_rate = sample_rate;
        self.channels = channels;
        self.capacity = self.max_samples();
    }

    /// Begin a take. Reserves the whole buffer up front - this runs on the UI
    /// thread, never in the audio callback - so [`Self::push`] cannot allocate.
    pub fn start(&mut self) {
        self.samples.clear();
        self.dropped = 0;
        // Saturating: a lower sample rate can leave the buffer reserved for a
        // longer take than the current limit, and the subtraction must not
        // underflow. The extra reservation is harmless; `push` is bounded by
        // both values.
        let missing = self.capacity.saturating_sub(self.samples.capacity());
        if missing > 0 {
            self.samples.reserve_exact(missing);
        }
        self.recording = true;
    }

    pub fn stop(&mut self) {
        self.recording = false;
    }

    /// Continue a take without clearing the buffer (used when a save failed
    /// and the samples were put back).
    pub fn resume(&mut self) {
        self.recording = true;
    }

    /// Stop the take and hand the samples to the caller so file I/O can run
    /// without holding the lock. Recording stays stopped until [`Self::start`]
    /// or [`Self::resume`]; after the take the callback has an empty buffer it
    /// never allocates into.
    pub fn take_samples(&mut self) -> Vec<f32> {
        self.recording = false;
        std::mem::take(&mut self.samples)
    }

    /// Put a buffer from [`Self::take_samples`] back after a failed save
    /// without losing samples recorded in the meantime. Returns `false` (and
    /// keeps the new samples) when the buffer is no longer empty.
    pub fn restore_samples(&mut self, samples: Vec<f32>) -> bool {
        if !self.samples.is_empty() {
            return false;
        }
        self.samples = samples;
        true
    }

    /// Append a callback block without ever allocating. When the preallocated
    /// buffer is full, recording stops and the remainder is counted in
    /// [`Self::dropped`].
    pub fn push(&mut self, block: &[f32]) {
        if !self.recording {
            return;
        }
        // Bound by the configured limit *and* the reserved buffer: even if the
        // format changed after `start`, `extend_from_slice` can never grow the
        // Vec here.
        let room = self
            .capacity
            .min(self.samples.capacity())
            .saturating_sub(self.samples.len());
        let take = block.len().min(room);
        if take > 0 {
            self.samples.extend_from_slice(&block[..take]);
        }
        if take < block.len() {
            self.dropped += (block.len() - take) as u64;
            self.recording = false;
        }
    }
}

fn write_u16<W: Write>(w: &mut W, v: u16) -> io::Result<()> {
    w.write_all(&v.to_le_bytes())
}

fn write_u32<W: Write>(w: &mut W, v: u32) -> io::Result<()> {
    w.write_all(&v.to_le_bytes())
}

fn wav_too_large() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidInput,
        "WAV data does not fit in a RIFF header",
    )
}

/// Header fields derived from the sample count, rate and channel count.
struct WavHeader {
    riff_size: u32,
    data_len: u32,
    byte_rate: u32,
    block_align: u16,
}

/// Compute the header with 64-bit arithmetic, rejecting anything a RIFF header
/// cannot represent instead of silently wrapping.
fn wav_header(sample_count: usize, sample_rate: u32, channels: u16) -> io::Result<WavHeader> {
    const BYTES_PER_SAMPLE: u64 = 2;
    let channels = channels.max(1) as u64;
    let data_len = (sample_count as u64)
        .checked_mul(BYTES_PER_SAMPLE)
        .ok_or_else(wav_too_large)?;
    let riff_size = data_len.checked_add(36).ok_or_else(wav_too_large)?;
    let byte_rate = (sample_rate as u64)
        .checked_mul(channels)
        .and_then(|rate| rate.checked_mul(BYTES_PER_SAMPLE))
        .ok_or_else(wav_too_large)?;
    let block_align = channels
        .checked_mul(BYTES_PER_SAMPLE)
        .ok_or_else(wav_too_large)?;
    Ok(WavHeader {
        riff_size: u32::try_from(riff_size).map_err(|_| wav_too_large())?,
        data_len: u32::try_from(data_len).map_err(|_| wav_too_large())?,
        byte_rate: u32::try_from(byte_rate).map_err(|_| wav_too_large())?,
        block_align: u16::try_from(block_align).map_err(|_| wav_too_large())?,
    })
}

/// Quantize one float sample to 16-bit PCM using the same 32768 scale as the
/// reader, clamping to the representable range. NaN becomes 0.
fn quantize_i16(sample: f32) -> i16 {
    let scaled = sample.clamp(-1.0, 1.0) * 32768.0;
    scaled.clamp(i16::MIN as f32, i16::MAX as f32) as i16
}

/// Sibling temporary path for atomic WAV writes. It shares the destination's
/// directory so the final rename stays on one filesystem.
fn temp_wav_path(path: &Path) -> PathBuf {
    let mut temp = path.to_path_buf();
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("wav");
    temp.set_extension(format!("{ext}.tmp"));
    temp
}

/// Stream a complete WAV (header plus quantized samples) into `path` and sync
/// it to disk. Only touches `path` itself; pairing it with a rename is what
/// makes the public writer atomic.
fn write_wav_file(path: &Path, samples: &[f32], sample_rate: u32, channels: u16) -> io::Result<()> {
    let channels = channels.max(1);
    let header = wav_header(samples.len(), sample_rate, channels)?;

    let file = File::create(path)?;
    let mut w = BufWriter::new(file);
    w.write_all(b"RIFF")?;
    write_u32(&mut w, header.riff_size)?;
    w.write_all(b"WAVE")?;
    w.write_all(b"fmt ")?;
    write_u32(&mut w, 16)?;
    write_u16(&mut w, WAVE_FORMAT_PCM)?;
    write_u16(&mut w, channels)?;
    write_u32(&mut w, sample_rate)?;
    write_u32(&mut w, header.byte_rate)?;
    write_u16(&mut w, header.block_align)?;
    write_u16(&mut w, 16)?;
    w.write_all(b"data")?;
    write_u32(&mut w, header.data_len)?;
    for &sample in samples {
        w.write_all(&quantize_i16(sample).to_le_bytes())?;
    }
    w.flush()?;
    w.get_ref().sync_all()
}

/// Write a WAV atomically: the data is streamed to a sibling temporary file
/// which is flushed, synced and only then renamed over `path`. A crash or a
/// full disk can therefore never truncate an existing file. On failure the
/// temporary file is removed and `path` is left untouched.
pub fn write_wav<P: AsRef<Path>>(
    path: P,
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> io::Result<()> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let temp = temp_wav_path(path);
    let result = write_wav_file(&temp, samples, sample_rate, channels)
        .and_then(|()| std::fs::rename(&temp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn read_u16(bytes: &[u8], offset: usize) -> io::Result<u16> {
    let slice = bytes
        .get(offset..offset + 2)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "truncated WAV"))?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

fn read_u32(bytes: &[u8], offset: usize) -> io::Result<u32> {
    let slice = bytes
        .get(offset..offset + 4)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "truncated WAV"))?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

fn invalid_wav(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

/// Maximum number of samples a WAV at this rate and channel count may decode to.
fn max_decoded_samples(sample_rate: u32, channels: u16) -> usize {
    let per_second = sample_rate as u64 * channels.max(1) as u64;
    let by_duration = per_second.saturating_mul(MAX_WAV_SECONDS as u64);
    by_duration.min(MAX_WAV_SAMPLES as u64) as usize
}

/// Non-finite float samples become 0; finite ones are clamped to a sane range.
fn sanitize_float_sample(sample: f32) -> f32 {
    if sample.is_finite() {
        sample.clamp(-MAX_ABS_FLOAT_SAMPLE, MAX_ABS_FLOAT_SAMPLE)
    } else {
        0.0
    }
}

pub struct DecodedWav {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub channels: u16,
}

pub fn read_wav<P: AsRef<Path>>(path: P) -> io::Result<DecodedWav> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_WAV_FILE_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_WAV_FILE_BYTES {
        return Err(invalid_wav("WAV file too large"));
    }
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(invalid_wav("not a RIFF/WAVE file"));
    }

    let mut pos = 12usize;
    let mut sample_rate = 0u32;
    let mut channels = 0u16;
    let mut bits = 0u16;
    let mut format = 0u16;
    let mut data: Option<(usize, usize)> = None;

    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = read_u32(&bytes, pos + 4)? as usize;
        let body = pos + 8;
        let Some(end) = body.checked_add(size) else {
            break;
        };
        if end > bytes.len() {
            break;
        }
        match id {
            b"fmt " => {
                if size < 16 {
                    return Err(invalid_wav("fmt chunk smaller than 16 bytes"));
                }
                format = read_u16(&bytes, body)?;
                channels = read_u16(&bytes, body + 2)?;
                sample_rate = read_u32(&bytes, body + 4)?;
                bits = read_u16(&bytes, body + 14)?;
                if format == WAVE_FORMAT_EXTENSIBLE {
                    if size < 40 {
                        return Err(invalid_wav("extensible fmt chunk smaller than 40 bytes"));
                    }
                    // The real format tag is the first field of the subformat GUID.
                    format = read_u16(&bytes, body + 24)?;
                }
            }
            b"data" => data = Some((body, size)),
            _ => {}
        }
        pos = end + (size & 1);
    }

    if !(MIN_WAV_SAMPLE_RATE..=MAX_WAV_SAMPLE_RATE).contains(&sample_rate) {
        return Err(invalid_wav(format!(
            "WAV sample rate {sample_rate} Hz outside supported range \
             {MIN_WAV_SAMPLE_RATE}..={MAX_WAV_SAMPLE_RATE}"
        )));
    }

    let (start, size) = data.ok_or_else(|| invalid_wav("no data chunk"))?;
    let channels = channels.max(1);
    let bytes_per_sample = match (format, bits) {
        (WAVE_FORMAT_PCM, 16) => 2,
        (WAVE_FORMAT_PCM, 24) => 3,
        (WAVE_FORMAT_PCM, 32) => 4,
        (WAVE_FORMAT_IEEE_FLOAT, 32) => 4,
        _ => return Err(invalid_wav("unsupported WAV format")),
    };

    let frame_bytes = bytes_per_sample * channels as usize;
    let frames = size / frame_bytes;
    let decoded = frames * channels as usize;
    let limit = max_decoded_samples(sample_rate, channels);
    if decoded > limit {
        return Err(invalid_wav(format!(
            "WAV too long: {decoded} samples exceeds the limit of {limit}"
        )));
    }

    let payload = &bytes[start..start + frames * frame_bytes];
    let mut samples = Vec::with_capacity(decoded);
    match (format, bits) {
        (WAVE_FORMAT_PCM, 16) => {
            for chunk in payload.as_chunks::<2>().0 {
                samples.push(i16::from_le_bytes(*chunk) as f32 / 32768.0);
            }
        }
        (WAVE_FORMAT_PCM, 24) => {
            for chunk in payload.as_chunks::<3>().0 {
                let raw = i32::from_le_bytes([0, chunk[0], chunk[1], chunk[2]]) >> 8;
                samples.push(raw as f32 / 8_388_608.0);
            }
        }
        (WAVE_FORMAT_PCM, 32) => {
            for chunk in payload.as_chunks::<4>().0 {
                samples.push(i32::from_le_bytes(*chunk) as f32 / 2_147_483_648.0);
            }
        }
        (WAVE_FORMAT_IEEE_FLOAT, 32) => {
            for chunk in payload.as_chunks::<4>().0 {
                let raw = u32::from_le_bytes(*chunk);
                samples.push(sanitize_float_sample(f32::from_bits(raw)));
            }
        }
        _ => return Err(invalid_wav("unsupported WAV format")),
    }

    Ok(DecodedWav {
        samples,
        sample_rate,
        channels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_arithmetic_rejects_overflow() {
        assert!(wav_header(usize::MAX, 48_000, 2).is_err());
        assert!(wav_header(4, u32::MAX, 2).is_err());
        assert!(wav_header(4, 48_000, u16::MAX).is_err());
        let header = wav_header(4, 48_000, 2).unwrap();
        assert_eq!(header.data_len, 8);
        assert_eq!(header.riff_size, 44);
        assert_eq!(header.byte_rate, 192_000);
        assert_eq!(header.block_align, 4);
    }

    #[test]
    fn decoded_sample_limit_is_bounded() {
        assert_eq!(max_decoded_samples(1_000, 1), 600_000);
        assert_eq!(max_decoded_samples(48_000, 2), 57_600_000);
        assert_eq!(max_decoded_samples(768_000, 8), MAX_WAV_SAMPLES);
    }
}
