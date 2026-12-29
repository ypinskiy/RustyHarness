//! The agent loop (PLAN §4.2): build context → stream → validate
//! args → approve → execute (read-only parallel, mutating
//! sequential) → diagnostics → append `role: "tool"` results →
//! repeat until stop or turn cap → verification gate → final
//! answer. Cancellation is checked between chunks and batches.
//!
//! The loop is deliberately agnostic about which tools exist:
//! it executes whatever the [`ToolRegistry`] holds, plus the
//! harness-internal `ask_user` pseudo-tool. Path safety, seeding,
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
    prompt::{PromptSources, attachment_block_text, build_system_prompt, estimate_tokens},
    tool::{ToolContext, ToolOutput, ToolRegistry},
};

pub const ASK_USER_TOOL: &str = "ask_user";

fn ask_user_definition() -> ToolDefinition {
    ToolDefinition {
        name: ASK_USER_TOOL.to_string(),
        description: "Ask the user a question and pause until they answer. Use when ambiguity would change the outcome; do not use for trivia you can resolve by reading files.".to_string(),
        parameters: json!({
            "type": "object",
            "properties": {
                "question": { "type": "string" },
                "kind": { "type": "string", "enum": ["freeform", "multiple_choice"] },
                "options": { "type": "array", "items": { "type": "string" }, "minItems": 2, "maxItems": 4 }
            },
            "required": ["question", "kind"]
        }),
    }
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

fn record_tool_result(
    history: &mut Vec<Message>,
    call: &ToolCall,
    output: &ToolOutput,
    secret_detection: bool,
) {
    let (content, redacted) = if secret_detection {
        crate::secrets::detect_and_redact(&output.content)
    } else {
        (output.content.clone(), false)
    };
    history.push(Message::new(
        MessageRole::Tool,
        vec![Block::ToolResult {
            tool_call_id: call.id.clone(),
            tool: call.name.clone(),
            content,
            is_error: output.is_error,
            redacted,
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
    reporter: &dyn crate::hooks::StreamReporter,
) -> usize {
    let idx = history.len();
    let started_at = Utc::now();
    history.push(Message::new(MessageRole::Assistant, Vec::new()));
    history[idx].blocks.push(Block::ToolCall {
        id: call.id.clone(),
        tool: call.name.clone(),
        tool_version: version.clone(),
        args: parse_args(&call.arguments),
        status: ToolCallStatus::Pending,
        redacted: false,
        result: None,
        collapsed: false,
        started_at: Some(started_at),
        finished_at: None,
        duration_ms: None,
    });
    reporter.report(crate::hooks::StreamEvent::ToolCallStarted {
        id: call.id.clone(),
        tool: call.name.clone(),
        args: parse_args(&call.arguments),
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
    started_at: chrono::DateTime<Utc>,
    started: Instant,
    reporter: &dyn crate::hooks::StreamReporter,
) {
    let finished_at = Utc::now();
    let duration_ms = elapsed_ms(started);
    if let Some(msg) = history.get_mut(msg_idx) {
        for block in &mut msg.blocks {
            if let Block::ToolCall {
                id,
                status: s,
                result,
                started_at: sa,
                finished_at: f,
                duration_ms: d,
                ..
            } = block
                && id == call_id
            {
                *s = status;
                *result = Some(output.content.clone());
                *sa = Some(started_at);
                *f = Some(finished_at);
                *d = Some(duration_ms);
            }
        }
    }
    reporter.report(crate::hooks::StreamEvent::ToolCallFinished {
        id: call_id.to_string(),
        status,
        result: output.content.clone(),
        is_error: output.is_error,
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
    history.push(Message::new(MessageRole::User, user_blocks));

    let system_prompt = build_system_prompt(sources);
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

        let estimated = estimate_tokens(history);
        if hooks.compaction.before_request(history, estimated).await == CompactionAction::Compacted
        {
            tracing::info!("compaction applied; rebuilding request");
        }

        let provider_messages: Vec<_> =
            std::iter::once(provider::ChatMessage::system(system_prompt.clone()))
                .chain(history.iter().filter_map(crate::hooks::to_provider_message))
                .collect();

        let mut request = ChatRequest::new(input.model.clone(), provider_messages);
        request.thinking = input.thinking;
        request.thinking_style = input.thinking_style;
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

        let mut stream = match provider.chat_stream(request).await {
            Ok(stream) => stream,
            Err(err) => {
                hooks.reporter.report(crate::hooks::StreamEvent::Error {
                    message: format!("provider error: {err}"),
                });
                return Err(HarnessError::message(format!("provider error: {err}")));
            }
        };

        let mut assistant: Option<Message> = None;
        let mut pending: Option<PendingBlock> = None;
        let mut accumulator = ToolCallAccumulator::new();
        let mut finish_reason: Option<FinishReason> = None;
        let mut interrupted = false;

        while let Some(chunk) = stream.next().await {
            if token.is_cancelled() {
                turn_status = TurnStatus::Cancelled;
                break;
            }
            match chunk {
                ChatChunk::Text(text) => {
                    if assistant.is_none() {
                        assistant = Some(Message::new(MessageRole::Assistant, Vec::new()));
                    }
                    push_delta(
                        &mut assistant,
                        &mut pending,
                        PendingKind::Text,
                        &text,
                        &*hooks.reporter,
                    );
                }
                ChatChunk::Reasoning(text) => {
                    if assistant.is_none() {
                        assistant = Some(Message::new(MessageRole::Assistant, Vec::new()));
                    }
                    push_delta(
                        &mut assistant,
                        &mut pending,
                        PendingKind::Thinking,
                        &text,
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
        }
        if turn_status == TurnStatus::Cancelled {
            break;
        }
        if interrupted {
            turn_status = TurnStatus::Interrupted;
            break;
        }

        let calls = accumulator.finish();
        let is_tool_turn = finish_reason == Some(FinishReason::ToolCalls) && !calls.is_empty();
        if !is_tool_turn {
            // Verification gate (§3.19): one follow-up when mutations
            // are unverified, then accept the answer regardless.
            if mutated_any && !verified && !config.verification_tool_names.is_empty() && !gate_fired
            {
                gate_fired = true;
                history.push(Message::user_text(VERIFICATION_FOLLOWUP));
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

            if call.name == ASK_USER_TOOL {
                let pause_started = Instant::now();
                let output = handle_ask_user(&hooks, &call).await;
                idle_ms += elapsed_ms(pause_started);
                record_tool_result(history, &call, &output, config.secret_detection);
                stats.tool_calls += 1;
                index += 1;
                continue;
            }

            let Some(tool) = registry.get(&call.name) else {
                record_tool_result(
                    history,
                    &call,
                    &ToolOutput::error(format!("Unknown tool: {}", call.name)),
                    config.secret_detection,
                );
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
                    &*hooks.reporter,
                );
                // Open blocks for the rest of the batch.
                for extra in &batch[1..] {
                    let v = registry.get(&extra.name).map(|t| t.version().to_string());
                    history[msg_idx].blocks.push(Block::ToolCall {
                        id: extra.id.clone(),
                        tool: extra.name.clone(),
                        tool_version: v,
                        args: parse_args(&extra.arguments),
                        status: ToolCallStatus::Pending,
                        redacted: false,
                        result: None,
                        collapsed: false,
                        started_at: None,
                        finished_at: None,
                        duration_ms: None,
                    });
                }
                let started_at = Utc::now();
                let started = Instant::now();
                let executed = futures_util::future::join_all(batch.iter().map(|c| {
                    let tool = registry.get(&c.name).unwrap().clone();
                    let args = parse_args(&c.arguments);
                    async move {
                        if let Err(err) = tool.validate_args(&args) {
                            return (
                                c.clone(),
                                ToolOutput::error(format!(
                                    "Invalid arguments for {}: {err}",
                                    c.name
                                )),
                            );
                        }
                        match tool
                            .execute(
                                args,
                                &ToolContext {
                                    workspace_root: workspace_root.to_path_buf(),
                                },
                            )
                            .await
                        {
                            Ok(out) => (c.clone(), out),
                            Err(err) => (c.clone(), ToolOutput::error(err.to_string())),
                        }
                    }
                }))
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

            // Mutating: checkpoint once per turn, then approval.
            if !checkpoint_taken {
                hooks.checkpoint.before_first_mutation(workspace_root).await;
                checkpoint_taken = true;
            }
            let args = parse_args(&call.arguments);
            let msg_idx = open_tool_call(
                history,
                &call,
                Some(tool.version().to_string()),
                &*hooks.reporter,
            );
            let started_at = Utc::now();
            let started = Instant::now();
            if let Err(err) = tool.validate_args(&args) {
                let output =
                    ToolOutput::error(format!("Invalid arguments for {}: {err}", call.name));
                complete_tool_call(
                    history,
                    msg_idx,
                    &call.id,
                    ToolCallStatus::Failed,
                    &output,
                    started_at,
                    started,
                    &*hooks.reporter,
                );
                record_tool_result(history, &call, &output, config.secret_detection);
                stats.tool_calls += 1;
                index += 1;
                continue;
            }
            // Harness-owned files (.rustyharness/TODO.md, SCRATCH.md,
            // PROJECT.md) bypass approval (ADR 0012); everything
            // else goes through the approver.
            let decision = if skills::is_harness_file(workspace_root, &args) {
                ApprovalDecision::Once
            } else {
                // Approval waits count as idle, not active (§3.23).
                let pause_started = Instant::now();
                let decision = approver
                    .approve(&ApprovalRequest {
                        tool: call.name.clone(),
                        args: args.clone(),
                        side_effects: tool.side_effects(),
                    })
                    .await;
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
                    started_at,
                    started,
                    &*hooks.reporter,
                );
                record_tool_result(history, &call, &output, config.secret_detection);
                stats.tool_calls += 1;
                index += 1;
                continue;
            }
            let output = match tool
                .execute(
                    args,
                    &ToolContext {
                        workspace_root: workspace_root.to_path_buf(),
                    },
                )
                .await
            {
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
                started_at,
                started,
                &*hooks.reporter,
            );
            mutated_any = true;
            batch_mutated = true;
            stats.mutations += 1;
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
        if batch_mutated
            && let Some(failure) = hooks.diagnostics.run_diagnostics(workspace_root).await
        {
            history.push(Message::new(
                MessageRole::System,
                vec![Block::text(format!("[Diagnostics failure]\n{failure}"))],
            ));
        }
        for steered in hooks.steer.poll_steer() {
            let mut msg = Message::user_text(steered);
            msg.steered = true;
            history.push(msg);
        }
    }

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
        stats.prompt_tokens =
            u32::try_from(estimate_tokens(&history[history_before..])).unwrap_or(u32::MAX);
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
    reporter: &dyn crate::hooks::StreamReporter,
) {
    match pending.as_mut() {
        Some(p) if p.kind == kind => {
            p.text.push_str(text);
            report_delta(reporter, kind, text, p.started_at);
        }
        _ => {
            if let Some(p) = pending.take() {
                assistant.as_mut().unwrap().blocks.push(p.into_block());
            }
            let mut p = PendingBlock::new(kind);
            p.text.push_str(text);
            report_delta(reporter, kind, text, p.started_at);
            *pending = Some(p);
        }
    }
}

fn report_delta(
    reporter: &dyn crate::hooks::StreamReporter,
    kind: PendingKind,
    text: &str,
    started_at: chrono::DateTime<Utc>,
) {
    use crate::hooks::StreamEvent;
    match kind {
        PendingKind::Text => reporter.report(StreamEvent::TextDelta {
            text: text.to_string(),
            started_at,
        }),
        PendingKind::Thinking => reporter.report(StreamEvent::ThinkingDelta {
            text: text.to_string(),
            started_at,
        }),
    }
}

async fn handle_ask_user(hooks: &LoopHooks, call: &ToolCall) -> ToolOutput {
    let args = parse_args(&call.arguments);
    let question = args
        .get("question")
        .and_then(Value::as_str)
        .unwrap_or("(no question)")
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
