//! The agent loop (PLAN §4.2): build context → stream → validate
//! args → approve → execute (read-only parallel, mutating
//! sequential) → diagnostics → append `role: "tool"` results →
//! repeat until stop or turn cap → verification gate → final
//! answer. Cancellation is checked between chunks and batches.
//!
//! The loop is deliberately agnostic about which tools exist:
//! it executes whatever the [`ToolRegistry`] holds, plus the
//! harness-internal `ask_user` and `todo` pseudo-tools. Path safety, seeding,
//! and the subprocess executor are Phase 3.5's job.

use std::{collections::HashSet, path::Path, time::Instant};

use chrono::Utc;
use futures_util::StreamExt;
use provider::{
    ChatChunk, ChatProvider, ChatRequest, FinishReason, ProviderError, ThinkingLevel,
    ThinkingStyle, ToolCall, ToolCallAccumulator, ToolDefinition,
};
use serde_json::{Value, json};
use tools::SideEffects;

use crate::{
    HarnessError, Result,
    approval::{ApprovalDecision, ApprovalRequest, Approver},
    cancellation::CancellationToken,
    hooks::{AskUserQuestion, CompactionAction, QuestionKind, VERIFICATION_FOLLOWUP},
    model::{Block, Message, MessageRole, ToolCallStatus},
    prompt::{PromptSources, attachment_block_text, build_system_prompt},
    tool::{ToolContext, ToolOutput, ToolRegistry},
};

pub const ASK_USER_TOOL: &str = "ask_user";

fn ask_user_definition() -> ToolDefinition {
    ToolDefinition {
        name: ASK_USER_TOOL.to_string(),
        description: "Ask the user a question and pause until they answer. Use when ambiguity would change the outcome; do not use for trivia you can resolve by reading files.".to_string(),
        parameters: json!({
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "question": { "type": "string" },
                "kind": { "type": "string", "enum": ["freeform", "multiple_choice"] },
                "options": { "type": "array", "items": { "type": "string" }, "minItems": 2, "maxItems": 4 }
            },
            "required": ["question", "kind"],
            "allOf": [{
                "if": { "properties": { "kind": { "const": "multiple_choice" } } },
                "then": { "required": ["options"] }
            }]
        }),
    }
}

fn validate_ask_user_args(args: &Value) -> std::result::Result<(), String> {
    let validator = jsonschema::validator_for(&ask_user_definition().parameters)
        .map_err(|error| format!("invalid ask_user schema: {error}"))?;
    if let Some(error) = validator.iter_errors(args).next() {
        return Err(format!("{}: {error}", error.instance_path));
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct Attachment {
    pub name: String,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct TurnInput {
    pub user_text: String,
    pub attachments: Vec<Attachment>,
    pub model: String,
    pub thinking: ThinkingLevel,
    pub thinking_style: ThinkingStyle,
    /// Effective model capabilities. Headless callers default to the
    /// previous permissive behavior; the desktop shell supplies probes.
    pub supports_tools: bool,
    pub supports_reasoning: bool,
    /// BPE estimator used for fallback context/compaction estimates.
    pub tokenizer: crate::tokenizer::TokenizerKind,
    /// Initial todo snapshot. `None` reconstructs it from `history`; the
    /// desktop shell supplies a snapshot including archived messages.
    pub todo_items: Option<Vec<crate::todo::TodoItem>>,
}

impl TurnInput {
    #[must_use]
    pub fn new(user_text: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            user_text: user_text.into(),
            attachments: Vec::new(),
            model: model.into(),
            thinking: ThinkingLevel::default(),
            thinking_style: ThinkingStyle::default(),
            supports_tools: true,
            supports_reasoning: true,
            tokenizer: crate::tokenizer::TokenizerKind::Char,
            todo_items: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LoopConfig {
    pub turn_cap: usize,
    /// Run secret detection over tool results (PLAN §3.29).
    pub secret_detection: bool,
    /// Tool names whose successful execution counts as
    /// verification for the §3.19 gate. Empty disables the gate.
    pub verification_tool_names: HashSet<String>,
}

impl Default for LoopConfig {
    fn default() -> Self {
        Self {
            turn_cap: 25,
            secret_detection: true,
            verification_tool_names: HashSet::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnStatus {
    Completed,
    Cancelled,
    Interrupted,
    TurnCapExceeded,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct TurnStats {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    /// True when tokens were estimated (`chars / 4`) because
    /// the provider reported no usage (PLAN §3.24).
    pub estimated: bool,
    /// Model used for this turn.
    pub model: String,
    pub active_ms: u64,
    pub idle_ms: u64,
    pub tool_calls: usize,
    pub mutations: usize,
    /// Whether a verification tool confirmed the turn's work
    /// (§3.19); false when the gate is disabled or unmet.
    pub verified: bool,
    /// Whether the verification gate was enabled for this turn.
    pub verification_enabled: bool,
}

#[derive(Debug, Clone)]
pub struct TurnOutcome {
    pub status: TurnStatus,
    pub verification: crate::hooks::VerificationStatus,
    pub stats: TurnStats,
    pub messages_added: usize,
}

/// Bundle of loop hooks (checkpoint, `ask_user`, steer, diagnostics,
/// compaction). See [`crate::hooks::Hooks`].
pub type LoopHooks = crate::hooks::Hooks;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingKind {
    Text,
    Thinking,
}

fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

struct PendingBlock {
    kind: PendingKind,
    text: String,
    started_at: chrono::DateTime<Utc>,
    started: Instant,
}

impl PendingBlock {
    fn new(kind: PendingKind) -> Self {
        Self {
            kind,
            text: String::new(),
            started_at: Utc::now(),
            started: Instant::now(),
        }
    }

    fn into_block(self) -> Block {
        let mut block = match self.kind {
            PendingKind::Text => Block::Text {
                text: self.text,
                started_at: None,
                finished_at: None,
                duration_ms: None,
            },
            PendingKind::Thinking => Block::Thinking {
                text: self.text,
                collapsed: false,
                started_at: None,
                finished_at: None,
                duration_ms: None,
            },
        };
        block.stamp_timing(self.started_at, Utc::now(), elapsed_ms(self.started));
        block
    }
}

fn parse_args(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap_or_else(|_| json!({ "_raw": raw }))
}

/// Parse arguments for execution. Display-only fallback values must
/// never be passed to a tool: malformed JSON is a protocol error.
fn parse_call_args(raw: &str) -> std::result::Result<Value, String> {
    serde_json::from_str(raw).map_err(|error| format!("invalid JSON arguments: {error}"))
}

fn args_for_display(raw: &str, secret_detection: bool) -> (Value, bool) {
    let args = parse_args(raw);
    let redacted = if secret_detection {
        crate::secrets::redact_json_secrets(&args)
    } else {
        args.clone()
    };
    let changed = redacted != args;
    (redacted, changed)
}

fn report_protocol_error(history: &mut Vec<Message>, hooks: &LoopHooks, error: &str) {
    let message = format!("Tool call protocol error: {error}");
    history.push(Message::new(
        MessageRole::System,
        vec![Block::text(message.clone())],
    ));
    hooks
        .reporter
        .report(crate::hooks::StreamEvent::Error { message });
}

fn redact_output(output: &ToolOutput, secret_detection: bool) -> (String, bool, Option<Value>) {
    if !secret_detection {
        return (output.content.clone(), false, output.details.clone());
    }
    let (content, content_redacted) = crate::secrets::detect_and_redact(&output.content);
    let (details, details_redacted) = match output.details.as_ref() {
        Some(details) => {
            let redacted = crate::secrets::redact_json_secrets(details);
            let changed = redacted != *details;
            (Some(redacted), changed)
        }
        None => (None, false),
    };
    (content, content_redacted || details_redacted, details)
}

fn record_tool_result(
    history: &mut Vec<Message>,
    call: &ToolCall,
    output: &ToolOutput,
    secret_detection: bool,
) {
    let (content, redacted, details) = redact_output(output, secret_detection);
    history.push(Message::new(
        MessageRole::Tool,
        vec![Block::ToolResult {
            tool_call_id: call.id.clone(),
            tool: call.name.clone(),
            content,
            is_error: output.is_error,
            redacted,
            details,
        }],
    ));
}

/// Append a `ToolCall` block for `call` to the assistant message at
/// `msg_idx`, creating that message on first use. Returns the index
/// so [`complete_tool_call`] can stamp the outcome later.
#[allow(clippy::ptr_arg)]
fn open_tool_call(
    history: &mut Vec<Message>,
    call: &ToolCall,
    version: Option<String>,
    reuse_streamed: bool,
    reporter: &dyn crate::hooks::StreamReporter,
    secret_detection: bool,
) -> usize {
    // A streamed response may contain text/thinking before its tool
    // calls. Reuse only that response's assistant message, never an
    // assistant message from an earlier turn.
    let idx = if reuse_streamed
        && history.last().is_some_and(|message| {
            message.role == MessageRole::Assistant
                && message
                    .blocks
                    .iter()
                    .all(|block| !matches!(block, Block::ToolCall { .. }))
        }) {
        history.len() - 1
    } else {
        history.push(Message::new(MessageRole::Assistant, Vec::new()));
        history.len() - 1
    };
    let started_at = Utc::now();
    let (args, args_redacted) = args_for_display(&call.arguments, secret_detection);
    history[idx].blocks.push(Block::ToolCall {
        id: call.id.clone(),
        tool: call.name.clone(),
        tool_version: version.clone(),
        args,
        status: ToolCallStatus::Pending,
        redacted: args_redacted,
        result: None,
        collapsed: false,
        started_at: Some(started_at),
        finished_at: None,
        duration_ms: None,
    });
    reporter.report(crate::hooks::StreamEvent::ToolCallStarted {
        message_id: history[idx].id.clone(),
        id: call.id.clone(),
        tool: call.name.clone(),
        args: args_for_display(&call.arguments, secret_detection).0,
        tool_version: version,
        started_at,
    });
    idx
}

#[allow(clippy::ptr_arg)]
#[allow(clippy::too_many_arguments)]
fn complete_tool_call(
    history: &mut Vec<Message>,
    msg_idx: usize,
    call_id: &str,
    status: ToolCallStatus,
    output: &ToolOutput,
    secret_detection: bool,
    started_at: chrono::DateTime<Utc>,
    started: Instant,
    reporter: &dyn crate::hooks::StreamReporter,
) {
    let (content, redacted, _) = redact_output(output, secret_detection);
    let finished_at = Utc::now();
    let duration_ms = elapsed_ms(started);
    if let Some(msg) = history.get_mut(msg_idx) {
        for block in &mut msg.blocks {
            if let Block::ToolCall {
                id,
                status: s,
                result,
                redacted: r,
                started_at: sa,
                finished_at: f,
                duration_ms: d,
                ..
            } = block
                && id == call_id
            {
                *s = status;
                *result = Some(content.clone());
                *r = *r || redacted;
                *sa = Some(started_at);
                *f = Some(finished_at);
                *d = Some(duration_ms);
            }
        }
    }
    reporter.report(crate::hooks::StreamEvent::ToolCallFinished {
        message_id: history
            .get(msg_idx)
            .map(|message| message.id.clone())
            .unwrap_or_default(),
        id: call_id.to_string(),
        status,
        result: content,
        is_error: output.is_error,
        redacted,
        duration_ms,
        finished_at,
    });
}

/// Run one user turn until the model stops, the turn cap is hit,
/// or the token is cancelled.
///
/// # Errors
///
/// Returns [`HarnessError`] only when the initial provider
/// request fails (transport or non-2xx). Mid-stream failures are
/// recorded in the transcript and reported via the outcome.
///
/// # Panics
///
/// Panics if a registered read-only tool disappears from the
/// registry between lookup and execution (registry is immutable
/// during a turn, so this cannot happen in practice).
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub async fn run_turn<P: ChatProvider, A: Approver>(
    provider: &P,
    approver: &A,
    registry: &ToolRegistry,
    hooks: LoopHooks,
    config: &LoopConfig,
    workspace_root: &Path,
    sources: &PromptSources,
    input: TurnInput,
    history: &mut Vec<Message>,
    token: &CancellationToken,
) -> Result<TurnOutcome> {
    let turn_started = Instant::now();
    let history_before = history.len();
    let mut stats = TurnStats {
        model: input.model.clone(),
        verification_enabled: !config.verification_tool_names.is_empty(),
        ..TurnStats::default()
    };
    let mut idle_ms: u64 = 0;
    let mut saw_usage = false;
    let mut mutated_any = false;
    let mut verified = false;
    let mut checkpoint_taken = false;
    let mut gate_fired = false;

    let mut user_blocks = vec![Block::text(input.user_text.clone())];
    for attachment in &input.attachments {
        user_blocks.push(Block::text(attachment_block_text(
            &attachment.name,
            &attachment.content,
        )));
    }
    let user_message = Message::new(MessageRole::User, user_blocks);
    history.push(user_message.clone());
    hooks
        .reporter
        .report(crate::hooks::StreamEvent::UserMessage {
            message: user_message,
        });

    let system_prompt = build_system_prompt(sources);
    let mut todo_items = input
        .todo_items
        .clone()
        .unwrap_or_else(|| crate::todo::state_from_messages(history));
    let mut turn_status = TurnStatus::Completed;
    let mut iterations = 0usize;

    loop {
        if token.is_cancelled() {
            turn_status = TurnStatus::Cancelled;
            break;
        }
        if iterations >= config.turn_cap {
            turn_status = TurnStatus::TurnCapExceeded;
            break;
        }
        iterations += 1;

        let estimated =
            crate::prompt::estimate_tokens_with_system(&system_prompt, history, input.tokenizer);
        let compaction = tokio::select! {
            action = hooks.compaction.before_request(history, estimated) => Some(action),
            () = token.cancelled() => None,
        };
        let Some(compaction) = compaction else {
            turn_status = TurnStatus::Cancelled;
            break;
        };
        if compaction == CompactionAction::Compacted {
            tracing::info!("compaction applied; rebuilding request");
        }

        let provider_messages: Vec<_> =
            std::iter::once(provider::ChatMessage::system(system_prompt.clone()))
                .chain(history.iter().filter_map(crate::hooks::to_provider_message))
                .collect();

        let mut request = ChatRequest::new(input.model.clone(), provider_messages);
        request.thinking = if input.supports_reasoning {
            input.thinking
        } else {
            ThinkingLevel::Off
        };
        request.thinking_style = input.thinking_style;
        if input.supports_tools {
            request.tools = registry
                .list()
                .into_iter()
                .map(|info| ToolDefinition {
                    name: info.name,
                    description: info.description,
                    parameters: info.args_schema,
                })
                .collect();
            request.tools.push(ask_user_definition());
            request.tools.push(crate::todo::definition());
        }

        let mut stream = match tokio::select! {
            result = provider.chat_stream(request) => result,
            () = token.cancelled() => {
                turn_status = TurnStatus::Cancelled;
                break;
            }
        } {
            Ok(stream) => stream,
            Err(err) => {
                hooks.reporter.report(crate::hooks::StreamEvent::Error {
                    message: format!("provider error: {err}"),
                });
                hooks.checkpoint.after_turn(workspace_root).await;
                return Err(HarnessError::message(format!("provider error: {err}")));
            }
        };

        let mut assistant: Option<Message> = None;
        let mut reuse_streamed_assistant = false;
        let mut pending: Option<PendingBlock> = None;
        let mut accumulator = ToolCallAccumulator::new();
        let mut finish_reason: Option<FinishReason> = None;
        let mut interrupted = false;

        while let Some(chunk) = tokio::select! {
            chunk = stream.next() => chunk,
            () = token.cancelled() => {
                turn_status = TurnStatus::Cancelled;
                None
            }
        } {
            if token.is_cancelled() {
                turn_status = TurnStatus::Cancelled;
                break;
            }
            match chunk {
                ChatChunk::Text(text) => {
                    if assistant.is_none() {
                        assistant = Some(Message::new(MessageRole::Assistant, Vec::new()));
                    }
                    let message_id = assistant
                        .as_ref()
                        .map(|message| message.id.clone())
                        .unwrap_or_default();
                    push_delta(
                        &mut assistant,
                        &mut pending,
                        PendingKind::Text,
                        &text,
                        &message_id,
                        &*hooks.reporter,
                    );
                }
                ChatChunk::Reasoning(text) => {
                    if assistant.is_none() {
                        assistant = Some(Message::new(MessageRole::Assistant, Vec::new()));
                    }
                    let message_id = assistant
                        .as_ref()
                        .map(|message| message.id.clone())
                        .unwrap_or_default();
                    push_delta(
                        &mut assistant,
                        &mut pending,
                        PendingKind::Thinking,
                        &text,
                        &message_id,
                        &*hooks.reporter,
                    );
                }
                ChatChunk::ToolCallDelta(delta) => accumulator.push(delta),
                ChatChunk::Finish { reason, usage } => {
                    finish_reason = Some(reason);
                    if let Some(usage) = usage {
                        saw_usage = true;
                        stats.prompt_tokens += usage.prompt_tokens;
                        stats.completion_tokens += usage.completion_tokens;
                    }
                    break;
                }
                ChatChunk::Error(err) => {
                    if matches!(err, ProviderError::StreamInterrupted(_)) {
                        interrupted = true;
                        break;
                    }
                    tracing::warn!("stream chunk error (continuing): {err}");
                }
            }
        }

        if let Some(p) = pending.take()
            && let Some(msg) = assistant.as_mut()
        {
            msg.blocks.push(p.into_block());
        }
        if let Some(msg) = assistant.take()
            && !msg.blocks.is_empty()
        {
            history.push(msg);
            reuse_streamed_assistant = true;
        }
        if turn_status == TurnStatus::Cancelled {
            break;
        }
        if interrupted {
            turn_status = TurnStatus::Interrupted;
            break;
        }
        if matches!(
            &finish_reason,
            Some(FinishReason::Length | FinishReason::ContentFilter)
        ) {
            let message = if matches!(&finish_reason, Some(FinishReason::Length)) {
                "Model response was truncated because the output token limit was reached."
            } else {
                "Model response was stopped by a content filter."
            };
            let message = format!("[Response incomplete]\n{message}");
            history.push(Message::new(
                MessageRole::System,
                vec![Block::text(message.clone())],
            ));
            hooks
                .reporter
                .report(crate::hooks::StreamEvent::Error { message });
            turn_status = TurnStatus::Interrupted;
            break;
        }

        let calls = match accumulator.finish() {
            Ok(calls) => calls,
            Err(error) => {
                report_protocol_error(history, &hooks, &error);
                turn_status = TurnStatus::Interrupted;
                break;
            }
        };
        if finish_reason == Some(FinishReason::ToolCalls) && calls.is_empty() {
            report_protocol_error(
                history,
                &hooks,
                "provider requested tool calls but no complete calls were received",
            );
            turn_status = TurnStatus::Interrupted;
            break;
        }
        if !calls.is_empty() && finish_reason != Some(FinishReason::ToolCalls) {
            report_protocol_error(
                history,
                &hooks,
                "tool calls arrived without a tool_calls finish reason",
            );
            turn_status = TurnStatus::Interrupted;
            break;
        }
        let is_tool_turn = finish_reason == Some(FinishReason::ToolCalls) && !calls.is_empty();
        if !is_tool_turn {
            // Verification gate (§3.19): one follow-up when mutations
            // are unverified, then accept the answer regardless.
            if mutated_any && !verified && !config.verification_tool_names.is_empty() && !gate_fired
            {
                gate_fired = true;
                history.push(Message::internal_user_text(VERIFICATION_FOLLOWUP));
                continue;
            }
            break;
        }
        if token.is_cancelled() {
            turn_status = TurnStatus::Cancelled;
            break;
        }

        let mut batch_mutated = false;
        let mut index = 0usize;
        while index < calls.len() {
            if token.is_cancelled() {
                turn_status = TurnStatus::Cancelled;
                break;
            }
            let call = calls[index].clone();

            if call.name == crate::todo::TODO_TOOL {
                let msg_idx = open_tool_call(
                    history,
                    &call,
                    Some("harness".to_string()),
                    reuse_streamed_assistant,
                    &*hooks.reporter,
                    config.secret_detection,
                );
                let started_at = Utc::now();
                let started = Instant::now();
                let args = match parse_call_args(&call.arguments) {
                    Ok(args) => args,
                    Err(error) => {
                        let output = ToolOutput::error(format!(
                            "Invalid arguments for {}: {error}",
                            call.name
                        ));
                        complete_tool_call(
                            history,
                            msg_idx,
                            &call.id,
                            ToolCallStatus::Failed,
                            &output,
                            config.secret_detection,
                            started_at,
                            started,
                            &*hooks.reporter,
                        );
                        record_tool_result(history, &call, &output, config.secret_detection);
                        stats.tool_calls += 1;
                        index += 1;
                        continue;
                    }
                };
                let output = crate::todo::execute_todo(&args, &todo_items);
                if !output.is_error
                    && let Some(updated) = crate::todo::todos_from_details(output.details.as_ref())
                {
                    todo_items = updated;
                }
                let call_status = if output.is_error {
                    ToolCallStatus::Failed
                } else {
                    ToolCallStatus::Succeeded
                };
                complete_tool_call(
                    history,
                    msg_idx,
                    &call.id,
                    call_status,
                    &output,
                    config.secret_detection,
                    started_at,
                    started,
                    &*hooks.reporter,
                );
                record_tool_result(history, &call, &output, config.secret_detection);
                stats.tool_calls += 1;
                index += 1;
                continue;
            }

            if call.name == ASK_USER_TOOL {
                let msg_idx = open_tool_call(
                    history,
                    &call,
                    Some("harness".to_string()),
                    reuse_streamed_assistant,
                    &*hooks.reporter,
                    config.secret_detection,
                );
                let started_at = Utc::now();
                let started = Instant::now();
                let args = match parse_call_args(&call.arguments) {
                    Ok(args) => args,
                    Err(error) => {
                        let output = ToolOutput::error(format!(
                            "Invalid arguments for {}: {error}",
                            call.name
                        ));
                        complete_tool_call(
                            history,
                            msg_idx,
                            &call.id,
                            ToolCallStatus::Failed,
                            &output,
                            config.secret_detection,
                            started_at,
                            started,
                            &*hooks.reporter,
                        );
                        record_tool_result(history, &call, &output, config.secret_detection);
                        stats.tool_calls += 1;
                        index += 1;
                        continue;
                    }
                };
                let output = if let Err(error) = validate_ask_user_args(&args) {
                    ToolOutput::error(format!("Invalid arguments for ask_user: {error}"))
                } else {
                    let pause_started = Instant::now();
                    let output = tokio::select! {
                        output = handle_ask_user(&hooks, &args) => output,
                        () = token.cancelled() => ToolOutput::error("Cancelled"),
                    };
                    idle_ms += elapsed_ms(pause_started);
                    output
                };
                let call_status = if output.is_error {
                    ToolCallStatus::Failed
                } else {
                    ToolCallStatus::Succeeded
                };
                complete_tool_call(
                    history,
                    msg_idx,
                    &call.id,
                    call_status,
                    &output,
                    config.secret_detection,
                    started_at,
                    started,
                    &*hooks.reporter,
                );
                record_tool_result(history, &call, &output, config.secret_detection);
                stats.tool_calls += 1;
                index += 1;
                continue;
            }

            let Some(tool) = registry.get(&call.name) else {
                let msg_idx = open_tool_call(
                    history,
                    &call,
                    None,
                    reuse_streamed_assistant,
                    &*hooks.reporter,
                    config.secret_detection,
                );
                let started_at = Utc::now();
                let started = Instant::now();
                let output = ToolOutput::error(format!("Unknown tool: {}", call.name));
                complete_tool_call(
                    history,
                    msg_idx,
                    &call.id,
                    ToolCallStatus::Failed,
                    &output,
                    config.secret_detection,
                    started_at,
                    started,
                    &*hooks.reporter,
                );
                record_tool_result(history, &call, &output, config.secret_detection);
                stats.tool_calls += 1;
                index += 1;
                continue;
            };

            if tool.side_effects() == SideEffects::ReadOnly {
                let mut batch = Vec::new();
                while index < calls.len() && calls[index].name != ASK_USER_TOOL {
                    let Some(t) = registry.get(&calls[index].name) else {
                        break;
                    };
                    if t.side_effects() != SideEffects::ReadOnly {
                        break;
                    }
                    batch.push(calls[index].clone());
                    index += 1;
                }
                let msg_idx = open_tool_call(
                    history,
                    &batch[0],
                    Some(tool.version().to_string()),
                    reuse_streamed_assistant,
                    &*hooks.reporter,
                    config.secret_detection,
                );
                // Open blocks for the rest of the batch.
                for extra in &batch[1..] {
                    let v = registry.get(&extra.name).map(|t| t.version().to_string());
                    let (args, redacted) =
                        args_for_display(&extra.arguments, config.secret_detection);
                    history[msg_idx].blocks.push(Block::ToolCall {
                        id: extra.id.clone(),
                        tool: extra.name.clone(),
                        tool_version: v,
                        args,
                        status: ToolCallStatus::Pending,
                        redacted,
                        result: None,
                        collapsed: false,
                        started_at: None,
                        finished_at: None,
                        duration_ms: None,
                    });
                }
                let started_at = Utc::now();
                let started = Instant::now();
                let executed = futures_util::stream::iter(batch.into_iter().map(|c| {
                    let tool = registry.get(&c.name).unwrap().clone();
                    let token = token.clone();
                    let workspace_root = workspace_root.to_path_buf();
                    async move {
                        let args = match parse_call_args(&c.arguments) {
                            Ok(args) => args,
                            Err(error) => {
                                return (
                                    c.clone(),
                                    ToolOutput::error(format!(
                                        "Invalid arguments for {}: {error}",
                                        c.name
                                    )),
                                );
                            }
                        };
                        if let Err(err) = tool.validate_args(&args) {
                            return (
                                c.clone(),
                                ToolOutput::error(format!(
                                    "Invalid arguments for {}: {err}",
                                    c.name
                                )),
                            );
                        }
                        let context = ToolContext {
                            workspace_root: workspace_root.clone(),
                        };
                        let execution = tokio::select! {
                            result = tool.execute(args, &context) => result,
                            () = token.cancelled() => {
                                return (c.clone(), ToolOutput::error("Cancelled"));
                            }
                        };
                        match execution {
                            Ok(out) => (c.clone(), out),
                            Err(err) => (c.clone(), ToolOutput::error(err.to_string())),
                        }
                    }
                }))
                .buffered(4)
                .collect::<Vec<_>>()
                .await;
                for (c, output) in executed {
                    let block_status = if output.is_error {
                        ToolCallStatus::Failed
                    } else {
                        ToolCallStatus::Succeeded
                    };
                    complete_tool_call(
                        history,
                        msg_idx,
                        &c.id,
                        block_status,
                        &output,
                        config.secret_detection,
                        started_at,
                        started,
                        &*hooks.reporter,
                    );
                    record_tool_result(history, &c, &output, config.secret_detection);
                    stats.tool_calls += 1;
                    if config.verification_tool_names.contains(&c.name) && !output.is_error {
                        verified = true;
                    }
                }
                continue;
            }

            // Mutating: validate and approve before taking a checkpoint.
            let msg_idx = open_tool_call(
                history,
                &call,
                Some(tool.version().to_string()),
                reuse_streamed_assistant,
                &*hooks.reporter,
                config.secret_detection,
            );
            let started_at = Utc::now();
            let started = Instant::now();
            let args = match parse_call_args(&call.arguments) {
                Ok(args) => args,
                Err(error) => {
                    let output =
                        ToolOutput::error(format!("Invalid arguments for {}: {error}", call.name));
                    complete_tool_call(
                        history,
                        msg_idx,
                        &call.id,
                        ToolCallStatus::Failed,
                        &output,
                        config.secret_detection,
                        started_at,
                        started,
                        &*hooks.reporter,
                    );
                    record_tool_result(history, &call, &output, config.secret_detection);
                    stats.tool_calls += 1;
                    index += 1;
                    continue;
                }
            };
            if let Err(err) = tool.validate_args(&args) {
                let output =
                    ToolOutput::error(format!("Invalid arguments for {}: {err}", call.name));
                complete_tool_call(
                    history,
                    msg_idx,
                    &call.id,
                    ToolCallStatus::Failed,
                    &output,
                    config.secret_detection,
                    started_at,
                    started,
                    &*hooks.reporter,
                );
                record_tool_result(history, &call, &output, config.secret_detection);
                stats.tool_calls += 1;
                index += 1;
                continue;
            }
            // Only tools that explicitly declare the manifest
            // capability may bypass approval for harness-owned files.
            // In particular, a shell call with an extra `path` argument
            // must never inherit write/edit's approval exemption.
            let decision = if tool.allows_harness_file_bypass()
                && skills::is_harness_file(workspace_root, &args)
            {
                ApprovalDecision::Once
            } else {
                // Approval waits count as idle, not active (§3.23).
                let pause_started = Instant::now();
                let approval = ApprovalRequest {
                    tool: call.name.clone(),
                    args: args.clone(),
                    side_effects: tool.side_effects(),
                };
                let decision = tokio::select! {
                    decision = approver.approve(&approval) => decision,
                    () = token.cancelled() => ApprovalDecision::Deny,
                };
                idle_ms += elapsed_ms(pause_started);
                decision
            };
            if decision == ApprovalDecision::Deny {
                let output = ToolOutput::error(format!("Denied by user: {}", call.name));
                complete_tool_call(
                    history,
                    msg_idx,
                    &call.id,
                    ToolCallStatus::Denied,
                    &output,
                    config.secret_detection,
                    started_at,
                    started,
                    &*hooks.reporter,
                );
                record_tool_result(history, &call, &output, config.secret_detection);
                stats.tool_calls += 1;
                index += 1;
                continue;
            }
            if !checkpoint_taken {
                hooks.checkpoint.before_first_mutation(workspace_root).await;
                checkpoint_taken = true;
            }
            let context = ToolContext {
                workspace_root: workspace_root.to_path_buf(),
            };
            let execution = tokio::select! {
                result = tool.execute(args, &context) => result,
                () = token.cancelled() => Ok(ToolOutput::error("Cancelled")),
            };
            let output = match execution {
                Ok(out) => out,
                Err(err) => ToolOutput::error(err.to_string()),
            };
            let block_status = if output.is_error {
                ToolCallStatus::Failed
            } else {
                ToolCallStatus::Succeeded
            };
            complete_tool_call(
                history,
                msg_idx,
                &call.id,
                block_status,
                &output,
                config.secret_detection,
                started_at,
                started,
                &*hooks.reporter,
            );
            if !output.is_error {
                mutated_any = true;
                batch_mutated = true;
                stats.mutations += 1;
            }
            if !output.is_error && config.verification_tool_names.contains(&call.name) {
                verified = true;
            }
            record_tool_result(history, &call, &output, config.secret_detection);
            stats.tool_calls += 1;
            index += 1;
        }
        if turn_status == TurnStatus::Cancelled {
            break;
        }
        if batch_mutated && !token.is_cancelled() {
            let failure = tokio::select! {
                failure = hooks.diagnostics.run_diagnostics(workspace_root) => failure,
                () = token.cancelled() => None,
            };
            if token.is_cancelled() {
                turn_status = TurnStatus::Cancelled;
            }
            if let Some(failure) = failure {
                history.push(Message::new(
                    MessageRole::System,
                    vec![Block::text(format!("[Diagnostics failure]\n{failure}"))],
                ));
            }
        }
        for steered in hooks.steer.poll_steer() {
            let mut blocks = vec![Block::text(steered.text)];
            for attachment in steered.attachments {
                blocks.push(Block::text(attachment_block_text(
                    &attachment.name,
                    &attachment.content,
                )));
            }
            let mut msg = Message::new(MessageRole::User, blocks);
            msg.steered = true;
            history.push(msg);
        }
    }

    hooks.checkpoint.after_turn(workspace_root).await;

    let verification = if !mutated_any {
        crate::hooks::VerificationStatus::NotApplicable
    } else if verified {
        crate::hooks::VerificationStatus::Verified
    } else {
        crate::hooks::VerificationStatus::Unverified
    };
    if !saw_usage {
        // No provider usage this turn: fall back to a labelled
        // estimate over the messages this turn produced (§3.24).
        stats.estimated = true;
        stats.prompt_tokens = u32::try_from(crate::prompt::estimate_tokens_with_system(
            &system_prompt,
            &history[history_before..],
            input.tokenizer,
        ))
        .unwrap_or(u32::MAX);
    }
    stats.idle_ms = idle_ms;
    stats.active_ms = elapsed_ms(turn_started).saturating_sub(idle_ms);
    stats.verified = matches!(verification, crate::hooks::VerificationStatus::Verified);
    hooks.reporter.report(crate::hooks::StreamEvent::TurnDone {
        status: format!("{turn_status:?}"),
        stats: stats.clone(),
    });
    Ok(TurnOutcome {
        status: turn_status,
        verification,
        stats,
        // Compaction may shrink history, so saturate.
        messages_added: history.len().saturating_sub(history_before),
    })
}

fn push_delta(
    assistant: &mut Option<Message>,
    pending: &mut Option<PendingBlock>,
    kind: PendingKind,
    text: &str,
    message_id: &str,
    reporter: &dyn crate::hooks::StreamReporter,
) {
    match pending.as_mut() {
        Some(p) if p.kind == kind => {
            p.text.push_str(text);
            report_delta(reporter, kind, text, p.started_at, message_id);
        }
        _ => {
            if let Some(p) = pending.take() {
                assistant.as_mut().unwrap().blocks.push(p.into_block());
            }
            let mut p = PendingBlock::new(kind);
            p.text.push_str(text);
            report_delta(reporter, kind, text, p.started_at, message_id);
            *pending = Some(p);
        }
    }
}

fn report_delta(
    reporter: &dyn crate::hooks::StreamReporter,
    kind: PendingKind,
    text: &str,
    started_at: chrono::DateTime<Utc>,
    message_id: &str,
) {
    use crate::hooks::StreamEvent;
    match kind {
        PendingKind::Text => reporter.report(StreamEvent::TextDelta {
            message_id: message_id.to_string(),
            text: text.to_string(),
            started_at,
        }),
        PendingKind::Thinking => reporter.report(StreamEvent::ThinkingDelta {
            message_id: message_id.to_string(),
            text: text.to_string(),
            started_at,
        }),
    }
}

async fn handle_ask_user(hooks: &LoopHooks, args: &Value) -> ToolOutput {
    let question = args
        .get("question")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let kind = if args.get("kind").and_then(Value::as_str) == Some("multiple_choice") {
        QuestionKind::MultipleChoice
    } else {
        QuestionKind::Freeform
    };
    let options = args
        .get("options")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    match hooks
        .ask_user
        .ask(&AskUserQuestion {
            question,
            kind,
            options,
        })
        .await
    {
        Some(answer) => ToolOutput::ok(answer),
        None => ToolOutput::error("User cancelled the question"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hooks::NoOpReporter;

    fn call() -> ToolCall {
        ToolCall {
            id: "call-1".to_string(),
            name: "read".to_string(),
            arguments: "{}".to_string(),
        }
    }

    #[test]
    fn tool_call_reuses_streamed_assistant_message() {
        let mut history = vec![Message::assistant_text("I will read the file.")];
        let reporter = NoOpReporter;
        let index = open_tool_call(
            &mut history,
            &call(),
            Some("1".to_string()),
            true,
            &reporter,
            true,
        );
        assert_eq!(index, 0);
        assert_eq!(history.len(), 1);
        assert!(matches!(
            history[0].blocks.last(),
            Some(Block::ToolCall { .. })
        ));
    }

    #[test]
    fn tool_only_response_does_not_reuse_previous_turn() {
        let mut history = vec![Message::assistant_text("Previous answer.")];
        let reporter = NoOpReporter;
        let index = open_tool_call(
            &mut history,
            &call(),
            Some("1".to_string()),
            false,
            &reporter,
            true,
        );
        assert_eq!(index, 1);
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].blocks.len(), 1);
    }

    #[test]
    fn tool_arguments_are_redacted_before_persistence() {
        let mut history = Vec::new();
        let reporter = NoOpReporter;
        let mut secret_call = call();
        secret_call.arguments = r#"{"command":"echo password = \"my secret value\""}"#.to_string();
        open_tool_call(
            &mut history,
            &secret_call,
            Some("1".to_string()),
            false,
            &reporter,
            true,
        );
        let serialized = serde_json::to_string(&history).unwrap();
        assert!(!serialized.contains("my secret value"));
        assert!(serialized.contains(crate::secrets::REDACTION));
    }

    #[test]
    fn tool_card_and_model_result_are_both_redacted() {
        let mut history = Vec::new();
        let reporter = NoOpReporter;
        let index = open_tool_call(
            &mut history,
            &call(),
            Some("1".to_string()),
            false,
            &reporter,
            true,
        );
        let mut output = ToolOutput::ok("sk-abc123def456ghi789");
        output.details = Some(json!({"todos": [{"content": "sk-abc123def456ghi789"}]}));
        complete_tool_call(
            &mut history,
            index,
            "call-1",
            ToolCallStatus::Succeeded,
            &output,
            true,
            Utc::now(),
            Instant::now(),
            &reporter,
        );
        record_tool_result(&mut history, &call(), &output, true);
        let serialized = serde_json::to_string(&history).unwrap();
        assert!(!serialized.contains("sk-abc123"));
        assert!(serialized.contains("redacted\":true"));
    }
}
