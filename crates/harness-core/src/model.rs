//! Message/block model (PLAN §5.3). Block-based messages are what
//! make thinking/tool cards, resume, and export fall out naturally.
//!
//! Timed blocks (`text`, `thinking`, `tool_call`) carry
//! `started_at` / `finished_at` (UTC, RFC 3339) and `duration_ms`
//! stamped by the backend (ADR 0007). `tool_result` blocks are the
//! `role: "tool"` messages the model sees.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageRole {
    User,
    Assistant,
    Tool,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolCallStatus {
    Pending,
    Running,
    Succeeded,
    Failed,
    Denied,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Block {
    Text {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        started_at: Option<DateTime<Utc>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        finished_at: Option<DateTime<Utc>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
    },
    Thinking {
        text: String,
        #[serde(default)]
        collapsed: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        started_at: Option<DateTime<Utc>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        finished_at: Option<DateTime<Utc>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
    },
    ToolCall {
        /// Provider-assigned call id, matching the `ToolResult`.
        id: String,
        tool: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tool_version: Option<String>,
        args: Value,
        status: ToolCallStatus,
        /// True when the result was redacted by secret detection
        /// (PLAN §3.29, detection lands in Phase 8).
        #[serde(default)]
        redacted: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        result: Option<String>,
        #[serde(default)]
        collapsed: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        started_at: Option<DateTime<Utc>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        finished_at: Option<DateTime<Utc>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
    },
    ToolResult {
        tool_call_id: String,
        tool: String,
        content: String,
        #[serde(default)]
        is_error: bool,
        /// True when the content was redacted by secret detection.
        #[serde(default)]
        redacted: bool,
        /// Optional structured state persisted with the result. Stateful
        /// tools use this to reconstruct their state on the active branch.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        details: Option<Value>,
    },
    /// A compaction summary inserted in place of archived turns
    /// (PLAN §5.3, Phase 9.5). The removed turns live in the
    /// session's `archived_messages`.
    Compaction {
        text: String,
        compacted_turn_count: usize,
        kept_turn_count: usize,
        model: String,
        tokens_before: usize,
        tokens_after: usize,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        started_at: Option<DateTime<Utc>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        finished_at: Option<DateTime<Utc>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
    },
}

impl Block {
    #[must_use]
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text {
            text: text.into(),
            started_at: None,
            finished_at: None,
            duration_ms: None,
        }
    }

    /// Stamp timing onto a timed block (success, failure, or
    /// cancellation — all three get durations, ADR 0007).
    pub fn stamp_timing(
        &mut self,
        started_at: DateTime<Utc>,
        finished_at: DateTime<Utc>,
        duration_ms: u64,
    ) {
        match self {
            Self::Text {
                started_at: s,
                finished_at: f,
                duration_ms: d,
                ..
            }
            | Self::Thinking {
                started_at: s,
                finished_at: f,
                duration_ms: d,
                ..
            }
            | Self::ToolCall {
                started_at: s,
                finished_at: f,
                duration_ms: d,
                ..
            }
            | Self::Compaction {
                started_at: s,
                finished_at: f,
                duration_ms: d,
                ..
            } => {
                *s = Some(started_at);
                *f = Some(finished_at);
                *d = Some(duration_ms);
            }
            Self::ToolResult { .. } => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    pub id: String,
    pub role: MessageRole,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub steered: bool,
    /// Harness-generated messages (for example, the verification
    /// follow-up) stay in provider history but are not user turns in UI.
    #[serde(default)]
    pub internal: bool,
    pub blocks: Vec<Block>,
}

impl Message {
    #[must_use]
    pub fn new(role: MessageRole, blocks: Vec<Block>) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            role,
            created_at: Utc::now(),
            steered: false,
            internal: false,
            blocks,
        }
    }

    /// Construct a harness-generated user-role instruction that must
    /// not be counted as a user turn by transcript views.
    #[must_use]
    pub fn internal_user_text(text: impl Into<String>) -> Self {
        let mut message = Self::user_text(text);
        message.internal = true;
        message
    }

    /// Assistant message with a single text block (tests/fixtures).
    #[must_use]
    pub fn assistant_text(text: impl Into<String>) -> Self {
        Self::new(
            MessageRole::Assistant,
            vec![Block::Text {
                text: text.into(),
                started_at: None,
                finished_at: None,
                duration_ms: None,
            }],
        )
    }

    pub fn user_text(text: impl Into<String>) -> Self {
        Self::new(MessageRole::User, vec![Block::text(text)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn message_round_trips_with_all_block_types() {
        let message = Message::new(
            MessageRole::Assistant,
            vec![
                Block::Thinking {
                    text: "let me think".into(),
                    collapsed: true,
                    started_at: Some("2026-01-01T00:00:00Z".parse().unwrap()),
                    finished_at: Some("2026-01-01T00:00:01Z".parse().unwrap()),
                    duration_ms: Some(1000),
                },
                Block::Text {
                    text: "hello".into(),
                    started_at: None,
                    finished_at: None,
                    duration_ms: None,
                },
                Block::ToolCall {
                    id: "call_1".into(),
                    tool: "read".into(),
                    tool_version: Some("1.0.0".into()),
                    args: serde_json::json!({ "path": "a.txt" }),
                    status: ToolCallStatus::Succeeded,
                    redacted: false,
                    result: Some("contents".into()),
                    collapsed: false,
                    started_at: None,
                    finished_at: None,
                    duration_ms: Some(42),
                },
                Block::ToolResult {
                    tool_call_id: "call_1".into(),
                    tool: "read".into(),
                    content: "contents".into(),
                    is_error: false,
                    redacted: false,
                    details: None,
                },
            ],
        );
        let json = serde_json::to_string(&message).unwrap();
        let back: Message = serde_json::from_str(&json).unwrap();
        assert_eq!(message, back);
        assert_eq!(message.id, back.id);
        // Block type tags are the wire format Phase 5/6 relies on.
        assert!(json.contains(r#""type":"thinking""#));
        assert!(json.contains(r#""type":"tool_call""#));
        assert!(json.contains(r#""type":"tool_result""#));
    }

    #[test]
    fn stamp_timing_sets_all_fields() {
        let mut block = Block::text("hi");
        block.stamp_timing(
            "2026-01-01T00:00:00Z".parse().unwrap(),
            "2026-01-01T00:00:01Z".parse().unwrap(),
            1000,
        );
        let Block::Text {
            started_at,
            finished_at,
            duration_ms,
            ..
        } = block
        else {
            panic!("expected text block");
        };
        assert_eq!(
            started_at.unwrap().to_rfc3339(),
            "2026-01-01T00:00:00+00:00"
        );
        assert_eq!(
            finished_at.unwrap().to_rfc3339(),
            "2026-01-01T00:00:01+00:00"
        );
        assert_eq!(duration_ms, Some(1000));
    }
}
