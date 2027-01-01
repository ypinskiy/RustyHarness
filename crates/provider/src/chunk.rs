//! Streaming chunks yielded by [`crate::ChatProvider::chat_stream`].
//!
//! The stream carries deltas (text, reasoning, tool-call fragments);
//! [`ChatChunk::Finish`] terminates a successful stream and carries
//! provider `usage` when the server reported it (merged across the
//! finish/usage chunk pair — see `sse.rs`). Errors mid-stream are
//! chunks, not stream termination, so partial text is preserved.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{ProviderError, usage::Usage};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishReason {
    Stop,
    Length,
    ToolCalls,
    ContentFilter,
    /// A finish reason this client does not model (kept verbatim).
    Other(String),
}

impl FinishReason {
    #[must_use]
    pub fn from_wire(value: &str) -> Self {
        match value {
            "stop" => Self::Stop,
            "length" => Self::Length,
            "tool_calls" => Self::ToolCalls,
            "content_filter" => Self::ContentFilter,
            other => Self::Other(other.to_string()),
        }
    }
}

/// One fragment of a streamed tool call. Fragments are reassembled
/// by `index` with [`ToolCallAccumulator`]: `id`/`name` arrive on
/// the first fragment, `arguments` across one or more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCallDelta {
    pub index: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Fragment of the JSON arguments string (may be empty).
    pub arguments_fragment: String,
}

#[derive(Debug)]
pub enum ChatChunk {
    Text(String),
    Reasoning(String),
    ToolCallDelta(ToolCallDelta),
    /// Terminal chunk of a successful stream.
    Finish {
        reason: FinishReason,
        usage: Option<Usage>,
    },
    /// Mid-stream failure. Malformed chunks are non-fatal: the
    /// stream continues with the next event. A disconnect error
    /// is terminal — no further chunks follow it.
    Error(ProviderError),
}

impl ChatChunk {
    #[must_use]
    pub fn is_terminal(&self) -> bool {
        matches!(self, Self::Finish { .. })
    }
}

/// Reassemble streamed [`ToolCallDelta`]s into complete calls.
///
/// Feed deltas in arrival order; [`finish`](Self::finish) returns
/// the calls in `index` order. Deltas for the same `index` append
/// their argument fragments.
#[derive(Debug, Default)]
pub struct ToolCallAccumulator {
    partial: BTreeMap<usize, Partial>,
}

#[derive(Debug, Default)]
struct Partial {
    id: Option<String>,
    name: Option<String>,
    arguments: String,
}

impl ToolCallAccumulator {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, delta: ToolCallDelta) {
        let entry = self.partial.entry(delta.index).or_default();
        if let Some(id) = delta.id {
            entry.id = Some(id);
        }
        if let Some(name) = delta.name {
            entry.name = Some(name);
        }
        entry.arguments.push_str(&delta.arguments_fragment);
    }

    /// Consume the accumulator, returning complete calls in index
    /// order. Incomplete calls are an error rather than being silently
    /// discarded; executing only a subset could change the model's intent.
    ///
    /// # Errors
    ///
    /// Returns a description when any call is missing an ID or name.
    pub fn finish(self) -> std::result::Result<Vec<crate::types::ToolCall>, String> {
        let mut calls = Vec::with_capacity(self.partial.len());
        for (index, partial) in self.partial {
            let id = match partial.id {
                Some(id) if !id.trim().is_empty() => id,
                _ => {
                    return Err(format!("incomplete tool call at index {index}: missing id"));
                }
            };
            let name = match partial.name {
                Some(name) if !name.trim().is_empty() => name,
                _ => {
                    return Err(format!(
                        "incomplete tool call at index {index}: missing name"
                    ));
                }
            };
            calls.push(crate::types::ToolCall {
                id,
                name,
                arguments: partial.arguments,
            });
        }
        Ok(calls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finish_reason_maps_wire_values() {
        assert_eq!(FinishReason::from_wire("stop"), FinishReason::Stop);
        assert_eq!(
            FinishReason::from_wire("tool_calls"),
            FinishReason::ToolCalls
        );
        assert_eq!(
            FinishReason::from_wire("weird"),
            FinishReason::Other("weird".to_string())
        );
    }

    #[test]
    fn accumulator_reassembles_fragmented_arguments_by_index() {
        let mut acc = ToolCallAccumulator::new();
        // Second call's first fragment arrives before the first call's second.
        acc.push(ToolCallDelta {
            index: 0,
            id: Some("call_1".into()),
            name: Some("get_weather".into()),
            arguments_fragment: r#"{"city":"Pa"#.into(),
        });
        acc.push(ToolCallDelta {
            index: 1,
            id: Some("call_2".into()),
            name: Some("get_time".into()),
            arguments_fragment: r#"{"zone":"UTC"}"#.into(),
        });
        acc.push(ToolCallDelta {
            index: 0,
            id: None,
            name: None,
            arguments_fragment: r#"ris"}"#.into(),
        });
        let calls = acc.finish().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].name, "get_weather");
        assert_eq!(calls[0].arguments, r#"{"city":"Paris"}"#);
        assert_eq!(calls[1].name, "get_time");
    }

    #[test]
    fn accumulator_rejects_nameless_parts() {
        let mut acc = ToolCallAccumulator::new();
        acc.push(ToolCallDelta {
            index: 0,
            id: None,
            name: None,
            arguments_fragment: "{}".into(),
        });
        assert!(acc.finish().is_err());
    }
}
