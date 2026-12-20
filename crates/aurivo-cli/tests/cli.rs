//! End-to-end tests for the diagnostic CLI modules.

use std::fs;
use std::process::Command;

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("aurivo-cli-test-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn help_command_succeeds() {
    let exe = env!("CARGO_BIN_EXE_aurivo-cli");
    let output = Command::new(exe).arg("help").output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("aurivo"));
}

#[test]
fn effects_command_lists_twelve_stages() {
    let exe = env!("CARGO_BIN_EXE_aurivo-cli");
    let output = Command::new(exe).arg("effects").output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("limiter"));
    assert_eq!(text.lines().count(), 12);
}

#[test]
fn preset_validate_reports_invalid_file() {
    let dir = temp_dir("preset");
    let path = dir.join("bad.json");
    fs::write(&path, r#"{"name":"","params":{"gain_db":null}}"#).unwrap();
    let exe = env!("CARGO_BIN_EXE_aurivo-cli");
    let output = Command::new(exe)
        .arg("preset")
        .arg("validate")
        .arg(&path)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("problem"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn state_diff_reports_changes() {
    let dir = temp_dir("state");
    let a = dir.join("a.json");
    let b = dir.join("b.json");
    fs::write(&a, r#"{"input_gain_db":0.0}"#).unwrap();
    fs::write(&b, r#"{"input_gain_db":2.0}"#).unwrap();
    let exe = env!("CARGO_BIN_EXE_aurivo-cli");
    let output = Command::new(exe)
        .arg("state")
        .arg("diff")
        .arg(&a)
        .arg(&b)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("input_gain_db"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn unknown_command_fails() {
    let exe = env!("CARGO_BIN_EXE_aurivo-cli");
    let output = Command::new(exe).arg("nope").output().unwrap();
    assert!(!output.status.success());
}

#[test]
fn render_processes_a_wav_through_a_state() {
    use aurivo_audio_engine::recorder::{read_wav, write_wav};
    use aurivo_audio_engine::AppState;
    let dir = temp_dir("render");
    let input = dir.join("in.wav");
    let state = dir.join("state.json");
    let output = dir.join("out.wav");
    let samples: Vec<f32> = (0..4096).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
    write_wav(&input, &samples, 48_000, 1).unwrap();
    fs::write(&state, serde_json::to_string(&AppState::default()).unwrap()).unwrap();
    let exe = env!("CARGO_BIN_EXE_aurivo-cli");
    let out = Command::new(exe)
        .arg("render")
        .arg(&input)
        .arg(&state)
        .arg(&output)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rendered = read_wav(&output).unwrap();
    assert_eq!(rendered.sample_rate, 48_000);
    assert_eq!(rendered.channels, 1);
    assert_eq!(rendered.samples.len(), samples.len());
    fs::remove_dir_all(dir).unwrap();
}
