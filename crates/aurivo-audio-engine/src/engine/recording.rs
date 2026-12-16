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
        self.recorder
            .lock()
            .map(|r| r.is_recording())
            .unwrap_or(false)
    }

    pub fn recorded_samples(&self) -> usize {
        self.recorder.lock().map(|r| r.sample_count()).unwrap_or(0)
    }

    /// Save the current take as a WAV file.
    ///
    /// The sample buffer is moved out of the recorder while the lock is held;
    /// all file I/O (including the atomic temp-file write and rename) runs
    /// afterwards so the audio callback is never blocked on the disk. A
    /// successful save consumes the take; a failed one puts the samples back
    /// and resumes recording when the take was still running.
    pub fn save_recording(&self, path: &str) -> Result<()> {
        let (samples, sample_rate, channels, was_recording) = {
            let mut rec = self
                .recorder
                .lock()
                .map_err(|_| AurivoError::InvalidConfig("recorder lock poisoned".into()))?;
            let sample_rate = if rec.sample_rate() > 0 {
                rec.sample_rate()
            } else {
                self.sample_rate
            };
            let was_recording = rec.is_recording();
            let samples = rec.take_samples();
            (samples, sample_rate, rec.channels(), was_recording)
        };
        match write_wav(path, &samples, sample_rate, channels) {
            Ok(()) => Ok(()),
            Err(err) => {
                if let Ok(mut rec) = self.recorder.lock() {
                    if rec.restore_samples(samples) && was_recording {
                        rec.resume();
                    }
                }
                Err(err.into())
            }
        }
    }
}
