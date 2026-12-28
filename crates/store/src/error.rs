//! Store-layer errors.

use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("I/O error {context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },

    #[error("corrupt data at {path}: {detail}")]
    Corrupt { path: PathBuf, detail: String },

    #[error("workspace {0} not found")]
    WorkspaceNotFound(String),

    #[error("session {0} not found")]
    SessionNotFound(String),

    #[error("message {0} not found in session")]
    MessageNotFound(String),
}

impl StoreError {
    pub fn io(context: impl Into<String>, source: std::io::Error) -> Self {
        Self::Io {
            context: context.into(),
            source,
        }
    }
}

impl From<std::io::Error> for StoreError {
    fn from(source: std::io::Error) -> Self {
        Self::Io {
            context: "I/O operation".to_string(),
            source,
        }
    }
}
