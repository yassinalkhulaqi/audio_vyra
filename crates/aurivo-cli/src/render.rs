//! Offline rendering: process a WAV file through a saved `AppState` chain.

use aurivo_audio_engine::channels::downmix_into;
use aurivo_audio_engine::recorder::{read_wav, write_wav};
use aurivo_audio_engine::{AppState, AudioEngine};

pub fn render(input: &str, state_path: &str, output: &str) -> Result<String, String> {
    let text = std::fs::read_to_string(state_path)
        .map_err(|e| format!("cannot read {state_path}: {e}"))?;
    let state: AppState =
        serde_json::from_str(&text).map_err(|e| format!("invalid state {state_path}: {e}"))?;
    let decoded = read_wav(input).map_err(|e| format!("cannot decode {input}: {e}"))?;
    let channels = decoded.channels.max(1);
    let mut mono = vec![0.0f32; decoded.samples.len() / channels as usize];
    let frames = downmix_into(&decoded.samples, decoded.channels, &mut mono);
    mono.truncate(frames);

    let engine = AudioEngine::new();
    engine.apply_state(&state);
    engine.render_offline(&mut mono, decoded.sample_rate);

    write_wav(output, &mono, decoded.sample_rate, 1)
        .map_err(|e| format!("cannot write {output}: {e}"))?;
    Ok(format!(
        "rendered {} frames at {} Hz -> {output}",
        mono.len(),
        decoded.sample_rate
    ))
}
