//! MCP client errors.

use serde_json::Value;

#[derive(Debug, thiserror::Error)]
pub enum McpError {
    #[error("I/O error {context}: {source}")]
    Io {
        context: String,
        #[source]
        source: std::io::Error,
    },

    #[error("MCP server {name} failed to spawn: {source}")]
    Spawn {
        name: String,
        #[source]
        source: std::io::Error,
    },

    #[error("JSON-RPC error {code}: {message}")]
    JsonRpc {
        code: i64,
        message: String,
        data: Option<Value>,
    },

    #[error("malformed MCP response: {0}")]
    BadResponse(String),

    #[error("request to MCP server {name} timed out after {timeout_seconds}s")]
    Timeout { name: String, timeout_seconds: u64 },

    #[error("transport error: {0}")]
    Transport(String),

    #[error("invalid MCP configuration: {0}")]
    Config(String),
}

impl McpError {
    pub fn io(context: impl Into<String>, source: std::io::Error) -> Self {
        Self::Io {
            context: context.into(),
            source,
        }
    }

    pub fn bad_response(detail: impl Into<String>) -> Self {
        Self::BadResponse(detail.into())
    }
}

impl From<std::io::Error> for McpError {
    fn from(source: std::io::Error) -> Self {
        Self::Io {
            context: "I/O operation".to_string(),
            source,
        }
    }
}

impl From<serde_json::Error> for McpError {
    fn from(source: serde_json::Error) -> Self {
        Self::BadResponse(format!("JSON parse error: {source}"))
    }
}
