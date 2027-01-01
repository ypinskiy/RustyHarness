//! Compaction engine (PLAN §3.14, ADR 0006).
//!
//! The versioned prompt lives here, ported from
//! `docs/compaction-prompt-v1.md`. A summary is validated
//! (non-empty, within the token cap, contains the current-state
//! section) before any history is replaced; planning never
//! archives a compaction block itself.

use crate::model::{Block, Message};

/// Prompt version stamped on compaction blocks (ADR 0006).
pub const PROMPT_VERSION: &str = "compaction-prompt/v1";

/// Conservative context-window default when nothing better is
/// known (ADR 0006).
pub const DEFAULT_CONTEXT_WINDOW: usize = 32768;

/// Preserve-section toggles (PLAN §5.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct PreserveToggles {
    pub open_tasks: bool,
    pub files_changed: bool,
    pub decisions: bool,
    pub errors: bool,
    pub pending_tool_results: bool,
}

impl Default for PreserveToggles {
    fn default() -> Self {
        Self {
            open_tasks: true,
            files_changed: true,
            decisions: true,
            errors: true,
            pending_tool_results: true,
        }
    }
}

/// Build the v1 compaction prompt from the toggles, the number
/// of turns being compacted, and the serialized transcript.
#[must_use]
pub fn build_prompt(toggles: PreserveToggles, turn_count: usize, transcript: &str) -> String {
    let mut prompt = String::from(
        "You are compacting an AI coding-assistant session so it can\n\
         continue without losing important context. Summarize the\n\
         conversation below. Preserve ONLY the information that helps\n\
         the assistant continue correctly. Do not invent facts.\n\n",
    );
    if toggles.open_tasks {
        prompt.push_str(
            "## Open tasks\n\
             List unfinished work, in priority order, with enough detail\n\
             that the assistant can resume without re-reading history.\n\n",
        );
    }
    if toggles.files_changed {
        prompt.push_str(
            "## Files changed\n\
             List files that were created, modified, or deleted, and what\n\
             changed in each.\n\n",
        );
    }
    if toggles.decisions {
        prompt.push_str(
            "## Decisions\n\
             Record key decisions (approach, library, naming, trade-offs)\n\
             and why they were made.\n\n",
        );
    }
    if toggles.errors {
        prompt.push_str(
            "## Errors and failed attempts\n\
             Record errors, failed tool calls, and what was learned —\n\
             especially anything that must NOT be retried the same way.\n\n",
        );
    }
    if toggles.pending_tool_results {
        prompt.push_str(
            "## Pending tool results\n\
             Note any tool results that were returned but not yet acted on.\n\n",
        );
    }
    prompt.push_str(
        "## Current state\n\
         One short paragraph: where the work stands right now.\n\n\
         Rules:\n\
         - Be concise. The summary replaces ",
    );
    prompt.push_str(&turn_count.to_string());
    prompt.push_str(
        " turns.\n\
         - Keep identifiers, file paths, and command strings exact.\n\
         - Do not include secrets, API keys, or credentials.\n\
         - Do not continue the conversation or ask questions.\n\n\
         Conversation to compact:\n",
    );
    prompt.push_str(transcript);
    prompt
}

/// Validate a summary before any history is replaced: non-empty,
/// within `max_summary_tokens` (chars/4 estimate), and contains
/// the `## Current state` section.
///
/// # Errors
///
/// Returns a description of why the summary was rejected.
pub fn validate_summary(text: &str, max_summary_tokens: u32) -> Result<(), String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("summary is empty".to_string());
    }
    if !trimmed.contains("## Current state") {
        return Err("summary is missing the '## Current state' section".to_string());
    }
    let estimated = text.len().div_ceil(4);
    if u32::try_from(estimated).unwrap_or(u32::MAX) > max_summary_tokens {
        return Err(format!(
            "summary estimates {estimated} tokens, over the {max_summary_tokens} cap"
        ));
    }
    Ok(())
}

/// Resolve the effective context window. An explicit user/model
/// override wins over a probed value; otherwise use the probe or the
/// conservative default. `0` means no override.
#[must_use]
pub fn resolve_window(probed: Option<u32>, user_override: u32) -> usize {
    if user_override > 0 {
        return usize::try_from(user_override).unwrap_or(usize::MAX);
    }
    probed
        .and_then(|window| usize::try_from(window).ok())
        .unwrap_or(DEFAULT_CONTEXT_WINDOW)
}

/// A compaction plan: turns to archive and turns to keep
/// verbatim, plus any leading compaction block to preserve.
#[derive(Debug, PartialEq)]
pub struct CompactionPlan {
    pub archive: Vec<Message>,
    pub keep: Vec<Message>,
    /// A previous compaction block, kept as the first message
    /// so it is never re-compacted.
    pub previous_block: Option<Message>,
}

/// Plan compaction: archive all but the last `keep_last_turns`
/// user turns. Returns `None` when there is nothing to compact
/// or when only the last N turns exist. A leading compaction
/// block is excluded from the archive.
#[must_use]
pub fn plan_compaction(history: &[Message], keep_last_turns: usize) -> Option<CompactionPlan> {
    let keep_last_turns = keep_last_turns.max(1);
    let mut start = 0usize;
    let mut previous_block = None;
    if history.first().is_some_and(|first| {
        first
            .blocks
            .iter()
            .any(|block| matches!(block, Block::Compaction { .. }))
    }) {
        previous_block = Some(history[0].clone());
        start = 1;
    }
    let rest = &history[start..];
    let user_positions: Vec<usize> = rest
        .iter()
        .enumerate()
        .filter(|(_, message)| message.role == crate::model::MessageRole::User)
        .map(|(index, _)| index)
        .collect();
    if user_positions.len() <= keep_last_turns {
        return None;
    }
    let split = user_positions[user_positions.len() - keep_last_turns];
    Some(CompactionPlan {
        archive: rest[..split].to_vec(),
        keep: rest[split..].to_vec(),
        previous_block,
    })
}

/// Number of user turns after the last compaction block in
/// `history` — the loop guard requiring at least
/// `keep_last_turns` new turns since the last compaction.
#[must_use]
pub fn turns_since_compaction(history: &[Message]) -> usize {
    let mut after = history;
    for (index, message) in history.iter().enumerate() {
        if message
            .blocks
            .iter()
            .any(|block| matches!(block, Block::Compaction { .. }))
        {
            after = &history[index + 1..];
        }
    }
    after
        .iter()
        .filter(|message| message.role == crate::model::MessageRole::User)
        .count()
}

/// Serialize messages into a plain transcript for the prompt.
#[must_use]
pub fn serialize_transcript(messages: &[Message]) -> String {
    let mut out = String::new();
    for message in messages {
        for block in &message.blocks {
            match block {
                Block::Text { text, .. } => {
                    let _ = std::fmt::Write::write_fmt(
                        &mut out,
                        format_args!("[{}] {text}\n", role_label(message.role)),
                    );
                }
                Block::ToolCall {
                    tool, args, status, ..
                } => {
                    let _ = std::fmt::Write::write_fmt(
                        &mut out,
                        format_args!("[tool {tool} {status:?}] {args}\n"),
                    );
                }
                Block::ToolResult { content, .. } => {
                    let _ = std::fmt::Write::write_fmt(
                        &mut out,
                        format_args!("[tool result] {content}\n"),
                    );
                }
                Block::Thinking { .. } | Block::Compaction { .. } => {}
            }
        }
    }
    out
}

fn role_label(role: crate::model::MessageRole) -> &'static str {
    match role {
        crate::model::MessageRole::User => "user",
        crate::model::MessageRole::Assistant => "assistant",
        crate::model::MessageRole::System => "system",
        crate::model::MessageRole::Tool => "tool",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_includes_enabled_sections_only() {
        let toggles = PreserveToggles {
            open_tasks: true,
            files_changed: false,
            decisions: true,
            errors: false,
            pending_tool_results: false,
        };
        let prompt = build_prompt(toggles, 3, "TRANSCRIPT");
        assert!(prompt.contains("## Open tasks"));
        assert!(prompt.contains("## Decisions"));
        assert!(!prompt.contains("## Files changed"));
        assert!(!prompt.contains("## Errors and failed attempts"));
        assert!(prompt.contains("## Current state"));
        assert!(prompt.contains("replaces 3 turns"));
        assert!(prompt.ends_with("TRANSCRIPT"));
    }

    #[test]
    fn prompt_with_all_toggles_off_keeps_current_state_only() {
        let toggles = PreserveToggles {
            open_tasks: false,
            files_changed: false,
            decisions: false,
            errors: false,
            pending_tool_results: false,
        };
        let prompt = build_prompt(toggles, 1, "");
        assert!(prompt.contains("## Current state"));
        assert!(!prompt.contains("## Open tasks"));
    }

    #[test]
    fn validation_rejects_empty_over_cap_and_missing_state() {
        assert!(validate_summary("   ", 100).is_err());
        assert!(validate_summary("no sections here", 100).is_err());
        assert!(validate_summary("## Current state\nx", 1).is_err());
        assert!(validate_summary("## Current state\nWhere we stand.", 100).is_ok());
    }

    #[test]
    fn window_resolution_prefers_probed_then_override_then_default() {
        assert_eq!(resolve_window(Some(128_000), 0), 128_000);
        assert_eq!(resolve_window(Some(128_000), 4_096), 4_096);
        assert_eq!(resolve_window(Some(128_000), 256_000), 256_000);
        assert_eq!(resolve_window(None, 0), DEFAULT_CONTEXT_WINDOW);
        assert_eq!(resolve_window(None, 8_192), 8_192);
    }

    #[test]
    fn plan_archives_all_but_last_n_user_turns() {
        let history: Vec<Message> = (0..6)
            .flat_map(|i| {
                [
                    Message::user_text(format!("user {i}")),
                    Message::assistant_text(format!("reply {i}")),
                ]
            })
            .collect();
        let plan = plan_compaction(&history, 2).unwrap();
        assert_eq!(plan.archive.len(), 8);
        assert_eq!(plan.keep.len(), 4);
        assert!(plan.previous_block.is_none());
    }

    #[test]
    fn zero_keep_is_clamped_to_one() {
        let history = vec![
            Message::user_text("one"),
            Message::assistant_text("first"),
            Message::user_text("two"),
            Message::assistant_text("second"),
        ];
        let plan = plan_compaction(&history, 0).expect("zero must not panic");
        assert_eq!(
            plan.keep
                .iter()
                .filter(|message| message.role == crate::model::MessageRole::User)
                .count(),
            1
        );
    }

    #[test]
    fn plan_is_none_when_only_last_n_turns_exist() {
        let history = vec![
            Message::user_text("one"),
            Message::assistant_text("reply"),
            Message::user_text("two"),
            Message::assistant_text("reply"),
        ];
        assert!(plan_compaction(&history, 2).is_none());
    }

    #[test]
    fn plan_never_archives_previous_compaction_block() {
        let mut history = vec![Message::new(
            crate::model::MessageRole::Assistant,
            vec![Block::Compaction {
                text: "earlier summary".to_string(),
                compacted_turn_count: 2,
                kept_turn_count: 2,
                model: "m".to_string(),
                tokens_before: 100,
                tokens_after: 40,
                started_at: None,
                finished_at: None,
                duration_ms: None,
            }],
        )];
        for i in 0..4 {
            history.push(Message::user_text(format!("u{i}")));
            history.push(Message::assistant_text(format!("a{i}")));
        }
        let plan = plan_compaction(&history, 1).unwrap();
        assert!(plan.previous_block.is_some());
        assert_eq!(plan.archive.len(), 6);
        assert_eq!(plan.keep.len(), 2);
        assert_eq!(turns_since_compaction(&history), 4);
    }

    #[test]
    fn turns_since_compaction_without_block_counts_all() {
        let history = vec![Message::user_text("a"), Message::assistant_text("b")];
        assert_eq!(turns_since_compaction(&history), 1);
    }
}
