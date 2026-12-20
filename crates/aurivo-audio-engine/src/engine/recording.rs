use super::*;
use crate::history::recording_offset_samples;

impl AudioEngine {
    pub fn start_recording(&self) {
        if let Ok(mut rec) = self.recorder.lock() {
            rec.start();
        }
    }

    /// Stop the take and freeze the latency compensation offset from the
    /// buffered-latency estimate, so the saved file lines up with what was
    /// monitored.
    pub fn stop_recording(&self) {
        let latency_ms = self.latency.buffered_ms() as f32;
        if let Ok(mut rec) = self.recorder.lock() {
            rec.stop();
            rec.latency_offset = recording_offset_samples(latency_ms, rec.sample_rate.max(1));
        }
    }

    /// Samples trimmed from the front of the last take when saving.
    pub fn recording_latency_offset(&self) -> usize {
        self.recorder
            .lock()
            .map(|rec| rec.latency_offset)
            .unwrap_or(0)
    }

    pub fn is_recording(&self) -> bool {
        self.recorder.lock().map(|r| r.recording).unwrap_or(false)
    }

    pub fn recorded_samples(&self) -> usize {
        self.recorder.lock().map(|r| r.samples.len()).unwrap_or(0)
    }

    pub fn save_recording(&self, path: &str) -> Result<()> {
        let (samples, sr, channels) = {
            let rec = self
                .recorder
                .lock()
                .map_err(|_| AurivoError::InvalidConfig("recorder lock poisoned".into()))?;
            let sr = if rec.sample_rate > 0 {
                rec.sample_rate
            } else {
                self.sample_rate
            };
            (rec.compensated(), sr, rec.channels)
        };
        write_wav(path, &samples, sr, channels)?;
        Ok(())
    }
}
