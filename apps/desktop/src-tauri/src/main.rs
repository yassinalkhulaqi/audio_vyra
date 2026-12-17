#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod error;
mod paths;
mod presets;

use aurivo_audio_engine::{AppState, AudioEngine, EqBandInfo};
use aurivo_core::LevelMeter;
use config::Config;
use error::CommandError;
use presets::Preset;
use std::fs;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Manager, State};

/// Holds the live MIDI connection (dropping it disconnects).
#[derive(Default)]
struct MidiState(Mutex<Option<midir::MidiInputConnection<()>>>);

fn app_root(app: &AppHandle) -> PathBuf {
    app.path()
        .app_config_dir()
        .unwrap_or_else(|_| paths::fallback_root())
}

fn config_path(app: &AppHandle) -> PathBuf {
    app_root(app).join("config.json")
}

fn user_path(app: &AppHandle, input: &str) -> Result<PathBuf, paths::PathError> {
    paths::resolve_under(&app_root(app), input)
}

/// Lock the engine mutex, recovering from poisoning instead of panicking.
fn lock_engine<'a>(state: &'a State<'_, Mutex<AudioEngine>>) -> MutexGuard<'a, AudioEngine> {
    state
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Run blocking work (device enumeration, stream setup, file I/O) on the
/// runtime's blocking pool so the webview thread stays responsive.
async fn run_blocking<T, F>(task: F) -> Result<T, CommandError>
where
    F: FnOnce() -> T + Send + 'static,
    T: Send + 'static,
{
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|error| CommandError::Internal(format!("background task failed: {error}")))
}

/// Like [`run_blocking`], but locks the engine mutex *inside* the blocking
/// closure. The std `MutexGuard` is created and dropped there, so it never
/// crosses an await point.
async fn run_engine<T, F>(app: &AppHandle, task: F) -> Result<T, CommandError>
where
    F: FnOnce(&AppHandle, &mut AudioEngine) -> T + Send + 'static,
    T: Send + 'static,
{
    let app = app.clone();
    run_blocking(move || {
        let state = app.state::<Mutex<AudioEngine>>();
        let mut engine = state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        task(&app, &mut engine)
    })
    .await
}

/// Resolve a user-supplied directory under the app directory.
fn user_dir(app: &AppHandle, input: &str) -> Result<String, CommandError> {
    Ok(user_path(app, input)?.to_string_lossy().into_owned())
}

/// Resolve a user-supplied file path under the app directory and sanitise the
/// final file name so it cannot escape or contain surprising characters.
fn user_file_path(app: &AppHandle, input: &str) -> Result<PathBuf, CommandError> {
    Ok(paths::resolve_file_under(&app_root(app), input)?)
}

#[tauri::command]
fn default_paths(_app: AppHandle) -> (String, String, String) {
    (
        "config.json".into(),
        "presets".into(),
        "recording.wav".into(),
    )
}

#[tauri::command]
fn parameter_schema() -> Vec<aurivo_audio_engine::params::ParamDescriptor> {
    aurivo_audio_engine::params::descriptors().to_vec()
}

fn preset_to_state(p: &Preset) -> AppState {
    let mut s = AppState::default();
    let get = |k: &str| p.params.get(k).copied();
    if let Some(v) = get("gain_db") {
        s.input_gain_db = v;
    }
    if let Some(v) = get("output_gain_db") {
        s.output_gain_db = v;
    }
    if let Some(v) = get("output_muted") {
        s.output_muted = v != 0.0;
    }
    if let Some(v) = get("delay_time") {
        s.delay[0] = v;
    }
    if let Some(v) = get("delay_feedback") {
        s.delay[1] = v;
    }
    if let Some(v) = get("delay_mix") {
        s.delay[2] = v;
    }
    if let Some(v) = get("delay_damp") {
        s.delay[3] = v;
    }
    if let Some(v) = get("reverb_room") {
        s.reverb[0] = v;
    }
    if let Some(v) = get("reverb_damp") {
        s.reverb[1] = v;
    }
    if let Some(v) = get("reverb_wet") {
        s.reverb[2] = v;
    }
    if let Some(v) = get("reverb_dry") {
        s.reverb[3] = v;
    }
    if let Some(v) = get("dist_mode") {
        s.distortion[0] = v;
    }
    if let Some(v) = get("dist_drive") {
        s.distortion[1] = v;
    }
    if let Some(v) = get("dist_tone") {
        s.distortion[2] = v;
    }
    if let Some(v) = get("dist_mix") {
        s.distortion[3] = v;
    }
    if let Some(v) = get("dist_down") {
        s.distortion[4] = v;
    }
    if let Some(v) = get("dist_bits") {
        s.distortion[5] = v;
    }
    if let Some(v) = get("mod_mode") {
        s.modulation[0] = v;
    }
    if let Some(v) = get("mod_rate") {
        s.modulation[1] = v;
    }
    if let Some(v) = get("mod_depth") {
        s.modulation[2] = v;
    }
    if let Some(v) = get("mod_fb") {
        s.modulation[3] = v;
    }
    if let Some(v) = get("mod_mix") {
        s.modulation[4] = v;
    }
    if let Some(v) = get("pitch") {
        s.pitch_semitones = v;
    }
    if let Some(v) = get("vocal_mode") {
        s.vocal[0] = v;
    }
    if let Some(v) = get("vocal_carrier") {
        s.vocal[1] = v;
    }
    if let Some(v) = get("vowel") {
        s.vocal[2] = v;
    }
    if let Some(v) = get("vocal_depth") {
        s.vocal[3] = v;
    }
    if let Some(v) = get("vocal_mix") {
        s.vocal[4] = v;
    }
    if !p.chain.is_empty() {
        s.chain = p.chain.clone();
    }
    if !p.enabled.is_empty() {
        s.enabled = p.enabled.clone();
    }
    if !p.eq_bands.is_empty() {
        s.eq_bands = p.eq_bands.clone();
    }
    s
}

#[tauri::command]
async fn list_input_devices(app: AppHandle) -> Result<Vec<String>, CommandError> {
    run_engine(&app, |_, engine| engine.list_input_devices()).await
}
#[tauri::command]
async fn list_output_devices(app: AppHandle) -> Result<Vec<String>, CommandError> {
    run_engine(&app, |_, engine| engine.list_output_devices()).await
}
#[tauri::command]
async fn start_engine(
    app: AppHandle,
    input: Option<String>,
    output: Option<String>,
) -> Result<(), CommandError> {
    run_engine(&app, move |_, engine| {
        engine.start(input, output)?;
        Ok(())
    })
    .await?
}
#[tauri::command]
fn stop_engine(state: State<'_, Mutex<AudioEngine>>) {
    lock_engine(&state).stop()
}
#[tauri::command]
fn engine_status(state: State<'_, Mutex<AudioEngine>>) -> bool {
    lock_engine(&state).is_running()
}
#[tauri::command]
fn levels(state: State<'_, Mutex<AudioEngine>>) -> LevelMeter {
    lock_engine(&state).levels()
}
#[tauri::command]
fn set_input_gain(state: State<'_, Mutex<AudioEngine>>, db: f32) {
    lock_engine(&state).set_input_gain_db(db)
}
#[tauri::command]
fn get_input_gain(state: State<'_, Mutex<AudioEngine>>) -> f32 {
    let db = lock_engine(&state).input_gain_db();
    if db.is_finite() {
        db
    } else {
        0.0
    }
}
#[tauri::command]
fn set_delay(
    state: State<'_, Mutex<AudioEngine>>,
    time_ms: f32,
    feedback: f32,
    mix: f32,
    damp: f32,
) {
    lock_engine(&state).set_delay(time_ms, feedback, mix, damp)
}
#[tauri::command]
fn get_delay(state: State<'_, Mutex<AudioEngine>>) -> (f32, f32, f32, f32) {
    lock_engine(&state).delay_params()
}
#[tauri::command]
fn set_reverb(state: State<'_, Mutex<AudioEngine>>, room_size: f32, damp: f32, wet: f32, dry: f32) {
    lock_engine(&state).set_reverb(room_size, damp, wet, dry)
}
#[tauri::command]
fn get_reverb(state: State<'_, Mutex<AudioEngine>>) -> (f32, f32, f32, f32) {
    lock_engine(&state).reverb_params()
}
#[allow(clippy::too_many_arguments)]
#[tauri::command]
fn set_distortion(
    state: State<'_, Mutex<AudioEngine>>,
    mode: i32,
    drive_db: f32,
    tone: f32,
    mix: f32,
    downsample: f32,
    bit_depth: f32,
) {
    lock_engine(&state).set_distortion(mode, drive_db, tone, mix, downsample, bit_depth)
}
#[tauri::command]
fn get_distortion(state: State<'_, Mutex<AudioEngine>>) -> (i32, f32, f32, f32, f32, f32) {
    lock_engine(&state).distortion_params()
}
#[tauri::command]
fn set_modulation(
    state: State<'_, Mutex<AudioEngine>>,
    mode: i32,
    rate_hz: f32,
    depth: f32,
    feedback: f32,
    mix: f32,
) {
    lock_engine(&state).set_modulation(mode, rate_hz, depth, feedback, mix)
}
#[tauri::command]
fn get_modulation(state: State<'_, Mutex<AudioEngine>>) -> (i32, f32, f32, f32, f32) {
    lock_engine(&state).modulation_params()
}
#[tauri::command]
fn get_eq_bands(state: State<'_, Mutex<AudioEngine>>) -> Vec<EqBandInfo> {
    lock_engine(&state).eq_bands()
}
#[tauri::command]
fn set_eq_band(
    state: State<'_, Mutex<AudioEngine>>,
    index: usize,
    kind: i32,
    frequency: f32,
    q: f32,
    gain_db: f32,
    enabled: bool,
) {
    lock_engine(&state).set_eq_band(index, kind, frequency, q, gain_db, enabled)
}
#[tauri::command]
fn add_eq_band(
    state: State<'_, Mutex<AudioEngine>>,
    kind: i32,
    frequency: f32,
    q: f32,
    gain_db: f32,
) {
    lock_engine(&state).add_eq_band(kind, frequency, q, gain_db)
}
#[tauri::command]
fn remove_eq_band(state: State<'_, Mutex<AudioEngine>>, index: usize) {
    lock_engine(&state).remove_eq_band(index)
}
#[tauri::command]
fn set_pitch(state: State<'_, Mutex<AudioEngine>>, semitones: f32) {
    lock_engine(&state).set_pitch_semitones(semitones)
}
#[tauri::command]
fn get_pitch(state: State<'_, Mutex<AudioEngine>>) -> f32 {
    lock_engine(&state).pitch_semitones()
}
#[tauri::command]
fn spectrum(state: State<'_, Mutex<AudioEngine>>) -> Vec<f32> {
    lock_engine(&state).spectrum()
}
#[tauri::command]
fn set_output_gain(state: State<'_, Mutex<AudioEngine>>, db: f32) {
    lock_engine(&state).set_output_gain_db(db)
}
#[tauri::command]
fn get_output_gain(state: State<'_, Mutex<AudioEngine>>) -> f32 {
    lock_engine(&state).output_gain_db()
}
#[tauri::command]
fn set_output_muted(state: State<'_, Mutex<AudioEngine>>, muted: bool) {
    lock_engine(&state).set_output_muted(muted)
}
#[tauri::command]
fn is_output_muted(state: State<'_, Mutex<AudioEngine>>) -> bool {
    lock_engine(&state).is_output_muted()
}
#[tauri::command]
fn start_recording(state: State<'_, Mutex<AudioEngine>>) {
    lock_engine(&state).start_recording()
}
#[tauri::command]
fn stop_recording(state: State<'_, Mutex<AudioEngine>>) {
    lock_engine(&state).stop_recording()
}
#[tauri::command]
fn is_recording(state: State<'_, Mutex<AudioEngine>>) -> bool {
    lock_engine(&state).is_recording()
}
#[tauri::command]
fn recorded_samples(state: State<'_, Mutex<AudioEngine>>) -> usize {
    lock_engine(&state).recorded_samples()
}
#[tauri::command]
async fn save_recording(app: AppHandle, path: String) -> Result<(), CommandError> {
    run_engine(&app, move |app, engine| {
        let root = app_root(app);
        let path = user_path(app, &path)?;
        if let Some(parent) = path.parent() {
            if let Ok(relative) = parent.strip_prefix(&root) {
                if !relative.as_os_str().is_empty() {
                    paths::ensure_dir(&root, &relative.to_string_lossy())?;
                }
            }
        }
        engine.save_recording(&path.to_string_lossy())?;
        Ok(())
    })
    .await?
}
#[tauri::command]
async fn play_wav(app: AppHandle, path: String) -> Result<(), CommandError> {
    run_engine(&app, move |app, engine| {
        let path = user_path(app, &path)?;
        engine.play_wav(&path.to_string_lossy())?;
        Ok(())
    })
    .await?
}
#[tauri::command]
fn stop_playback(state: State<'_, Mutex<AudioEngine>>) {
    lock_engine(&state).stop_playback()
}
#[tauri::command]
async fn list_presets(app: AppHandle, dir: String) -> Result<Vec<String>, CommandError> {
    run_blocking(move || Ok(presets::list(&user_dir(&app, &dir)?)?)).await?
}
#[tauri::command]
async fn save_preset(
    app: AppHandle,
    dir: String,
    preset: Preset,
    overwrite: Option<bool>,
) -> Result<(), CommandError> {
    run_blocking(move || {
        let problems = presets::validate(&preset);
        if !problems.is_empty() {
            return Err(CommandError::Invalid(format!(
                "invalid preset: {}",
                problems.join("; ")
            )));
        }
        presets::save_with(&user_dir(&app, &dir)?, &preset, overwrite.unwrap_or(false))?;
        Ok(())
    })
    .await?
}
#[tauri::command]
async fn install_factory_presets(
    app: AppHandle,
    dir: String,
) -> Result<presets::FactoryInstallReport, CommandError> {
    run_blocking(move || Ok(presets::install_factory(&user_dir(&app, &dir)?)?)).await?
}
#[tauri::command]
async fn export_presets(
    app: AppHandle,
    dir: String,
) -> Result<presets::PresetBundle, CommandError> {
    run_blocking(move || Ok(presets::export_bundle(&user_dir(&app, &dir)?)?)).await?
}
#[tauri::command]
async fn import_presets(
    app: AppHandle,
    dir: String,
    bundle: presets::PresetBundle,
    overwrite: bool,
) -> Result<usize, CommandError> {
    run_blocking(move || {
        Ok(presets::import_bundle(
            &user_dir(&app, &dir)?,
            &bundle,
            overwrite,
        )?)
    })
    .await?
}
#[tauri::command]
async fn export_presets_to_file(
    app: AppHandle,
    dir: String,
    path: String,
) -> Result<(), CommandError> {
    run_blocking(move || {
        let dir = user_dir(&app, &dir)?;
        let path = user_file_path(&app, &path)?;
        let bundle = presets::export_bundle(&dir)?;
        let text = serde_json::to_string_pretty(&bundle)?;
        paths::atomic_write(&path, text.as_bytes())?;
        Ok(())
    })
    .await?
}
#[tauri::command]
async fn import_presets_from_file(
    app: AppHandle,
    dir: String,
    path: String,
    overwrite: bool,
) -> Result<usize, CommandError> {
    run_blocking(move || {
        let dir = user_dir(&app, &dir)?;
        let path = user_file_path(&app, &path)?;
        let text = fs::read_to_string(path)?;
        let bundle: presets::PresetBundle = serde_json::from_str(&text)?;
        Ok(presets::import_bundle(&dir, &bundle, overwrite)?)
    })
    .await?
}
#[tauri::command]
async fn load_preset(app: AppHandle, dir: String, name: String) -> Result<Preset, CommandError> {
    run_blocking(move || Ok(presets::load(&user_dir(&app, &dir)?, &name)?)).await?
}
#[tauri::command]
async fn delete_preset(app: AppHandle, dir: String, name: String) -> Result<(), CommandError> {
    run_blocking(move || {
        presets::delete(&user_dir(&app, &dir)?, &name)?;
        Ok(())
    })
    .await?
}
#[tauri::command]
fn apply_preset(state: State<'_, Mutex<AudioEngine>>, preset: Preset) {
    let engine = lock_engine(&state);
    let mut snapshot = preset_to_state(&preset);
    if snapshot.eq_bands.is_empty() {
        snapshot.eq_bands = engine.eq_bands();
    }
    engine.apply_state(&snapshot);
}
#[tauri::command]
fn list_effects(state: State<'_, Mutex<AudioEngine>>) -> Vec<String> {
    lock_engine(&state).effect_names()
}
#[tauri::command]
fn set_effect_enabled(state: State<'_, Mutex<AudioEngine>>, name: String, enabled: bool) -> bool {
    lock_engine(&state).set_effect_enabled(&name, enabled)
}
#[tauri::command]
fn effect_enabled(state: State<'_, Mutex<AudioEngine>>, name: String) -> bool {
    lock_engine(&state).effect_enabled(&name)
}
#[tauri::command]
fn remove_effect(state: State<'_, Mutex<AudioEngine>>, name: String) -> bool {
    lock_engine(&state).remove_effect(&name)
}
#[tauri::command]
fn move_effect(state: State<'_, Mutex<AudioEngine>>, name: String, delta: i32) -> bool {
    lock_engine(&state).move_effect(&name, delta)
}
#[tauri::command]
fn get_state(state: State<'_, Mutex<AudioEngine>>) -> AppState {
    lock_engine(&state).state()
}
#[tauri::command]
fn set_state(state: State<'_, Mutex<AudioEngine>>, new_state: AppState) {
    lock_engine(&state).apply_state(&new_state);
}
#[tauri::command]
async fn load_config(app: AppHandle) -> Result<Config, CommandError> {
    run_blocking(move || Ok(config::load(config_path(&app))?)).await?
}
#[tauri::command]
async fn save_config(app: AppHandle, cfg: Config) -> Result<(), CommandError> {
    run_blocking(move || {
        config::save(config_path(&app), &cfg)?;
        Ok(())
    })
    .await?
}
#[tauri::command]
fn stream_info(state: State<'_, Mutex<AudioEngine>>) -> (u32, u32, u16) {
    lock_engine(&state).stream_info()
}
#[tauri::command]
fn audio_stats(state: State<'_, Mutex<AudioEngine>>) -> (u64, u64) {
    lock_engine(&state).audio_stats()
}
#[tauri::command]
fn reset_audio_stats(state: State<'_, Mutex<AudioEngine>>) {
    lock_engine(&state).reset_audio_stats()
}
#[tauri::command]
fn reset_clip(state: State<'_, Mutex<AudioEngine>>) {
    lock_engine(&state).reset_clip()
}
#[tauri::command]
fn rt_stats(state: State<'_, Mutex<AudioEngine>>) -> [u64; 4] {
    lock_engine(&state).rt_stats().as_array()
}
#[tauri::command]
fn reset_rt_stats(state: State<'_, Mutex<AudioEngine>>) {
    lock_engine(&state).reset_rt_stats()
}
#[tauri::command]
fn control_bindings(
    state: State<'_, Mutex<AudioEngine>>,
) -> Vec<aurivo_audio_engine::control::ControlBinding> {
    lock_engine(&state).control_bindings()
}
#[tauri::command]
fn bind_control(
    state: State<'_, Mutex<AudioEngine>>,
    channel: u8,
    controller: u8,
    target: String,
    min: f32,
    max: f32,
) -> bool {
    lock_engine(&state).bind_control(channel, controller, &target, min, max)
}
#[tauri::command]
fn unbind_control(state: State<'_, Mutex<AudioEngine>>, channel: u8, controller: u8) -> bool {
    lock_engine(&state).unbind_control(channel, controller)
}
#[tauri::command]
fn clear_controls(state: State<'_, Mutex<AudioEngine>>) {
    lock_engine(&state).clear_controls()
}
#[tauri::command]
fn send_control(
    state: State<'_, Mutex<AudioEngine>>,
    channel: u8,
    controller: u8,
    value: f32,
) -> usize {
    lock_engine(&state).send_control(channel, controller, value)
}
#[tauri::command]
fn automation_routes(state: State<'_, Mutex<AudioEngine>>) -> Vec<(String, i32, f32, f32, bool)> {
    lock_engine(&state).automation_routes()
}
#[tauri::command]
fn add_automation(
    state: State<'_, Mutex<AudioEngine>>,
    target: String,
    shape: i32,
    rate: f32,
    depth: f32,
) -> bool {
    lock_engine(&state).add_automation(&target, shape, rate, depth)
}
#[tauri::command]
fn remove_automation(state: State<'_, Mutex<AudioEngine>>, target: String) -> bool {
    lock_engine(&state).remove_automation(&target)
}
#[tauri::command]
fn clear_automation(state: State<'_, Mutex<AudioEngine>>) {
    lock_engine(&state).clear_automation()
}
#[tauri::command]
fn tick_automation(state: State<'_, Mutex<AudioEngine>>, seconds: f32) {
    lock_engine(&state).tick_automation(seconds)
}
#[tauri::command]
fn buffered_ms(state: State<'_, Mutex<AudioEngine>>) -> u32 {
    lock_engine(&state).buffered_ms()
}
#[tauri::command]
fn reorder_effects(state: State<'_, Mutex<AudioEngine>>, names: Vec<String>) -> bool {
    lock_engine(&state).reorder_effects(&names)
}
#[tauri::command]
fn set_vocal(
    state: State<'_, Mutex<AudioEngine>>,
    mode: i32,
    carrier_hz: f32,
    vowel: f32,
    depth: f32,
    mix: f32,
) {
    lock_engine(&state).set_vocal(mode, carrier_hz, vowel, depth, mix)
}
#[tauri::command]
fn get_vocal(state: State<'_, Mutex<AudioEngine>>) -> (i32, f32, f32, f32, f32) {
    lock_engine(&state).vocal_params()
}

// ---- Real MIDI device input (midir) + control routing ----

#[tauri::command]
fn midi_list_inputs() -> Vec<String> {
    aurivo_audio_engine::midi_input::list_inputs()
}

#[tauri::command]
fn midi_connect(
    app: AppHandle,
    midi: State<'_, MidiState>,
    port_index: usize,
) -> Result<(), String> {
    // Disconnect any existing connection first.
    if let Ok(mut slot) = midi.0.lock() {
        slot.take();
    }
    let app_for_cb = app.clone();
    let connection = aurivo_audio_engine::midi_input::connect(port_index, move |bytes| {
        let state = app_for_cb.state::<Mutex<AudioEngine>>();
        if let Ok(engine) = state.lock() {
            let _ = engine.handle_midi(bytes);
        };
    })?;
    if let Ok(mut slot) = midi.0.lock() {
        *slot = Some(connection);
    }
    Ok(())
}

#[tauri::command]
fn midi_disconnect(midi: State<'_, MidiState>) {
    if let Ok(mut slot) = midi.0.lock() {
        slot.take(); // drop disconnects
    }
}

#[tauri::command]
fn handle_midi(state: State<'_, Mutex<AudioEngine>>, bytes: Vec<u8>) {
    lock_engine(&state).handle_midi(&bytes);
}

#[tauri::command]
fn midi_learn(state: State<'_, Mutex<AudioEngine>>, target: String) -> bool {
    lock_engine(&state).midi_learn(&target)
}

#[tauri::command]
fn midi_cancel_learn(state: State<'_, Mutex<AudioEngine>>) -> bool {
    lock_engine(&state).midi_cancel_learn()
}

#[tauri::command]
fn midi_tempo(state: State<'_, Mutex<AudioEngine>>) -> f32 {
    lock_engine(&state).midi_tempo()
}

fn main() {
    tauri::Builder::default()
        .manage(Mutex::new(AudioEngine::new()))
        .manage(MidiState::default())
        .setup(|app| {
            let cfg = match config::load(config_path(app.handle())) {
                Ok(cfg) => cfg,
                Err(error) => {
                    // The broken file was kept as config.json.bak-<timestamp>;
                    // start from defaults instead of silently overwriting it.
                    eprintln!("config load failed: {error}");
                    Config::default()
                }
            };
            let engine = app.state::<Mutex<AudioEngine>>();
            let engine = engine
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(s) = cfg.state {
                engine.apply_state(&s);
            } else if let Some(db) = cfg.params.get("gain_db") {
                engine.set_input_gain_db(*db);
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_input_devices,
            list_output_devices,
            start_engine,
            stop_engine,
            engine_status,
            levels,
            set_input_gain,
            get_input_gain,
            set_delay,
            get_delay,
            set_reverb,
            get_reverb,
            set_distortion,
            get_distortion,
            set_modulation,
            get_modulation,
            get_eq_bands,
            set_eq_band,
            add_eq_band,
            remove_eq_band,
            set_pitch,
            get_pitch,
            spectrum,
            set_output_gain,
            get_output_gain,
            set_output_muted,
            is_output_muted,
            start_recording,
            stop_recording,
            is_recording,
            recorded_samples,
            save_recording,
            play_wav,
            stop_playback,
            list_presets,
            save_preset,
            load_preset,
            delete_preset,
            install_factory_presets,
            export_presets,
            import_presets,
            export_presets_to_file,
            import_presets_from_file,
            apply_preset,
            get_state,
            set_state,
            load_config,
            save_config,
            stream_info,
            audio_stats,
            reset_audio_stats,
            reset_clip,
            rt_stats,
            reset_rt_stats,
            buffered_ms,
            default_paths,
            parameter_schema,
            automation_routes,
            add_automation,
            remove_automation,
            clear_automation,
            tick_automation,
            control_bindings,
            bind_control,
            unbind_control,
            clear_controls,
            send_control,
            list_effects,
            set_effect_enabled,
            effect_enabled,
            remove_effect,
            move_effect,
            reorder_effects,
            set_vocal,
            get_vocal,
            midi_list_inputs,
            midi_connect,
            midi_disconnect,
            handle_midi,
            midi_learn,
            midi_cancel_learn,
            midi_tempo
        ])
        .run(tauri::generate_context!())
        .expect("error running AURIVO");
}

#[cfg(test)]
mod fuzz_preset_json {
    //! Deterministic fuzz: arbitrary JSON -> apply_preset pure core; no panic,
    //! no non-finite output. `apply_preset` (Tauri) needs runtime State, so we
    //! fuzz its pure pipeline: migrate -> validate -> preset_to_state -> apply_state.
    use super::*;
    use aurivo_audio_engine::{AppState, AudioEngine};

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }
    }

    fn gen(rng: &mut Rng, depth: u32) -> serde_json::Value {
        use serde_json::Value;
        if depth == 0 {
            return match rng.next() % 4 {
                0 => Value::Null,
                1 => Value::Bool(rng.next().is_multiple_of(2)),
                2 => Value::Number((rng.next() as i64).into()),
                _ => Value::String(format!("s{}", rng.next() % 100)),
            };
        }
        match rng.next() % 7 {
            0 => Value::Null,
            1 => Value::Bool(rng.next().is_multiple_of(2)),
            2 => Value::Number((rng.next() as i64).into()),
            3 => serde_json::Number::from_f64((rng.next() as i64) as f64 / 7.0)
                .map(Value::Number)
                .unwrap_or(Value::Null),
            4 => Value::String(format!("n{}", rng.next() % 50)),
            5 => Value::Array((0..rng.next() % 4).map(|_| gen(rng, depth - 1)).collect()),
            _ => {
                let mut o = serde_json::Map::new();
                for key in [
                    "name",
                    "params",
                    "enabled",
                    "chain",
                    "eq_bands",
                    "version",
                    "gain_db",
                    "delay_time",
                    "x",
                ] {
                    if rng.next().is_multiple_of(2) {
                        o.insert(key.into(), gen(rng, depth - 1));
                    }
                }
                Value::Object(o)
            }
        }
    }

    fn finite(s: &AppState) -> bool {
        s.input_gain_db.is_finite()
            && s.output_gain_db.is_finite()
            && s.pitch_semitones.is_finite()
            && s.delay.iter().all(|v| v.is_finite())
            && s.reverb.iter().all(|v| v.is_finite())
            && s.distortion.iter().all(|v| v.is_finite())
            && s.modulation.iter().all(|v| v.is_finite())
            && s.vocal.iter().all(|v| v.is_finite())
            && s.eq_bands
                .iter()
                .all(|b| b.frequency.is_finite() && b.q.is_finite() && b.gain_db.is_finite())
    }

    #[test]
    fn fuzz_random_json_into_apply_preset_never_panics_or_poisons() {
        let engine = AudioEngine::new();
        let mut rng = Rng(0x2545f4914f6cdd1d);
        for _ in 0..4000 {
            let text = serde_json::to_string(&gen(&mut rng, 4)).unwrap();
            if let Ok(preset) = serde_json::from_str::<Preset>(&text) {
                let preset = presets::migrate(preset);
                let _ = presets::validate(&preset); // no panic
                let mut snapshot = preset_to_state(&preset);
                if snapshot.eq_bands.is_empty() {
                    snapshot.eq_bands = engine.eq_bands();
                }
                engine.apply_state(&snapshot); // no panic
                assert!(finite(&engine.state()), "non-finite after preset {text}");
            }
        }
    }
}
