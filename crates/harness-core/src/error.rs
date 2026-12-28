//! Shared error type for the workspace.
//!
//! Crates map their local failures onto [`HarnessError`] at the
//! boundary; the Tauri shell converts it to a serializable string
//! for the frontend. Keep variants coarse: Phase 1 needs I/O,
//! serialization, path resolution, and a generic application error.

use std::path::PathBuf;

pub type Result<T> = std::result::Result<T, HarnessError>;

#[derive(Debug, thiserror::Error)]
pub enum HarnessError {
    #[error("I/O error {context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },

    #[error("failed to serialize/deserialize data: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("cannot resolve global data directory for {app_name:?}")]
    GlobalDirUnavailable { app_name: String },

    #[error("path error for {path:?}: {reason}")]
    Path { path: PathBuf, reason: String },

    #[error("configuration error: {0}")]
    Config(String),

    #[error("{0}")]
    Message(String),
}

impl HarnessError {
    pub fn io(context: impl Into<String>, source: std::io::Error) -> Self {
        Self::Io {
            context: context.into(),
            source,
        }
    }

    pub fn path(path: impl Into<PathBuf>, reason: impl Into<String>) -> Self {
        Self::Path {
            path: path.into(),
            reason: reason.into(),
        }
    }

    pub fn message(msg: impl Into<String>) -> Self {
        Self::Message(msg.into())
    }
}

impl From<std::io::Error> for HarnessError {
    fn from(source: std::io::Error) -> Self {
        Self::Io {
            context: "I/O operation".to_string(),
            source,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_variant_keeps_context_and_source() {
        let err = HarnessError::io("writing session file", std::io::Error::from_raw_os_error(2));
        let text = err.to_string();
        assert!(text.contains("writing session file"), "{text}");
        // OS error wording is platform-specific; assert the errno instead.
        assert!(text.contains("(os error 2)"), "{text}");
    }

    #[test]
    fn path_variant_renders_path() {
        let err = HarnessError::path("/tmp/nope", "parent is a file");
        assert!(err.to_string().contains("parent is a file"));
    }

    #[test]
    fn serde_error_converts() {
        let bad: serde_json::Error =
            serde_json::from_str::<serde_json::Value>("{nope").unwrap_err();
        let err: HarnessError = bad.into();
        assert!(matches!(err, HarnessError::Serialization(_)));
    }
}
