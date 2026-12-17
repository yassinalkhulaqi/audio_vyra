//! Small JSON config for device selection and startup parameters.
//!
//! The on-disk format is a **versioned envelope** (`version`, `input_device`,
//! `output_device`, `params`, `state`). Every field is optional on load.
//! Older flat configs — only `gain_db` and device names, no `version`, no
//! `params` — are detected and migrated on load; `version` 0 is upgraded; a
//! `version` newer than this build understands is rejected. A file that cannot
//! be parsed is kept as `config.json.bak-<timestamp>` and the error is
//! returned. Writes are atomic (temporary file + rename).

use aurivo_audio_engine::AppState;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

/// Current on-disk config format version.
pub const CONFIG_FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// On-disk format version; always written as `CONFIG_FORMAT_VERSION`.
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default)]
    pub input_device: Option<String>,
    #[serde(default)]
    pub output_device: Option<String>,
    #[serde(default)]
    pub params: BTreeMap<String, f32>,
    #[serde(default)]
    pub state: Option<AppState>,
}

fn default_version() -> u32 {
    CONFIG_FORMAT_VERSION
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_FORMAT_VERSION,
            input_device: None,
            output_device: None,
            params: BTreeMap::new(),
            state: None,
        }
    }
}

/// Parse `text`, migrate legacy shapes, and produce a current `Config`.
pub fn parse(text: &str) -> io::Result<Config> {
    let value: Value = serde_json::from_str(text)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    let value = migrate_value(value)?;
    let mut cfg: Config = serde_json::from_value(value)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    // Untrusted numbers: drop any non-finite entries rather than poison DSP.
    cfg.params.retain(|_, v| v.is_finite());
    cfg.version = CONFIG_FORMAT_VERSION;
    Ok(cfg)
}

/// Migrate a raw JSON value to the current envelope shape.
fn migrate_value(value: Value) -> io::Result<Value> {
    let Value::Object(mut obj) = value else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "config root must be a JSON object",
        ));
    };

    let version = match obj.get("version") {
        None => 0, // legacy: no version key
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0) as u32,
        Some(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "config version must be a non-negative integer",
            ))
        }
    };

    if version > CONFIG_FORMAT_VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("config version {version} is newer than this app"),
        ));
    }

    // Legacy flat form: top-level `gain_db`, no `params`. Wrap it.
    if version == 0 {
        let mut params = match obj.remove("params") {
            Some(Value::Object(m)) => m,
            _ => serde_json::Map::new(),
        };
        if let Some(db) = obj.remove("gain_db") {
            if db.is_number() {
                params.insert("gain_db".to_string(), db);
            }
        }
        obj.insert("params".to_string(), Value::Object(params));
    }

    obj.insert("version".to_string(), Value::from(CONFIG_FORMAT_VERSION));
    Ok(Value::Object(obj))
}

/// Load the config at `path`.
///
/// A missing file means a fresh install and yields [`Config::default`]. Any
/// other failure is never silently discarded: the unreadable file is renamed
/// to `config.json.bak-<timestamp>` (its bytes are kept intact) and the error
/// is returned so the UI can surface it instead of overwriting user data on
/// the next save.
pub fn load<P: AsRef<Path>>(path: P) -> io::Result<Config> {
    let path = path.as_ref();
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Config::default()),
        Err(e) => return Err(quarantine(path, e)),
    };
    parse(&text).map_err(|e| quarantine(path, e))
}

/// Move a broken config out of the way and return an error that names the
/// backup, so a later save cannot destroy the user's original content.
fn quarantine(path: &Path, error: io::Error) -> io::Error {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config.json");
    let mut backup = path.with_file_name(format!("{name}.bak-{stamp}"));
    let mut suffix = 1;
    while backup.exists() {
        backup = path.with_file_name(format!("{name}.bak-{stamp}-{suffix}"));
        suffix += 1;
    }
    match fs::rename(path, &backup) {
        Ok(()) => io::Error::new(
            error.kind(),
            format!("{error} (unreadable file kept as {})", backup.display()),
        ),
        Err(rename_error) => io::Error::new(
            error.kind(),
            format!("{error} (could not keep a backup: {rename_error})"),
        ),
    }
}

pub fn save<P: AsRef<Path>>(path: P, cfg: &Config) -> io::Result<()> {
    let mut cfg = cfg.clone();
    cfg.version = CONFIG_FORMAT_VERSION;
    let text = serde_json::to_string_pretty(&cfg)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    crate::paths::atomic_write(path.as_ref(), text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trips_full_state() {
        let dir = std::env::temp_dir().join(format!("aurivo-config-test-{}", std::process::id()));
        let path = dir.join("config.json");
        let cfg = Config {
            input_device: Some("mic".into()),
            output_device: Some("speakers".into()),
            params: BTreeMap::new(),
            state: Some(AppState::default()),
            ..Default::default()
        };
        save(&path, &cfg).unwrap();
        let loaded = load(&path).unwrap();
        assert_eq!(loaded.version, CONFIG_FORMAT_VERSION);
        assert_eq!(loaded.input_device.as_deref(), Some("mic"));
        assert_eq!(loaded.output_device.as_deref(), Some("speakers"));
        let state = loaded.state.expect("state should be saved");
        assert_eq!(state.chain.len(), 12);
        assert!(state.enabled.values().all(|v| *v));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_config_defaults_empty() {
        let path = std::env::temp_dir().join(format!("aurivo-missing-{}.json", std::process::id()));
        let cfg = load(&path).unwrap();
        assert!(cfg.state.is_none());
        assert!(cfg.input_device.is_none());
        assert_eq!(cfg.version, CONFIG_FORMAT_VERSION);
    }

    #[test]
    fn legacy_flat_config_is_migrated_into_versioned_envelope() {
        // Old shape: only `gain_db` + device names, no version, no params.
        let legacy = r#"{
            "input_device": "mic",
            "output_device": "speakers",
            "gain_db": 6.0
        }"#;
        let cfg = parse(legacy).unwrap();
        assert_eq!(cfg.version, CONFIG_FORMAT_VERSION);
        assert_eq!(cfg.input_device.as_deref(), Some("mic"));
        assert_eq!(cfg.output_device.as_deref(), Some("speakers"));
        assert_eq!(cfg.params.get("gain_db").copied(), Some(6.0));
        assert!(cfg.state.is_none());
    }

    #[test]
    fn legacy_config_without_gain_db_is_migrated() {
        let cfg = parse(r#"{"input_device": null, "output_device": null}"#).unwrap();
        assert_eq!(cfg.version, CONFIG_FORMAT_VERSION);
        assert!(cfg.params.is_empty());
    }

    #[test]
    fn version_zero_is_upgraded() {
        let cfg = parse(r#"{"version": 0, "gain_db": 3.0}"#).unwrap();
        assert_eq!(cfg.version, CONFIG_FORMAT_VERSION);
        assert_eq!(cfg.params.get("gain_db").copied(), Some(3.0));
    }

    #[test]
    fn newer_version_is_rejected() {
        let err = parse(r#"{"version": 9999}"#).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn non_object_root_is_rejected() {
        assert!(parse("[]").is_err());
        assert!(parse("42").is_err());
        assert!(parse("not json").is_err());
    }

    #[test]
    fn saved_output_is_versioned() {
        let dir = std::env::temp_dir().join(format!("aurivo-config-ver-{}", std::process::id()));
        let path = dir.join("config.json");
        save(&path, &Config::default()).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(&format!("\"version\": {CONFIG_FORMAT_VERSION}")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_fields_fall_back_to_defaults() {
        let cfg = parse(r#"{"version": 1}"#).unwrap();
        assert!(cfg.input_device.is_none());
        assert!(cfg.output_device.is_none());
        assert!(cfg.params.is_empty());
        assert!(cfg.state.is_none());

        // An old AppState without recently added fields still loads.
        let cfg = parse(r#"{"version": 1, "state": {"input_gain_db": 3.0}}"#).unwrap();
        let state = cfg.state.expect("state should load");
        assert_eq!(state.input_gain_db, 3.0);
        assert!(state.delay.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn corrupt_config_is_quarantined_and_load_returns_an_error() {
        let dir = std::env::temp_dir().join(format!("aurivo-config-bad-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let original = "{ this is not json";
        fs::write(&path, original).unwrap();

        let err = load(&path).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(!path.exists(), "broken file must be moved aside");

        let backups: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("config.json.bak-")
            })
            .collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read_to_string(backups[0].path()).unwrap(), original);

        // The next load sees no config and starts from defaults.
        assert!(load(&path).unwrap().state.is_none());
        fs::remove_dir_all(dir).unwrap();
    }
}
