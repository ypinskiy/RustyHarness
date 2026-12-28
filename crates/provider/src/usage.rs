//! Token usage from stream-finish chunks (PLAN §3.24, §4.7).
//!
//! `Usage` is what a provider reports; [`TurnTokenRecord`] is the
//! per-turn record persisted with the transcript. `estimated`
//! distinguishes provider-reported usage from the `chars / 4`
//! fallback (compaction, Phase 9.5).

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: Option<u32>,
}

impl Usage {
    /// Total tokens, computed as prompt + completion when the
    /// provider did not report one.
    #[must_use]
    pub fn total(&self) -> u32 {
        self.total_tokens
            .unwrap_or(self.prompt_tokens + self.completion_tokens)
    }

    /// Parse a `usage` object. Returns `None` when the object is
    /// absent or lacks both token counts (not a usage chunk).
    #[must_use]
    pub fn from_json(value: &Value) -> Option<Self> {
        let prompt = value.get("prompt_tokens")?.as_u64()?;
        let completion = value.get("completion_tokens")?.as_u64()?;
        Some(Self {
            prompt_tokens: u32::try_from(prompt).ok()?,
            completion_tokens: u32::try_from(completion).ok()?,
            total_tokens: value
                .get("total_tokens")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok()),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnTokenRecord {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
    /// True when estimated (`chars / 4`) rather than provider-reported.
    pub estimated: bool,
}

impl TurnTokenRecord {
    #[must_use]
    pub fn from_usage(usage: &Usage) -> Self {
        Self {
            prompt_tokens: usage.prompt_tokens,
            completion_tokens: usage.completion_tokens,
            total_tokens: usage.total(),
            estimated: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_usage_and_computes_missing_total() {
        let usage =
            Usage::from_json(&json!({"prompt_tokens": 36, "completion_tokens": 11})).unwrap();
        assert_eq!(usage.total(), 47);
    }

    #[test]
    fn prefers_reported_total() {
        let usage = Usage::from_json(
            &json!({"prompt_tokens": 1, "completion_tokens": 2, "total_tokens": 99}),
        )
        .unwrap();
        assert_eq!(usage.total(), 99);
    }

    #[test]
    fn non_usage_object_returns_none() {
        assert!(Usage::from_json(&json!({"timings": {}})).is_none());
        assert!(Usage::from_json(&json!({"prompt_tokens": 5})).is_none());
    }

    #[test]
    fn turn_record_from_usage_is_not_estimated() {
        let record = TurnTokenRecord::from_usage(&Usage {
            prompt_tokens: 36,
            completion_tokens: 11,
            total_tokens: Some(47),
        });
        assert_eq!(record.total_tokens, 47);
        assert!(!record.estimated);
    }
}
