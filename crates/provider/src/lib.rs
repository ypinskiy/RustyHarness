//! OpenAI-compatible provider client: streaming chat, model
//! listing, capability inference, and thinking-level translation.
//!
//! Design: [`ChatProvider`] (native `async fn` trait) with one
//! implementation, [`OpenAiCompatibleProvider`], covering `OpenAI`,
//! `OpenRouter`, LM Studio, Ollama, `vLLM`, and `LocalAI`. Thinking
//! mapping follows ADR 0002; capability inference follows
//! PLAN §3.26. Tests run against wiremock servers replaying the
//! live-captured fixtures in `tests/fixtures/` (Phase 0).

pub mod capabilities;
pub mod chunk;
pub mod config;
pub mod error;
pub mod provider;
pub mod request;
pub mod sse;
pub mod thinking;
pub mod types;
pub mod usage;

pub use capabilities::{apply_overrides, infer_capabilities};
pub use chunk::{ChatChunk, FinishReason, ToolCallAccumulator, ToolCallDelta};
pub use config::ProviderConfig;
pub use error::{ProviderError, Result};
pub use provider::{ChatProvider, ChatStream, OpenAiCompatibleProvider};
pub use thinking::{ThinkingLevel, ThinkingStyle};
pub use types::{
    ChatMessage, ChatRequest, ModelCapabilities, ModelCapabilityOverrides, ModelInfo, Role,
    ToolCall, ToolDefinition,
};
pub use usage::{TurnTokenRecord, Usage};
