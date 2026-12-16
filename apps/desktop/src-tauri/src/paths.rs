//! Path handling for user-facing files.
//!
//! The UI passes plain strings for preset directories, recording paths and
//! config files. Without validation a malicious or mistaken value could read
//! or overwrite files anywhere the app process can reach. Every path is
//! therefore resolved relative to an application-owned root and checked before
//! it reaches the filesystem.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathError {
    Empty,
    AbsoluteNotAllowed,
    ParentTraversal,
    InvalidComponent,
    OutsideRoot,
    ReservedName,
}

impl std::fmt::Display for PathError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = match self {
            PathError::Empty => "path is empty",
            PathError::AbsoluteNotAllowed => "absolute paths are not allowed",
            PathError::ParentTraversal => "parent directory traversal is not allowed",
            PathError::InvalidComponent => "path contains an invalid component",
            PathError::OutsideRoot => "path resolves outside the application directory",
            PathError::ReservedName => "file name is reserved on this platform",
        };
        f.write_str(text)
    }
}

impl std::error::Error for PathError {}

/// Reject path strings that contain traversal, absolute prefixes, or prefixes.
pub fn validate_relative(input: &str) -> Result<PathBuf, PathError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(PathError::Empty);
    }
    let path = Path::new(trimmed);
    if path.is_absolute() {
        return Err(PathError::AbsoluteNotAllowed);
    }
    for component in path.components() {
        match component {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir => return Err(PathError::ParentTraversal),
            _ => return Err(PathError::InvalidComponent),
        }
    }
    Ok(path.to_path_buf())
}

/// Resolve `input` under `root`, rejecting escapes and normalising separators.
///
/// The lexical prefix check is repeated on the canonical form of the deepest
/// existing ancestor, so a symlink inside `root` cannot redirect the path
/// outside it. Canonicalization is skipped when nothing on the path exists yet.
pub fn resolve_under(root: &Path, input: &str) -> Result<PathBuf, PathError> {
    let relative = validate_relative(input)?;
    let candidate = root.join(relative);
    if !candidate.starts_with(root) {
        return Err(PathError::OutsideRoot);
    }
    if let Some(canonical_root) = canonical_existing(root) {
        if let Some(canonical_ancestor) = canonical_existing(&candidate) {
            if !canonical_ancestor.starts_with(&canonical_root) {
                return Err(PathError::OutsideRoot);
            }
        }
    }
    Ok(candidate)
}

/// Canonicalize the deepest existing ancestor of `path`.
fn canonical_existing(path: &Path) -> Option<PathBuf> {
    let mut current = path;
    loop {
        if let Ok(canonical) = fs::canonicalize(current) {
            return Some(canonical);
        }
        match current.parent() {
            Some(parent) if parent != current => current = parent,
            _ => return None,
        }
    }
}

/// Resolve `input` under `root` and sanitise its final component with
/// [`safe_file_name`].
pub fn resolve_file_under(root: &Path, input: &str) -> Result<PathBuf, PathError> {
    let path = resolve_under(root, input)?;
    let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
    let name = match path.file_name().and_then(|name| name.to_str()) {
        Some(name) => safe_file_name(name)?,
        None => "untitled".into(),
    };
    Ok(parent.join(name))
}

/// Sanitise a user-supplied file name: keep alphanumerics, dash, underscore and
/// dot, collapse everything else, and never allow a leading dot. Names that
/// would address a Windows device or an alternate data stream are rejected.
pub fn safe_file_name(name: &str) -> Result<String, PathError> {
    if name.contains(':') {
        return Err(PathError::ReservedName);
    }
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
            out.push(c);
        } else {
            out.push('_');
        }
    }
    while out.starts_with('.') || out.starts_with('_') {
        out.remove(0);
    }
    if out.is_empty() {
        out.push_str("untitled");
    }
    let stem = out.split('.').next().unwrap_or("");
    if is_reserved_stem(stem) {
        return Err(PathError::ReservedName);
    }
    Ok(out)
}

/// Windows reserves device names (CON, NUL, COM1..) regardless of extension.
fn is_reserved_stem(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    let bytes = upper.as_bytes();
    bytes.len() == 4
        && (bytes.starts_with(b"COM") || bytes.starts_with(b"LPT"))
        && bytes[3].is_ascii_digit()
}

/// Application directory used when the platform config directory is
/// unavailable (for example a read-only or unset home directory).
pub fn fallback_root() -> PathBuf {
    std::env::temp_dir().join("aurivo")
}

/// Write bytes to disk atomically through a temporary file in the same
/// directory, then rename. Existing files are never partially overwritten.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let mut temp = path.to_path_buf();
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("bin");
    temp.set_extension(format!("{ext}.tmp"));
    fs::write(&temp, bytes)?;
    match fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        Err(err) => {
            let _ = fs::remove_file(&temp);
            Err(err)
        }
    }
}

/// Ensure a directory exists inside `root` and return it.
pub fn ensure_dir(root: &Path, relative: &str) -> Result<PathBuf, PathError> {
    let dir = resolve_under(root, relative)?;
    fs::create_dir_all(&dir).map_err(|_| PathError::InvalidComponent)?;
    Ok(dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_normal_relative_paths() {
        assert_eq!(
            validate_relative("presets").unwrap(),
            PathBuf::from("presets")
        );
        assert_eq!(
            validate_relative("./presets/voice.json").unwrap(),
            PathBuf::from("./presets/voice.json")
        );
        assert_eq!(
            validate_relative("a/b/c.wav").unwrap(),
            PathBuf::from("a/b/c.wav")
        );
    }

    #[test]
    fn rejects_traversal_and_absolute_paths() {
        assert_eq!(
            validate_relative("../etc/passwd"),
            Err(PathError::ParentTraversal)
        );
        assert_eq!(
            validate_relative("a/../../b"),
            Err(PathError::ParentTraversal)
        );
        assert!(validate_relative("/etc/passwd").is_err());
        assert_eq!(validate_relative(""), Err(PathError::Empty));
    }

    #[test]
    fn file_names_are_sanitised() {
        assert_eq!(safe_file_name("My Voice!.wav").unwrap(), "My_Voice_.wav");
        assert_eq!(safe_file_name("...hidden").unwrap(), "hidden");
        assert_eq!(safe_file_name("").unwrap(), "untitled");
        assert!(!safe_file_name("..").unwrap().starts_with('.'));
    }

    #[test]
    fn reserved_device_names_are_rejected() {
        for name in [
            "CON",
            "con.wav",
            "NUL.txt",
            "Aux",
            "PRN.tar.gz",
            "COM0",
            "COM1.wav",
            "com9",
            "LPT0.json",
            "lpt9",
        ] {
            assert_eq!(safe_file_name(name), Err(PathError::ReservedName), "{name}");
        }
    }

    #[test]
    fn names_that_only_look_reserved_are_accepted() {
        for name in ["console.wav", "COM10.wav", "null_preset.json", "auxiliary"] {
            assert!(safe_file_name(name).is_ok(), "{name}");
        }
    }

    #[test]
    fn alternate_data_streams_are_rejected() {
        assert_eq!(
            safe_file_name("recording.wav:stream"),
            Err(PathError::ReservedName)
        );
        assert_eq!(safe_file_name(":hidden"), Err(PathError::ReservedName));
        let root = std::env::temp_dir().join(format!("aurivo-ads-{}", std::process::id()));
        assert_eq!(
            resolve_file_under(&root, "exports/voice.wav:evil"),
            Err(PathError::ReservedName)
        );
    }

    #[test]
    fn fallback_root_lives_under_the_temp_directory() {
        let fallback = fallback_root();
        assert_eq!(fallback, std::env::temp_dir().join("aurivo"));
        assert!(fallback.is_absolute());
    }

    #[test]
    fn resolve_under_rejects_symlink_escape() {
        let base = std::env::temp_dir().join(format!("aurivo-link-{}", std::process::id()));
        let root = base.join("root");
        let outside = base.join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let link = root.join("escape");
        #[cfg(unix)]
        let linked = std::os::unix::fs::symlink(&outside, &link).is_ok();
        #[cfg(windows)]
        let linked = std::os::windows::fs::symlink_dir(&outside, &link).is_ok();
        #[cfg(not(any(unix, windows)))]
        let linked = false;
        if linked {
            assert_eq!(
                resolve_under(&root, "escape/voice.wav"),
                Err(PathError::OutsideRoot)
            );
        }
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn resolve_under_keeps_paths_inside_root() {
        let root = std::env::temp_dir().join(format!("aurivo-paths-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let resolved = resolve_under(&root, "presets/voice.json").unwrap();
        assert!(resolved.starts_with(&root));
        assert_eq!(
            resolve_under(&root, "../escape"),
            Err(PathError::ParentTraversal)
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn resolve_file_under_sanitises_the_file_name() {
        let root = std::env::temp_dir().join(format!("aurivo-file-{}", std::process::id()));
        let resolved = resolve_file_under(&root, "exports/My Bundle!.json").unwrap();
        assert_eq!(resolved, root.join("exports").join("My_Bundle_.json"));
        assert_eq!(
            resolve_file_under(&root, "../escape.json"),
            Err(PathError::ParentTraversal)
        );
        assert!(resolve_file_under(&root, "/etc/passwd").is_err());
    }

    #[test]
    fn atomic_write_replaces_existing_file() {
        let dir = std::env::temp_dir().join(format!("aurivo-atomic-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("state.json");
        atomic_write(&path, b"first").unwrap();
        atomic_write(&path, b"second").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second");
        assert!(!dir.join("state.json.tmp").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ensure_dir_creates_nested_directories() {
        let root = std::env::temp_dir().join(format!("aurivo-dirs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let dir = ensure_dir(&root, "nested/deeper").unwrap();
        assert!(dir.is_dir());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn windows_drive_prefix_is_rejected() {
        #[cfg(windows)]
        {
            assert!(validate_relative("C:\\Users\\secret").is_err());
        }
    }
}
