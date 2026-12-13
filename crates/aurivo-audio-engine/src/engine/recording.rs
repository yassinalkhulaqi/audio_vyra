use super::*;

impl AudioEngine {
    pub fn start_recording(&self) {
        if let Ok(mut rec) = self.recorder.lock() {
            rec.start();
        }
    }

    pub fn stop_recording(&self) {
        if let Ok(mut rec) = self.recorder.lock() {
            rec.stop();
        }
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
            (rec.samples.clone(), sr, rec.channels)
        };
        write_wav(path, &samples, sr, channels)?;
        Ok(())
    }
}
