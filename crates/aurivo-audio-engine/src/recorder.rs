//! Minimal RIFF/WAVE reader and writer plus a shared recorder state used by
//! the audio callback to capture the processed signal.

use std::fs::File;
use std::io::{self, BufWriter, Read, Write};
use std::path::Path;

/// Default maximum recording length in seconds. The callback buffer is
/// preallocated for this much audio so the real-time callback never allocates;
/// recording stops (and counts dropped samples) beyond it.
pub const DEFAULT_MAX_RECORD_SECONDS: u32 = 300;

#[derive(Debug)]
pub struct RecorderState {
    pub recording: bool,
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub channels: u16,
    /// Preallocated capacity in samples. `push` never grows past it.
    pub capacity: usize,
    /// Samples dropped because the preallocated buffer was full.
    pub dropped: u64,
    /// Samples at the front of the take that precede the monitored signal,
    /// estimated from the buffered-latency telemetry when recording stops.
    pub latency_offset: usize,
}

impl RecorderState {
    pub fn new(sample_rate: u32, channels: u16) -> Self {
        Self {
            recording: false,
            samples: Vec::new(),
            sample_rate,
            channels,
            capacity: sample_rate as usize * DEFAULT_MAX_RECORD_SECONDS as usize,
            dropped: 0,
            latency_offset: 0,
        }
    }

    /// The take with the latency offset trimmed off the front, so the file
    /// lines up with what the user heard while monitoring.
    pub fn compensated(&self) -> Vec<f32> {
        let mut out = self.samples.clone();
        crate::history::compensate_buffer(&mut out, self.latency_offset);
        out
    }

    /// Begin a take. Reserves the whole buffer up front - this runs on the UI
    /// thread, never in the audio callback - so [`Self::push`] cannot allocate.
    pub fn start(&mut self) {
        self.samples.clear();
        self.dropped = 0;
        self.latency_offset = 0;
        if self.samples.capacity() < self.capacity {
            self.samples
                .reserve_exact(self.capacity - self.samples.capacity());
        }
        self.recording = true;
    }

    pub fn stop(&mut self) {
        self.recording = false;
    }

    /// Append a callback block without ever allocating. When the preallocated
    /// buffer is full, recording stops and the remainder is counted in
    /// [`Self::dropped`].
    pub fn push(&mut self, block: &[f32]) {
        if !self.recording {
            return;
        }
        let remaining = self.capacity.saturating_sub(self.samples.len());
        let take = block.len().min(remaining);
        self.samples.extend_from_slice(&block[..take]);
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

pub fn write_wav<P: AsRef<Path>>(
    path: P,
    samples: &[f32],
    sample_rate: u32,
    channels: u16,
) -> io::Result<()> {
    let bytes_per_sample = 2u32;
    let data_len = (samples.len() as u32) * bytes_per_sample;
    let channels = channels.max(1);
    let byte_rate = sample_rate * channels as u32 * bytes_per_sample;
    let block_align = channels as u32 * bytes_per_sample;

    let file = File::create(path)?;
    let mut w = BufWriter::new(file);
    w.write_all(b"RIFF")?;
    write_u32(&mut w, 36 + data_len)?;
    w.write_all(b"WAVE")?;
    w.write_all(b"fmt ")?;
    write_u32(&mut w, 16)?;
    write_u16(&mut w, 1)?;
    write_u16(&mut w, channels)?;
    write_u32(&mut w, sample_rate)?;
    write_u32(&mut w, byte_rate)?;
    write_u16(&mut w, block_align as u16)?;
    write_u16(&mut w, 16)?;
    w.write_all(b"data")?;
    write_u32(&mut w, data_len)?;
    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let value = (clamped * 32767.0) as i16;
        w.write_all(&value.to_le_bytes())?;
    }
    w.flush()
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

pub struct DecodedWav {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub channels: u16,
}

pub fn read_wav<P: AsRef<Path>>(path: P) -> io::Result<DecodedWav> {
    let mut bytes = Vec::new();
    File::open(path)?.read_to_end(&mut bytes)?;
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "not a RIFF/WAVE file",
        ));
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
        if body + size > bytes.len() {
            break;
        }
        match id {
            b"fmt " => {
                format = read_u16(&bytes, body)?;
                channels = read_u16(&bytes, body + 2)?;
                sample_rate = read_u32(&bytes, body + 4)?;
                bits = read_u16(&bytes, body + 14)?;
            }
            b"data" => data = Some((body, size)),
            _ => {}
        }
        pos = body + size + (size & 1);
    }

    let (start, size) =
        data.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "no data chunk"))?;
    let end = start + size;
    let mut samples = Vec::new();

    match (format, bits) {
        (1, 16) => {
            let mut i = start;
            while i + 2 <= end {
                let raw = i16::from_le_bytes([bytes[i], bytes[i + 1]]);
                samples.push(raw as f32 / 32768.0);
                i += 2;
            }
        }
        (3, 32) => {
            let mut i = start;
            while i + 4 <= end {
                let bits32 =
                    u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
                samples.push(f32::from_bits(bits32));
                i += 4;
            }
        }
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unsupported WAV format",
            ))
        }
    }

    Ok(DecodedWav {
        samples,
        sample_rate,
        channels: channels.max(1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compensated_trims_the_latency_offset() {
        let mut rec = RecorderState::new(48_000, 1);
        rec.start();
        rec.push(&[0.1, 0.2, 0.3, 0.4, 0.5]);
        rec.latency_offset = 2;
        assert_eq!(rec.compensated(), vec![0.3, 0.4, 0.5]);
        rec.latency_offset = 0;
        assert_eq!(rec.compensated().len(), 5);
        rec.latency_offset = 99;
        assert_eq!(rec.compensated().len(), 5);
    }

    #[test]
    fn start_resets_the_latency_offset() {
        let mut rec = RecorderState::new(48_000, 1);
        rec.latency_offset = 42;
        rec.start();
        assert_eq!(rec.latency_offset, 0);
    }
}
