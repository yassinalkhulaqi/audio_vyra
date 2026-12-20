use super::*;

/// Block size for offline rendering. Matches the audio callback scratch size
/// so effects never see longer blocks than they do in real time.
const OFFLINE_BLOCK: usize = 8192;

impl AudioEngine {
    /// Render `samples` in place through the current effect chain at
    /// `sample_rate`, without any audio streams. Intended for offline
    /// export/rendering, never for the audio callback.
    pub fn render_offline(&self, samples: &mut [f32], sample_rate: u32) {
        self.rebuild_chain_for_rate(sample_rate.max(1));
        if let Ok(mut chain) = self.chain.lock() {
            for block in samples.chunks_mut(OFFLINE_BLOCK) {
                chain.process(block);
            }
        }
    }
}
