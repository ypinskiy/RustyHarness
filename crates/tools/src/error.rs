//! Tool-layer errors.

#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error("I/O error {context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },

    #[error("tool {name} failed to spawn: {source}")]
    Spawn {
        name: String,
        #[source]
        source: std::io::Error,
    },

    #[error("tool {name} timed out after {timeout_seconds}s")]
    Timeout { name: String, timeout_seconds: u64 },

    #[error("tool {name} produced malformed output: {detail}")]
    BadOutput { name: String, detail: String },

    #[error("{0}")]
    Message(String),
}

impl ToolError {
    pub fn io(context: impl Into<String>, source: std::io::Error) -> Self {
        Self::Io {
            context: context.into(),
            source,
        }
    }

    pub fn message(msg: impl Into<String>) -> Self {
        Self::Message(msg.into())
    }
}

impl From<std::io::Error> for ToolError {
    fn from(source: std::io::Error) -> Self {
        Self::Io {
            context: "I/O operation".to_string(),
            source,
        }
    }
}
