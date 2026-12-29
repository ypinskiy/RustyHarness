//! Turn execution: build the provider, wire `Hooks` to the
//! frontend (streaming `Channel`, approval and `ask_user`
//! round-trips, steer queue), run the loop, and persist the
//! session after each turn.

use std::{collections::VecDeque, path::PathBuf, sync::Arc};

use futures_util::StreamExt;

use async_trait::async_trait;
use harness_core::{
    ApprovalDecision, ApprovalRequest, Approver, CancellationToken, Hooks, Message, TurnInput,
    hooks::{AskUserHandler, AskUserQuestion, SteerSource, StreamEvent, StreamReporter},
};
use provider::{OpenAiCompatibleProvider, ThinkingLevel};
use tauri::ipc::Channel;
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::state::{Backend, PendingId};

/// Forward `StreamEvent`s to the frontend over a Tauri Channel.
pub struct ChannelReporter {
    channel: Channel<StreamEvent>,
}

impl ChannelReporter {
    #[must_use]
    pub fn new(channel: Channel<StreamEvent>) -> Self {
        Self { channel }
    }
}

impl StreamReporter for ChannelReporter {
    fn report(&self, event: StreamEvent) {
        let _ = self.channel.send(event);
    }
}

/// Approver that asks the frontend and waits for the answer.
/// Approver honoring `general.auto_approve_tools` (PLAN §3.35):
/// when set, mutating tools run without a prompt; otherwise it
/// delegates to the frontend approval flow.
pub struct AutoApproveApprover {
    backend: Arc<Backend>,
    channel: Channel<ApprovalPrompt>,
}

impl AutoApproveApprover {
    #[must_use]
    pub fn new(backend: Arc<Backend>, channel: Channel<ApprovalPrompt>) -> Self {
        Self { backend, channel }
    }
}

#[async_trait]
impl Approver for AutoApproveApprover {
    async fn approve(&self, request: &ApprovalRequest) -> ApprovalDecision {
        if self
            .backend
            .config
            .lock()
            .unwrap()
            .general
            .auto_approve_tools
        {
            ApprovalDecision::Once
        } else {
            FrontendApprover::new(self.backend.clone(), self.channel.clone())
                .approve(request)
                .await
        }
    }
}

pub struct FrontendApprover {
    backend: Arc<Backend>,
    channel: Channel<ApprovalPrompt>,
}

impl FrontendApprover {
    pub fn new(backend: Arc<Backend>, channel: Channel<ApprovalPrompt>) -> Self {
        Self { backend, channel }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct ApprovalPrompt {
    pub id: PendingId,
    pub tool: String,
    pub args: serde_json::Value,
    pub side_effects: String,
}

#[async_trait]
impl Approver for FrontendApprover {
    async fn approve(&self, request: &ApprovalRequest) -> ApprovalDecision {
        let id = Uuid::new_v4().to_string();
        let (tx, rx) = oneshot::channel();
        {
            let mut pending = self.backend.pending.lock().unwrap();
            pending.approvals.insert(id.clone(), tx);
            pending.active_approval = Some((id.clone(), request.clone()));
        }
        let _ = self.channel.send(ApprovalPrompt {
            id,
            tool: request.tool.clone(),
            args: request.args.clone(),
            side_effects: format!("{:?}", request.side_effects),
        });
        match rx.await {
            Ok(decision) => decision,
            Err(_) => ApprovalDecision::Deny,
        }
    }
}

/// `ask_user` handler that pauses the run on a frontend panel.
pub struct FrontendAskUser {
    backend: Arc<Backend>,
    channel: Channel<AskUserPrompt>,
}

impl FrontendAskUser {
    pub fn new(backend: Arc<Backend>, channel: Channel<AskUserPrompt>) -> Self {
        Self { backend, channel }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct AskUserPrompt {
    pub id: PendingId,
    pub question: String,
    pub kind: String,
    pub options: Vec<String>,
}

#[async_trait]
impl AskUserHandler for FrontendAskUser {
    async fn ask(&self, question: &AskUserQuestion) -> Option<String> {
        let id = Uuid::new_v4().to_string();
        let (tx, rx) = oneshot::channel();
        {
            let mut pending = self.backend.pending.lock().unwrap();
            pending.ask_user.insert(id.clone(), tx);
            pending.active_ask = Some((id.clone(), question.clone()));
        }
        let _ = self.channel.send(AskUserPrompt {
            id,
            question: question.question.clone(),
            kind: format!("{:?}", question.kind),
            options: question.options.clone(),
        });
        rx.await.ok().flatten()
    }
}

/// Result of a compaction attempt (Phase 9.5).
#[allow(dead_code)]
pub enum CompactionOutcome {
    Compacted {
        new_history: Vec<Message>,
        archive: Vec<Message>,
        summary: String,
        model: String,
        tokens_before: usize,
        tokens_after: usize,
        duration_ms: u64,
    },
    NotNeeded {
        reason: &'static str,
    },
    Failed {
        error: String,
    },
}

/// Run the summarization request and build the compacted
/// history. Pure of side effects except the provider call:
/// the caller applies `new_history`/`archive` and persists.
#[allow(clippy::too_many_lines)]
pub async fn attempt_compaction(
    backend: &Arc<Backend>,
    history: &[Message],
    provider_id: &str,
    model: &str,
    force: bool,
) -> CompactionOutcome {
    let config = backend.config.lock().unwrap().clone();
    let settings = &config.compaction;
    if !settings.enabled && !force {
        return CompactionOutcome::NotNeeded { reason: "disabled" };
    }
    let keep = usize::from(settings.keep_last_turns).max(1);
    if !force && harness_core::compaction::turns_since_compaction(history) < keep {
        return CompactionOutcome::NotNeeded {
            reason: "too few new turns",
        };
    }
    let Some(plan) = harness_core::compaction::plan_compaction(history, keep) else {
        return CompactionOutcome::NotNeeded {
            reason: "nothing to compact",
        };
    };
    if !force {
        let probed = backend
            .context_windows
            .lock()
            .unwrap()
            .get(&format!("{provider_id}:{model}"))
            .copied()
            .map(|w| u32::try_from(w).unwrap_or(u32::MAX));
        let window =
            harness_core::compaction::resolve_window(probed, config.general.context_size_cap);
        let threshold = window * usize::from(settings.trigger_percent) / 100;
        if harness_core::estimate_tokens(history) < threshold {
            return CompactionOutcome::NotNeeded {
                reason: "below threshold",
            };
        }
    }
    let (compact_provider_id, compact_model) = if settings.use_active_model {
        (provider_id.to_string(), model.to_string())
    } else {
        match (&settings.compaction_provider_id, &settings.compaction_model) {
            (Some(p), Some(m)) => (p.clone(), m.clone()),
            _ => (provider_id.to_string(), model.to_string()),
        }
    };
    let Some(client) = build_provider(backend, &compact_provider_id) else {
        return CompactionOutcome::Failed {
            error: format!("compaction provider {compact_provider_id} not found"),
        };
    };
    let started = std::time::Instant::now();
    let tokens_before = harness_core::estimate_tokens(history);
    let turn_count = plan
        .archive
        .iter()
        .filter(|m| m.role == harness_core::MessageRole::User)
        .count();
    let toggles = harness_core::compaction::PreserveToggles {
        open_tasks: settings.preserve_open_tasks,
        files_changed: settings.preserve_files_changed,
        decisions: settings.preserve_decisions,
        errors: settings.preserve_errors,
        pending_tool_results: settings.preserve_pending_tool_results,
    };
    let prompt = harness_core::compaction::build_prompt(
        toggles,
        turn_count,
        &harness_core::compaction::serialize_transcript(&plan.archive),
    );
    let mut request = provider::ChatRequest::new(
        compact_model.clone(),
        vec![provider::ChatMessage::user(prompt)],
    );
    request.tools = Vec::new();
    request.thinking = provider::ThinkingLevel::Off;
    let stream = match provider::ChatProvider::chat_stream(&client, request).await {
        Ok(stream) => stream,
        Err(err) => {
            return CompactionOutcome::Failed {
                error: err.to_string(),
            };
        }
    };
    let mut text = String::new();
    let mut failure: Option<String> = None;
    let mut stream = stream;
    while let Some(chunk) = stream.next().await {
        match chunk {
            provider::ChatChunk::Text(fragment) => text.push_str(&fragment),
            provider::ChatChunk::Finish { .. } => break,
            provider::ChatChunk::Error(err) => {
                failure = Some(err.to_string());
                break;
            }
            _ => {}
        }
    }
    if let Some(error) = failure {
        return CompactionOutcome::Failed { error };
    }
    if let Err(err) = harness_core::compaction::validate_summary(&text, settings.max_summary_tokens)
    {
        return CompactionOutcome::Failed { error: err };
    }
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let now = chrono::Utc::now();
    let kept_turn_count = plan
        .keep
        .iter()
        .filter(|m| m.role == harness_core::MessageRole::User)
        .count();
    let mut new_history: Vec<Message> = Vec::new();
    if let Some(previous) = plan.previous_block {
        new_history.push(previous);
    }
    new_history.push(Message::new(
        harness_core::MessageRole::Assistant,
        vec![harness_core::Block::Compaction {
            text: text.clone(),
            compacted_turn_count: turn_count,
            kept_turn_count,
            model: compact_model.clone(),
            tokens_before,
            tokens_after: 0,
            started_at: Some(
                now - chrono::Duration::milliseconds(i64::try_from(duration_ms).unwrap_or(0)),
            ),
            finished_at: Some(now),
            duration_ms: Some(duration_ms),
        }],
    ));
    let keep_len = plan.keep.len();
    new_history.extend(plan.keep);
    let tokens_after = harness_core::estimate_tokens(&new_history);
    let block_index = new_history.len() - keep_len - 1;
    if let Some(harness_core::Block::Compaction {
        tokens_after: slot, ..
    }) = new_history[block_index].blocks.get_mut(0)
    {
        *slot = tokens_after;
    }
    CompactionOutcome::Compacted {
        new_history,
        archive: plan.archive,
        summary: text,
        model: compact_model,
        tokens_before,
        tokens_after,
        duration_ms,
    }
}

/// Compaction hook wired into the loop (Phase 9.5). Guards:
/// one compaction at a time; never mid-stream (the hook only
/// runs between requests); failures record an event and let
/// the uncompacted request proceed (ADR 0006).
pub struct CompactionHookImpl {
    backend: Arc<Backend>,
    provider_id: String,
    model: String,
    archive_sink: Arc<std::sync::Mutex<Vec<Message>>>,
    in_flight: std::sync::Mutex<bool>,
}

#[async_trait::async_trait]
impl harness_core::hooks::CompactionHook for CompactionHookImpl {
    async fn before_request(
        &self,
        messages: &mut Vec<Message>,
        _estimated_tokens: usize,
    ) -> harness_core::hooks::CompactionAction {
        if *self.in_flight.lock().unwrap() {
            return harness_core::hooks::CompactionAction::NotNeeded;
        }
        *self.in_flight.lock().unwrap() = true;
        let outcome = attempt_compaction(
            &self.backend,
            messages,
            &self.provider_id,
            &self.model,
            false,
        )
        .await;
        *self.in_flight.lock().unwrap() = false;
        match outcome {
            CompactionOutcome::Compacted {
                new_history,
                archive,
                ..
            } => {
                self.archive_sink.lock().unwrap().extend(archive);
                *messages = new_history;
                *self.backend.last_compaction_error.lock().unwrap() = None;
                harness_core::hooks::CompactionAction::Compacted
            }
            CompactionOutcome::Failed { error } => {
                tracing::warn!("compaction failed: {error}");
                *self.backend.last_compaction_error.lock().unwrap() = Some(error);
                *self.backend.compaction_failure_count.lock().unwrap() += 1;
                harness_core::hooks::CompactionAction::NotNeeded
            }
            CompactionOutcome::NotNeeded { .. } => harness_core::hooks::CompactionAction::NotNeeded,
        }
    }
}

/// Checkpoint hook: capture workspace state before the first
/// mutating call of a turn (ADR 0010). Capture failures are
/// logged, never fatal to the turn.
pub struct CheckpointCapture {
    backend: Arc<Backend>,
    session_id: Uuid,
    turn: usize,
}

#[async_trait]
impl harness_core::hooks::CheckpointHook for CheckpointCapture {
    async fn before_first_mutation(&self, workspace_root: &std::path::Path) {
        let root = self.backend.global_dir.join("checkpoints");
        let retention = self
            .backend
            .config
            .lock()
            .unwrap()
            .general
            .checkpoint_retention;
        if let Err(err) = git::capture_with_retention(
            workspace_root,
            &root,
            &self.session_id.to_string(),
            self.turn,
            if retention == 0 {
                git::MAX_CHECKPOINTS
            } else {
                retention
            },
        ) {
            tracing::warn!("checkpoint capture failed: {err}");
        }
    }
}

/// Diagnostics hook: detect + run the check command after
/// mutating batches; inject failures into the next request
/// (ADR 0011). Passes are silent.
pub struct DiagnosticsRunner {
    backend: Arc<Backend>,
}

#[async_trait]
impl harness_core::hooks::DiagnosticsHook for DiagnosticsRunner {
    async fn run_diagnostics(&self, workspace_root: &std::path::Path) -> Option<String> {
        let settings = self.backend.config.lock().unwrap().diagnostics.clone();
        if !settings.auto_run {
            return None;
        }
        let command = if let Some(override_cmd) = &settings.command {
            let mut parts = override_cmd.split_whitespace();
            let program = parts.next()?.to_string();
            git::CheckCommand {
                program,
                args: parts.map(str::to_string).collect(),
            }
        } else {
            git::detect(workspace_root)?
        };
        match git::run(workspace_root, &command, settings.timeout_seconds).await {
            Ok(result) => result.failure_text(),
            Err(err) => Some(format!("[Diagnostics error] {err}")),
        }
    }
}

/// Steer source draining the backend's steer queue between
/// tool batches.
pub struct QueueSteer {
    backend: Arc<Backend>,
}

impl SteerSource for QueueSteer {
    fn poll_steer(&self) -> Vec<String> {
        self.backend
            .active
            .lock()
            .unwrap()
            .steer
            .drain(..)
            .collect()
    }
}

fn parse_thinking(level: &str) -> ThinkingLevel {
    match level.to_ascii_lowercase().as_str() {
        "off" => ThinkingLevel::Off,
        "low" => ThinkingLevel::Low,
        "high" => ThinkingLevel::High,
        "max" => ThinkingLevel::Max,
        _ => ThinkingLevel::Medium,
    }
}

/// Build a provider from config, loading the key from the
/// keyring with file fallback (ADR 0004).
fn build_provider(backend: &Backend, provider_id: &str) -> Option<OpenAiCompatibleProvider> {
    let stored = backend
        .config
        .lock()
        .unwrap()
        .providers
        .iter()
        .find(|p| p.id == provider_id)
        .cloned()?;
    let key = store::load_api_key(
        &backend.global.config_file(),
        &store::OsKeyStore,
        provider_id,
    );
    let base_url = stored.base_url.clone().unwrap_or_default();
    OpenAiCompatibleProvider::new(provider::ProviderConfig {
        id: stored.id,
        name: stored.name,
        base_url: base_url.clone(),
        api_key: key,
        headers: stored.headers,
        default_model: stored.default_model,
        thinking_style: stored
            .thinking_style
            .as_deref()
            .and_then(|value| {
                serde_json::from_value::<provider::ThinkingStyle>(serde_json::Value::String(
                    value.to_string(),
                ))
                .ok()
            })
            .unwrap_or_else(|| provider::ThinkingStyle::from_base_url(&base_url)),
    })
    .ok()
}

/// Run one turn (plus any queued follow-ups in order) for a
/// session, streaming events and persisting after each turn.
/// Cancellation stops at the next safe point; what streamed so
/// far is persisted.
#[allow(clippy::too_many_arguments)]
pub async fn run_turn_task(
    backend: Arc<Backend>,
    session_id: Uuid,
    workspace_id: Uuid,
    workspace_root: PathBuf,
    text: String,
    provider_id: String,
    model: String,
    thinking: String,
    attachments: Vec<harness_core::Attachment>,
    channel: Channel<StreamEvent>,
    approval_channel: Channel<ApprovalPrompt>,
    ask_user_channel: Channel<AskUserPrompt>,
    token: CancellationToken,
) {
    let Some(provider) = build_provider(&backend, &provider_id) else {
        let _ = channel.send(StreamEvent::Error {
            message: format!("provider {provider_id} not found"),
        });
        return;
    };
    let Ok(mut session) = backend.sessions.load(workspace_id, session_id) else {
        let _ = channel.send(StreamEvent::Error {
            message: "session not found".to_string(),
        });
        return;
    };
    session.provider_id = Some(provider_id.clone());
    session.model = Some(model.clone());
    let mut history: Vec<Message> = session.messages.clone();
    let sources = harness_core::load_prompt_sources(&backend.global_dir, &workspace_root);
    let registry = backend.tools.lock().unwrap().build_registry();

    let archive_sink: Arc<std::sync::Mutex<Vec<Message>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut pending_text: VecDeque<String> = VecDeque::new();
    pending_text.push_back(text);
    while let Some(user_text) = pending_text.pop_front() {
        let mut hooks = Hooks::new();
        hooks.reporter = Box::new(ChannelReporter::new(channel.clone()));
        hooks.ask_user = Box::new(FrontendAskUser::new(
            backend.clone(),
            ask_user_channel.clone(),
        ));
        hooks.steer = Box::new(QueueSteer {
            backend: backend.clone(),
        });
        hooks.checkpoint = Box::new(CheckpointCapture {
            backend: backend.clone(),
            session_id,
            turn: session.turns.len() + 1,
        });
        hooks.diagnostics = Box::new(DiagnosticsRunner {
            backend: backend.clone(),
        });
        hooks.compaction = Box::new(CompactionHookImpl {
            backend: backend.clone(),
            provider_id: provider_id.clone(),
            model: model.clone(),
            archive_sink: archive_sink.clone(),
            in_flight: std::sync::Mutex::new(false),
        });
        let mut input = TurnInput::new(user_text, model.clone());
        input.attachments = attachments.clone();
        input.thinking = parse_thinking(&thinking);
        let outcome = harness_core::run_turn(
            &provider,
            &harness_core::SessionApprover::new(AutoApproveApprover::new(
                backend.clone(),
                approval_channel.clone(),
            )),
            &registry,
            hooks,
            &{
                let general = backend.config.lock().unwrap().general.clone();
                harness_core::loop_::LoopConfig {
                    secret_detection: general.secret_detection,
                    turn_cap: general.turn_cap.max(1),
                    verification_tool_names: general.verification_tools.into_iter().collect(),
                }
            },
            &workspace_root,
            &sources,
            input,
            &mut history,
            &token,
        )
        .await;
        // Persist what streamed so far, whatever the outcome.
        session
            .archived_messages
            .extend(archive_sink.lock().unwrap().drain(..));
        session.messages = history.clone();
        if let Ok(outcome) = outcome {
            session.record_turn(&outcome.stats);
        }
        let _ = backend.sessions.save(&session);
        // Queue-mode follow-ups run in order after the turn.
        let mut active = backend.active.lock().unwrap();
        while let Some(queued) = active.queued.pop_front() {
            pending_text.push_back(queued);
        }
    }
}
