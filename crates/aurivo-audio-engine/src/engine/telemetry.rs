use super::*;

impl AudioEngine {
    pub fn audio_stats(&self) -> (u64, u64) {
        (
            self.overruns.load(Ordering::Relaxed),
            self.underruns.load(Ordering::Relaxed),
        )
    }
    pub fn reset_audio_stats(&self) {
        self.overruns.store(0, Ordering::Relaxed);
        self.underruns.store(0, Ordering::Relaxed);
        self.rt_stats.reset();
    }

    pub fn rt_stats(&self) -> RtSnapshot {
        self.rt_stats.snapshot()
    }

    pub fn reset_rt_stats(&self) {
        self.rt_stats.reset();
    }

    pub fn buffered_ms(&self) -> u32 {
        self.latency.buffered_ms()
    }

    pub fn peak_buffered_ms(&self) -> u32 {
        self.latency.peak_ms()
    }

    pub fn reset_latency(&self) {
        self.latency.reset();
    }
    pub fn stream_info(&self) -> (u32, u32, u16) {
        (self.sample_rate, self.output_sample_rate, self.channels)
    }
}
