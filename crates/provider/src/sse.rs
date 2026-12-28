//! SSE chunk parsing. Pure functions over one `data:` payload so
//! the parser can be unit-tested against the Phase 0 fixtures
//! without a server.
//!
//! Handles both reasoning shapes observed in the wild:
//! `delta.reasoning_content` (OpenAI-style) and `delta.reasoning`
//! (Ollama, fixture `02-reasoning.sse`), plus fragmented
//! `delta.tool_calls` reassembly data (the accumulator lives in
//! [`crate::chunk`]).

use serde_json::Value;

use crate::{
    ProviderError,
    chunk::{FinishReason, ToolCallDelta},
    usage::Usage,
};

/// One parsed piece of a chat-completion chunk. [`ParsedEvent::Finish`]
/// and [`ParsedEvent::Usage`] are merged into a single
/// [`crate::ChatChunk::Finish`] by the stream driver — servers send
/// the usage chunk *after* the finish chunk (Ollama fixture 01).
#[derive(Debug, PartialEq)]
pub(crate) enum ParsedEvent {
    Text(String),
    Reasoning(String),
    ToolCallDelta(ToolCallDelta),
    Finish(FinishReason),
    Usage(Usage),
}

#[must_use]
pub(crate) fn is_done(data: &str) -> bool {
    data.trim() == "[DONE]"
}

fn non_empty_str(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// Parse one `data:` payload (without the `data:` prefix).
///
/// # Errors
///
/// Returns [`ProviderError::MalformedChunk`] when the payload is
/// not valid JSON. The stream driver turns that into an
/// [`crate::ChatChunk::Error`] chunk and continues with the next
/// event — one bad chunk must not kill a stream.
pub(crate) fn parse_data_payload(data: &str) -> Result<Vec<ParsedEvent>, ProviderError> {
    let value: Value = serde_json::from_str(data)
        .map_err(|e| ProviderError::MalformedChunk(format!("{e} (payload: {data:.80})")))?;

    let mut events = Vec::new();
    if let Some(usage) = value.get("usage").and_then(Usage::from_json) {
        events.push(ParsedEvent::Usage(usage));
    }
    let Some(choices) = value.get("choices").and_then(Value::as_array) else {
        return Ok(events);
    };
    for choice in choices {
        let Some(delta) = choice.get("delta") else {
            continue;
        };
        if let Some(text) = non_empty_str(delta.get("content")) {
            events.push(ParsedEvent::Text(text));
        }
        if let Some(reasoning) = non_empty_str(delta.get("reasoning_content"))
            .or_else(|| non_empty_str(delta.get("reasoning")))
        {
            events.push(ParsedEvent::Reasoning(reasoning));
        }
        if let Some(tool_calls) = delta.get("tool_calls").and_then(Value::as_array) {
            for tc in tool_calls {
                events.push(ParsedEvent::ToolCallDelta(ToolCallDelta {
                    index: tc
                        .get("index")
                        .and_then(Value::as_u64)
                        .and_then(|n| usize::try_from(n).ok())
                        .unwrap_or(0),
                    id: tc.get("id").and_then(Value::as_str).map(str::to_string),
                    name: tc
                        .get("function")
                        .and_then(|f| f.get("name"))
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    arguments_fragment: tc
                        .get("function")
                        .and_then(|f| f.get("arguments"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                }));
            }
        }
        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
            events.push(ParsedEvent::Finish(FinishReason::from_wire(reason)));
        }
    }
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_text_delta() {
        let events = parse_data_payload(
            r#"{"choices":[{"index":0,"delta":{"content":"Hello"},"finish_reason":null}]}"#,
        )
        .unwrap();
        assert_eq!(events, vec![ParsedEvent::Text("Hello".into())]);
    }

    #[test]
    fn parses_reasoning_content_shape() {
        let events = parse_data_payload(
            r#"{"choices":[{"index":0,"delta":{"reasoning_content":"thinking…"}}]}"#,
        )
        .unwrap();
        assert_eq!(events, vec![ParsedEvent::Reasoning("thinking…".into())]);
    }

    #[test]
    fn parses_ollama_reasoning_shape_and_skips_empty_content() {
        // Fixture 02 shape: content:"" alongside reasoning.
        let events = parse_data_payload(
            r#"{"choices":[{"index":0,"delta":{"content":"","reasoning":"\nFirst"},"finish_reason":null}]}"#,
        )
        .unwrap();
        assert_eq!(events, vec![ParsedEvent::Reasoning("\nFirst".into())]);
    }

    #[test]
    fn parses_tool_call_fragment() {
        let events = parse_data_payload(
            r#"{"choices":[{"index":0,"delta":{"tool_calls":[{"id":"call_1","index":0,"type":"function","function":{"name":"get_weather","arguments":"{\"city\":"}}]},"finish_reason":null}]}"#,
        )
        .unwrap();
        assert_eq!(
            events,
            vec![ParsedEvent::ToolCallDelta(ToolCallDelta {
                index: 0,
                id: Some("call_1".into()),
                name: Some("get_weather".into()),
                arguments_fragment: r#"{"city":"#.into(),
            })]
        );
    }

    #[test]
    fn parses_finish_and_usage_chunks() {
        let finish = parse_data_payload(
            r#"{"choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]}"#,
        )
        .unwrap();
        assert_eq!(finish, vec![ParsedEvent::Finish(FinishReason::ToolCalls)]);

        let usage = parse_data_payload(
            r#"{"choices":[],"usage":{"prompt_tokens":36,"completion_tokens":11,"total_tokens":47},"timings":{}}"#,
        )
        .unwrap();
        assert_eq!(
            usage,
            vec![ParsedEvent::Usage(Usage {
                prompt_tokens: 36,
                completion_tokens: 11,
                total_tokens: Some(47),
            })]
        );
    }

    #[test]
    fn malformed_json_is_an_error_not_a_panic() {
        assert!(matches!(
            parse_data_payload("{not json"),
            Err(ProviderError::MalformedChunk(_))
        ));
    }

    #[test]
    fn keepalive_chunks_yield_no_events() {
        assert_eq!(
            parse_data_payload(
                r#"{"choices":[{"index":0,"delta":{"role":"assistant"},"finish_reason":null}]}"#
            )
            .unwrap(),
            Vec::<ParsedEvent>::new()
        );
    }

    #[test]
    fn done_marker_detected() {
        assert!(is_done("[DONE]"));
        assert!(!is_done(r#"{"choices":[]}"#));
    }

    #[test]
    fn json_fixture_parses_like_real_ollama_output() {
        // Spot-check a real fixture line (first data line of 01).
        let fixture = include_str!("../tests/fixtures/01-plain-text.sse");
        let first = fixture.lines().find(|l| l.starts_with("data: ")).unwrap();
        let events = parse_data_payload(&first[6..]).unwrap();
        assert_eq!(events, vec![ParsedEvent::Text("Hello".into())]);
    }
}
