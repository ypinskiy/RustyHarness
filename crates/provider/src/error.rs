//! Provider-layer errors.
//!
//! Pre-stream failures (transport, non-2xx) are returned as
//! [`ProviderError`] by [`ChatProvider::chat_stream`]; mid-stream
//! failures become [`crate::ChatChunk::Error`] so partial text is
//! preserved (PLAN Phase 2 TODO).

pub type Result<T> = std::result::Result<T, ProviderError>;

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("transport error: {0}")]
    Transport(#[from] reqwest::Error),

    /// Non-2xx response. `body` is the raw response body (usually an
    /// OpenAI-style `{"error": {...}}` payload; see fixture
    /// `04-error-unknown-model.json`).
    #[error("HTTP {status} from provider: {body}")]
    HttpStatus { status: u16, body: String },

    #[error("invalid provider response: {0}")]
    InvalidResponse(String),

    #[error("malformed SSE chunk: {0}")]
    MalformedChunk(String),

    #[error("stream interrupted: {0}")]
    StreamInterrupted(String),
}

impl ProviderError {
    #[must_use]
    pub fn http_status(status: reqwest::StatusCode, body: String) -> Self {
        Self::HttpStatus {
            status: status.as_u16(),
            body,
        }
    }
}
