//! [`ChatProvider`] trait and the OpenAI-compatible implementation.
//!
//! Pre-stream failures (transport, non-2xx) surface as
//! [`ProviderError`] from [`ChatProvider::chat_stream`]. Once
//! streaming, malformed chunks and disconnects surface as
//! [`ChatChunk::Error`] so partial text is preserved.

use std::{collections::VecDeque, pin::Pin, time::Duration};

use futures_util::{Stream, StreamExt, stream::unfold};
use reqwest::{RequestBuilder, Response};
use serde_json::{Value, json};

use crate::{
    ProviderError, Result,
    capabilities::infer_capabilities,
    chunk::{ChatChunk, FinishReason},
    config::ProviderConfig,
    request::build_request_json,
    types::{ChatRequest, ModelCapabilities, ModelInfo},
};

/// A streaming chat-completion response: one [`ChatChunk`] per
/// delta, terminated by a `Finish` (or a terminal `Error` on
/// disconnect).
pub type ChatStream = Pin<Box<dyn Stream<Item = ChatChunk> + Send>>;

// `async-trait` (rather than native async-fn traits) so the trait
// can be used as `dyn ChatProvider` with Send futures.
#[async_trait::async_trait]
pub trait ChatProvider: Send + Sync {
    /// `GET {base}/models`, with capabilities inferred from each
    /// entry's metadata (ADR 0006/§3.26). Unknown stays `None`.
    async fn list_models(&self) -> Result<Vec<ModelInfo>>;

    /// Cheap reachability check: `GET {base}/models` must be 2xx.
    async fn test_connection(&self) -> Result<()>;

    /// Stream a chat completion. The initial request is sent
    /// eagerly: transport failures and non-2xx responses are
    /// returned as `Err`; mid-stream failures arrive as
    /// [`ChatChunk::Error`] chunks.
    async fn chat_stream(&self, request: ChatRequest) -> Result<ChatStream>;

    /// Lightweight capability probe for one model. Implementations
    /// must treat failure as "unknown", never as a reason to block
    /// model selection (PLAN §3.26). The default implementation
    /// re-fetches `/models` and returns its inferred capabilities.
    async fn probe_capabilities(&self, model_id: &str) -> Result<ModelCapabilities> {
        self.list_models()
            .await?
            .into_iter()
            .find(|m| m.id == model_id)
            .map(|m| m.capabilities)
            .ok_or_else(|| {
                ProviderError::InvalidResponse(format!("model {model_id:?} not in /models"))
            })
    }
}

const DEFAULT_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const DEFAULT_READ_TIMEOUT: Duration = Duration::from_secs(300);

pub struct OpenAiCompatibleProvider {
    config: ProviderConfig,
    client: reqwest::Client,
}

impl OpenAiCompatibleProvider {
    /// # Errors
    ///
    /// Returns [`ProviderError::Transport`] if the HTTP client
    /// cannot be built.
    pub fn new(config: ProviderConfig) -> Result<Self> {
        let client = reqwest::Client::builder()
            .connect_timeout(DEFAULT_CONNECT_TIMEOUT)
            .read_timeout(DEFAULT_READ_TIMEOUT)
            .build()?;
        Ok(Self { config, client })
    }

    #[must_use]
    pub fn config(&self) -> &ProviderConfig {
        &self.config
    }

    /// Attach `Authorization: Bearer …` (when a key is set) and
    /// any configured custom headers. Custom headers are applied
    /// after auth, so a user header may override it.
    fn apply_headers(&self, builder: RequestBuilder) -> RequestBuilder {
        let mut builder = match &self.config.api_key {
            Some(key) if !key.is_empty() => {
                builder.header(reqwest::header::AUTHORIZATION, format!("Bearer {key}"))
            }
            _ => builder,
        };
        for (name, value) in &self.config.headers {
            builder = builder.header(name.as_str(), value.as_str());
        }
        builder
    }

    async fn send_checked(&self, builder: RequestBuilder) -> Result<Response> {
        let response = self.apply_headers(builder).send().await?;
        if response.status().is_success() {
            Ok(response)
        } else {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            Err(ProviderError::http_status(status, body))
        }
    }

    async fn get_models_json(&self) -> Result<Value> {
        let response = self
            .send_checked(self.client.get(self.config.url("/models")))
            .await?;
        response
            .json::<Value>()
            .await
            .map_err(ProviderError::Transport)
    }
}

#[async_trait::async_trait]
impl ChatProvider for OpenAiCompatibleProvider {
    async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        let value = self.get_models_json().await?;
        let Some(data) = value.get("data").and_then(Value::as_array) else {
            return Err(ProviderError::InvalidResponse(
                "GET /models response has no `data` array".to_string(),
            ));
        };
        let mut models = Vec::new();
        for entry in data {
            let Some(id) = entry.get("id").and_then(Value::as_str) else {
                continue;
            };
            let capabilities = infer_capabilities(entry);
            models.push(ModelInfo {
                context_window: capabilities.context_window,
                id: id.to_string(),
                capabilities,
            });
        }
        Ok(models)
    }

    async fn test_connection(&self) -> Result<()> {
        self.send_checked(self.client.get(self.config.url("/models")))
            .await?;
        Ok(())
    }

    async fn chat_stream(&self, request: ChatRequest) -> Result<ChatStream> {
        let body = build_request_json(&request);
        let response = self
            .send_checked(
                self.client
                    .post(self.config.url("/chat/completions"))
                    .json(&body),
            )
            .await?;
        Ok(stream_from_response(response))
    }

    async fn probe_capabilities(&self, model_id: &str) -> Result<ModelCapabilities> {
        // One minimal non-streaming completion (no tools, no
        // thinking fields, max_tokens 1). If the response message
        // carries a reasoning field, the model emits reasoning.
        // Anything else stays unknown — absence of a field on a
        // 1-token reply proves nothing.
        let response =
            self.send_checked(self.client.post(self.config.url("/chat/completions")).json(
                &json!({
                    "model": model_id,
                    "messages": [{ "role": "user", "content": "hi" }],
                    "max_tokens": 1,
                    "stream": false,
                }),
            ))
            .await?;
        let value = response
            .json::<Value>()
            .await
            .map_err(ProviderError::Transport)?;
        let supports_reasoning = value
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|choices| choices.first())
            .and_then(|choice| choice.get("message"))
            .and_then(|message| {
                message
                    .get("reasoning_content")
                    .or_else(|| message.get("reasoning"))
                    .map(|_| true)
            });
        Ok(ModelCapabilities {
            supports_reasoning,
            ..Default::default()
        })
    }
}

type BytesStream =
    Pin<Box<dyn Stream<Item = std::result::Result<bytes::Bytes, reqwest::Error>> + Send>>;

struct StreamState {
    bytes: BytesStream,
    buffer: Vec<u8>,
    queue: VecDeque<ChatChunk>,
    pending_finish: Option<FinishReason>,
    pending_usage: Option<crate::usage::Usage>,
    saw_done: bool,
    ended: bool,
}

fn flush_finish(state: &mut StreamState) {
    if let Some(reason) = state.pending_finish.take() {
        state.queue.push_back(ChatChunk::Finish {
            reason,
            usage: state.pending_usage.take(),
        });
    }
}

fn handle_line(state: &mut StreamState, line: &[u8]) {
    let Ok(text) = std::str::from_utf8(line) else {
        return;
    };
    let text = text.trim_end_matches('\r');
    let Some(data) = text.strip_prefix("data:") else {
        return; // event:, id:, comments, blank lines
    };
    let data = data.trim_start();
    if crate::sse::is_done(data) {
        state.saw_done = true;
        state.ended = true;
        flush_finish(state);
        return;
    }
    match crate::sse::parse_data_payload(data) {
        Ok(events) => {
            for event in events {
                match event {
                    crate::sse::ParsedEvent::Text(text) => {
                        state.queue.push_back(ChatChunk::Text(text));
                    }
                    crate::sse::ParsedEvent::Reasoning(text) => {
                        state.queue.push_back(ChatChunk::Reasoning(text));
                    }
                    crate::sse::ParsedEvent::ToolCallDelta(delta) => {
                        state.queue.push_back(ChatChunk::ToolCallDelta(delta));
                    }
                    crate::sse::ParsedEvent::Finish(reason) => {
                        if let Some(usage) = state.pending_usage.take() {
                            state.queue.push_back(ChatChunk::Finish {
                                reason,
                                usage: Some(usage),
                            });
                        } else {
                            state.pending_finish = Some(reason);
                        }
                    }
                    crate::sse::ParsedEvent::Usage(usage) => {
                        if let Some(reason) = state.pending_finish.take() {
                            state.queue.push_back(ChatChunk::Finish {
                                reason,
                                usage: Some(usage),
                            });
                        } else {
                            state.pending_usage = Some(usage);
                        }
                    }
                }
            }
        }
        Err(err) => state.queue.push_back(ChatChunk::Error(err)),
    }
}

/// Process complete (`\n`-terminated) lines in the buffer.
/// With `stop_early`, stop once a chunk is queued (the next
/// `step` resumes draining); at EOF callers pass `false` so no
/// buffered event is stranded once `ended` is set.
fn drain_complete_lines(state: &mut StreamState, stop_early: bool) {
    while let Some(pos) = state.buffer.iter().position(|b| *b == b'\n') {
        let line: Vec<u8> = state.buffer.drain(..=pos).collect();
        handle_line(state, &line[..line.len() - 1]);
        if stop_early && (!state.queue.is_empty() || state.saw_done) {
            break;
        }
    }
}

async fn step(state: &mut StreamState) -> Option<ChatChunk> {
    // Complete lines may already be buffered after the previous chunk
    // stopped early. Drain them before waiting for more network input.
    drain_complete_lines(state, true);
    while state.queue.is_empty() && !state.ended {
        match state.bytes.next().await {
            Some(Ok(chunk)) => {
                state.buffer.extend_from_slice(&chunk);
                drain_complete_lines(state, true);
            }
            Some(Err(err)) => {
                state.ended = true;
                flush_finish(state);
                state
                    .queue
                    .push_back(ChatChunk::Error(ProviderError::StreamInterrupted(
                        err.to_string(),
                    )));
            }
            None => {
                state.ended = true;
                // A final event may lack a trailing newline (or the
                // buffer may start with a blank separator line), so
                // drain line-by-line instead of treating the whole
                // remainder as one event.
                drain_complete_lines(state, false);
                if !state.buffer.is_empty() && !state.saw_done {
                    let leftover = std::mem::take(&mut state.buffer);
                    let text = String::from_utf8_lossy(&leftover).into_owned();
                    handle_line(state, text.trim_end().as_bytes());
                }
                if !state.saw_done {
                    flush_finish(state);
                    state
                        .queue
                        .push_back(ChatChunk::Error(ProviderError::StreamInterrupted(
                            "stream ended before [DONE]".to_string(),
                        )));
                }
            }
        }
    }
    state.queue.pop_front()
}

fn stream_from_response(response: Response) -> ChatStream {
    let initial = StreamState {
        bytes: Box::pin(response.bytes_stream()),
        buffer: Vec::new(),
        queue: VecDeque::new(),
        pending_finish: None,
        pending_usage: None,
        saw_done: false,
        ended: false,
    };
    Box::pin(unfold(initial, |mut state| async move {
        step(&mut state).await.map(|item| (item, state))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn complete_buffered_sse_lines_do_not_wait_for_another_chunk() {
        let bytes: BytesStream = Box::pin(futures_util::stream::pending());
        let mut state = StreamState {
            bytes,
            buffer: b"data: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"world\"}}]}\n\n".to_vec(),
            queue: VecDeque::new(),
            pending_finish: None,
            pending_usage: None,
            saw_done: false,
            ended: false,
        };
        let first = tokio::time::timeout(Duration::from_millis(100), step(&mut state))
            .await
            .expect("buffered first event must not wait for network")
            .expect("first event");
        assert!(matches!(first, ChatChunk::Text(text) if text == "hello"));
        let second = tokio::time::timeout(Duration::from_millis(100), step(&mut state))
            .await
            .expect("buffered second event must not wait for network")
            .expect("second event");
        assert!(matches!(second, ChatChunk::Text(text) if text == "world"));
    }
}
