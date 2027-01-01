//! Session export (PLAN §5.3, §3.23/§3.24): Markdown, JSON,
//! and JSONL. Export is read-only — these take `&Session` and
//! return text; writing files is the caller's job.

use chrono::{DateTime, Utc};
use harness_core::{Block, MessageRole};

use crate::session::Session;

fn elapsed(duration_ms: Option<u64>) -> String {
    match duration_ms {
        Some(ms) if ms > 0 => format!("\n\n_({}.{}s)_\n", ms / 1000, (ms % 1000) / 100),
        _ => String::new(),
    }
}

fn timing_line(block: &Block) -> String {
    match block {
        Block::Text {
            started_at,
            finished_at,
            ..
        }
        | Block::Thinking {
            started_at,
            finished_at,
            ..
        }
        | Block::ToolCall {
            started_at,
            finished_at,
            ..
        }
        | Block::Compaction {
            started_at,
            finished_at,
            ..
        } => match (started_at, finished_at) {
            (Some(start), Some(end)) => format!(
                "\n\n_Started {start} — finished {end}_\n",
                start = start.to_rfc3339(),
                end = end.to_rfc3339()
            ),
            _ => String::new(),
        },
        Block::ToolResult { .. } => String::new(),
    }
}

fn duration_of(block: &Block) -> Option<u64> {
    match block {
        Block::Text { duration_ms, .. }
        | Block::Thinking { duration_ms, .. }
        | Block::ToolCall { duration_ms, .. }
        | Block::Compaction { duration_ms, .. } => *duration_ms,
        Block::ToolResult { .. } => None,
    }
}

#[allow(clippy::format_push_string)]
fn markdown_block(block: &Block, out: &mut String) {
    match block {
        Block::Text { text, .. } => {
            out.push_str(text);
            out.push_str(&elapsed(duration_of(block)));
        }
        Block::Thinking { text, .. } => {
            out.push_str(&format!(
                "<details>\n<summary>Thinking</summary>\n\n{text}\n</details>{}",
                elapsed(duration_of(block))
            ));
        }
        Block::ToolCall {
            tool,
            tool_version,
            args,
            status,
            result,
            duration_ms,
            ..
        } => {
            let version = tool_version
                .as_deref()
                .map_or_else(String::new, |v| format!(" ({v})"));
            out.push_str(&format!(
                "<details>\n<summary>{tool}{version} — {status:?}</summary>\n\n```json\n{args}\n```\n"
            ));
            if let Some(result) = result {
                out.push_str(&format!("\nResult:\n\n```\n{result}\n```\n"));
            }
            out.push_str(&format!(
                "</details>{}{}\n",
                elapsed(*duration_ms),
                timing_line(block)
            ));
        }
        Block::ToolResult {
            tool,
            content,
            is_error,
            ..
        } => {
            out.push_str(&format!(
                "> **tool result ({tool}{}):** {content}\n",
                if *is_error { "error" } else { "ok" }
            ));
        }
        Block::Compaction {
            text,
            compacted_turn_count,
            kept_turn_count,
            model,
            tokens_before,
            tokens_after,
            ..
        } => {
            out.push_str(&format!(
                "<details>\n<summary>Compaction — {compacted_turn_count} turns archived, \
                 {kept_turn_count} kept ({tokens_before} → {tokens_after} tokens, {model})</summary>\n\n\
                 {text}\n</details>{}\n",
                elapsed(duration_of(block))
            ));
        }
    }
}

/// Markdown export: header (workspace, provider/model,
/// timestamps, stats) then the transcript, with thinking,
/// tool calls, and compaction summaries as `<details>` and
/// elapsed times under each timed action.
#[must_use]
#[allow(clippy::format_push_string)]
pub fn export_markdown(session: &Session, workspace_name: &str) -> String {
    let mut out = String::new();
    out.push_str(&format!("# Session: {}\n\n", session.title));
    out.push_str(&format!("- Workspace: {workspace_name}\n"));
    if let Some(provider) = &session.provider_id {
        out.push_str(&format!("- Provider: {provider}\n"));
    }
    if let Some(model) = &session.model {
        out.push_str(&format!("- Model: {model}\n"));
    }
    out.push_str(&format!("- Created: {}\n", session.created_at.to_rfc3339()));
    out.push_str(&format!("- Updated: {}\n", session.updated_at.to_rfc3339()));
    out.push_str(&format!(
        "- Tokens: ↑ {} · ↓ {} · {} turns · active {} ms · idle {} ms\n\n",
        session.stats.prompt_tokens,
        session.stats.completion_tokens,
        session.stats.turn_count,
        session.stats.active_ms,
        session.stats.idle_ms
    ));
    for message in &session.messages {
        match message.role {
            MessageRole::User => out.push_str(&format!(
                "## User ({})\n\n",
                message.created_at.to_rfc3339()
            )),
            MessageRole::Assistant => out.push_str("## Assistant\n\n"),
            MessageRole::Tool => out.push_str("## Tool result\n\n"),
            MessageRole::System => out.push_str("## System\n\n"),
        }
        for block in &message.blocks {
            markdown_block(block, &mut out);
            out.push('\n');
        }
    }
    if !session.archived_messages.is_empty() {
        out.push_str("\n## Archived messages\n\n");
        for message in &session.archived_messages {
            match message.role {
                MessageRole::User => out.push_str(&format!(
                    "## Archived user ({})\n\n",
                    message.created_at.to_rfc3339()
                )),
                MessageRole::Assistant => out.push_str("## Archived assistant\n\n"),
                MessageRole::Tool => out.push_str("## Archived tool result\n\n"),
                MessageRole::System => out.push_str("## Archived system\n\n"),
            }
            for block in &message.blocks {
                markdown_block(block, &mut out);
                out.push('\n');
            }
        }
    }
    out
}

/// JSON export: the full session, structured — including
/// `archived_messages`, per-turn records, and block timing.
#[must_use]
pub fn export_json(session: &Session) -> String {
    serde_json::to_string_pretty(session).unwrap_or_default()
}

/// JSONL export: a session header line, then one line per
/// message (including archived messages under a distinct
/// `archived` flag so no transcript content is lost).
#[must_use]
pub fn export_jsonl(session: &Session) -> String {
    let mut lines = Vec::new();
    lines.push(
        serde_json::json!({
            "type": "session",
            "id": session.id,
            "workspace_id": session.workspace_id,
            "title": session.title,
            "provider_id": session.provider_id,
            "model": session.model,
            "created_at": session.created_at,
            "updated_at": session.updated_at,
            "schema_version": session.schema_version,
            "stats": session.stats,
        })
        .to_string(),
    );
    for (archived, message) in session
        .messages
        .iter()
        .map(|m| (false, m))
        .chain(session.archived_messages.iter().map(|m| (true, m)))
    {
        lines.push(
            serde_json::json!({
                "type": "message",
                "archived": archived,
                "message": message,
            })
            .to_string(),
        );
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// Render a timestamp for export headers (RFC 3339, UTC).
#[must_use]
pub fn format_timestamp(at: DateTime<Utc>) -> String {
    at.to_rfc3339()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Session;
    use harness_core::{Block, Message, MessageRole};
    use uuid::Uuid;

    fn fixture() -> Session {
        let mut session = Session::new(Uuid::new_v4());
        session.title = "Demo".to_string();
        session.provider_id = Some("lmstudio".to_string());
        session.model = Some("qwen".to_string());
        session
            .messages
            .push(Message::new(MessageRole::User, vec![Block::text("Hello")]));
        let mut thinking = Block::Thinking {
            text: "reasoning here".to_string(),
            collapsed: false,
            started_at: Some(DateTime::from_timestamp(1_700_000_000, 0).unwrap()),
            finished_at: Some(DateTime::from_timestamp(1_700_000_001, 0).unwrap()),
            duration_ms: Some(1000),
        };
        thinking.stamp_timing(
            chrono::DateTime::from_timestamp(1_700_000_000, 0).unwrap(),
            chrono::DateTime::from_timestamp(1_700_000_001, 0).unwrap(),
            1000,
        );
        session.messages.push(Message::new(
            MessageRole::Assistant,
            vec![
                thinking,
                Block::ToolCall {
                    id: "c1".to_string(),
                    tool: "read".to_string(),
                    tool_version: Some("1.0.0".to_string()),
                    args: serde_json::json!({ "path": "a.txt" }),
                    status: harness_core::ToolCallStatus::Succeeded,
                    redacted: false,
                    result: Some("contents".to_string()),
                    collapsed: false,
                    started_at: None,
                    finished_at: None,
                    duration_ms: Some(42),
                },
            ],
        ));
        session.archived_messages.push(Message::new(
            MessageRole::User,
            vec![Block::text("archived question")],
        ));
        session
    }

    #[test]
    fn markdown_uses_details_and_elapsed() {
        let md = export_markdown(&fixture(), "demo");
        assert!(md.starts_with("# Session: Demo"));
        assert!(md.contains("- Workspace: demo"));
        assert!(md.contains("<details>\n<summary>Thinking</summary>"));
        assert!(md.contains("read (1.0.0)"));
        assert!(md.contains("_(1.0s)_"), "thinking elapsed under block");
        assert!(md.contains("_(0.0s)_"), "tool elapsed present");
        assert!(md.contains("archived question"));
    }

    #[test]
    fn json_round_trips_the_session() {
        let session = fixture();
        let exported = export_json(&session);
        assert!(exported.contains("\"archived_messages\""));
        assert!(exported.contains("\"duration_ms\": 1000"));
        let parsed: Session = serde_json::from_str(&exported).unwrap();
        assert_eq!(parsed, session);
    }

    #[test]
    fn jsonl_has_header_then_one_message_per_line() {
        let exported = export_jsonl(&fixture());
        let lines: Vec<&str> = exported.lines().collect();
        assert_eq!(lines.len(), 4, "header + 2 messages + 1 archived");
        let header: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(header["type"], "session");
        let archived: serde_json::Value = serde_json::from_str(lines[3]).unwrap();
        assert_eq!(archived["archived"], true);
        assert_eq!(
            archived["message"]["blocks"][0]["text"],
            "archived question"
        );
    }
}
