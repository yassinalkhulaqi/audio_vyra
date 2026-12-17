//! Structured errors crossing the Tauri command boundary.
//!
//! Commands return `Result<T, CommandError>` so the UI receives a stable
//! `{ kind, detail }` object instead of an opaque string. Conversions from the
//! workspace error types live here, next to the variants they map to.

use aurivo_core::AurivoError;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum CommandError {
    Audio(String),
    Path(String),
    Io(String),
    Json(String),
    Invalid(String),
    Internal(String),
}

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Audio(message) => write!(f, "audio error: {message}"),
            Self::Path(message) => write!(f, "path error: {message}"),
            Self::Io(message) => write!(f, "io error: {message}"),
            Self::Json(message) => write!(f, "json error: {message}"),
            Self::Invalid(message) => write!(f, "invalid input: {message}"),
            Self::Internal(message) => write!(f, "internal error: {message}"),
        }
    }
}

impl std::error::Error for CommandError {}

impl From<AurivoError> for CommandError {
    fn from(error: AurivoError) -> Self {
        match error {
            AurivoError::DeviceNotFound(message) | AurivoError::Stream(message) => {
                Self::Audio(message)
            }
            AurivoError::InvalidConfig(message) => Self::Internal(message),
            AurivoError::Io(error) => Self::Io(error.to_string()),
            other => Self::Internal(other.to_string()),
        }
    }
}

impl From<crate::paths::PathError> for CommandError {
    fn from(error: crate::paths::PathError) -> Self {
        Self::Path(error.to_string())
    }
}

impl From<std::io::Error> for CommandError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

impl From<serde_json::Error> for CommandError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::PathError;
    use std::io;

    #[test]
    fn audio_errors_keep_their_message() {
        let engine = CommandError::from(AurivoError::Stream("no f32 output".into()));
        assert_eq!(engine, CommandError::Audio("no f32 output".into()));
        let missing = CommandError::from(AurivoError::DeviceNotFound("input".into()));
        assert_eq!(missing, CommandError::Audio("input".into()));
    }

    #[test]
    fn io_and_path_errors_map_to_their_kinds() {
        let io_error = CommandError::from(io::Error::new(io::ErrorKind::NotFound, "missing"));
        assert!(matches!(io_error, CommandError::Io(_)));
        let path_error = CommandError::from(PathError::ParentTraversal);
        assert_eq!(
            path_error,
            CommandError::Path("parent directory traversal is not allowed".into())
        );
    }

    #[test]
    fn json_errors_are_not_string_erased() {
        let error = serde_json::from_str::<serde_json::Value>("{").unwrap_err();
        assert!(matches!(CommandError::from(error), CommandError::Json(_)));
    }

    #[test]
    fn serializes_as_a_tagged_object() {
        let json = serde_json::to_value(CommandError::Path("escape".into())).unwrap();
        assert_eq!(json["kind"], "path");
        assert_eq!(json["detail"], "escape");
    }

    #[test]
    fn display_includes_the_kind() {
        let text = CommandError::Internal("lock poisoned".into()).to_string();
        assert!(text.contains("internal"));
        assert!(text.contains("lock poisoned"));
    }
}
