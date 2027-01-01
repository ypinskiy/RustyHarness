//! Turn execution: build the provider, wire `Hooks` to the
//! frontend (streaming `Channel`, approval and `ask_user`
//! round-trips, steer queue), run the loop, and persist the
//! session after each turn.

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::Arc,
};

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
    workspace_id: Uuid,
}

impl AutoApproveApprover {
    #[must_use]
    pub fn new(
        backend: Arc<Backend>,
        channel: Channel<ApprovalPrompt>,
        workspace_id: Uuid,
    ) -> Self {
        Self {
            backend,
            channel,
            workspace_id,
        }
    }
}

#[async_trait]
impl Approver for AutoApproveApprover {
    async fn approve(&self, request: &ApprovalRequest) -> ApprovalDecision {
        let global_auto_approve = self
            .backend
            .config
            .lock()
            .unwrap()
            .general
            .auto_approve_tools;
        let workspace_auto_approve = self
            .backend
            .workspaces
            .lock()
            .unwrap()
            .get(self.workspace_id)
            .and_then(|entry| entry.tool_policies.get(&request.tool))
            .and_then(|policy| policy.auto_approve);
        if workspace_auto_approve.unwrap_or(global_auto_approve) {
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
    pub diff: Option<String>,
}

fn approval_args(backend: &Backend, args: &serde_json::Value) -> serde_json::Value {
    if backend.config.lock().unwrap().general.secret_detection {
        harness_core::secrets::redact_json_secrets(args)
    } else {
        args.clone()
    }
}

fn redact_text(backend: &Backend, text: &str) -> String {
    if backend.config.lock().unwrap().general.secret_detection {
        harness_core::secrets::detect_and_redact(text).0
    } else {
        text.to_string()
    }
}

fn approval_diff(backend: &Backend, diff: Option<String>) -> Option<String> {
    diff.map(|text| redact_text(backend, &text))
}

fn preview_file_diff(workspace_root: &Path, request: &ApprovalRequest) -> Option<String> {
    if request.tool != "write" && request.tool != "edit" {
        return None;
    }
    let relative = request.args.get("path")?.as_str()?;
    if Path::new(relative).is_absolute() {
        return None;
    }
    let candidate = skills::paths::confined_path(workspace_root, Path::new(relative), true).ok()?;
    let before = match std::fs::read_to_string(&candidate) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(_) => return None,
    };
    let after = if request.tool == "write" {
        request.args.get("content")?.as_str()?.to_string()
    } else {
        let old = request.args.get("old_text")?.as_str()?;
        let new = request.args.get("new_text")?.as_str()?;
        if before.matches(old).count() != 1 {
            return None;
        }
        before.replacen(old, new, 1)
    };
    let diff = similar::TextDiff::from_lines(&before, &after);
    Some(
        diff.unified_diff()
            .context_radius(3)
            .header(&format!("a/{relative}"), &format!("b/{relative}"))
            .to_string(),
    )
}

#[async_trait]
impl Approver for FrontendApprover {
    async fn approve(&self, request: &ApprovalRequest) -> ApprovalDecision {
        let id = Uuid::new_v4().to_string();
        let (tx, rx) = oneshot::channel();
        let prompt_args = approval_args(&self.backend, &request.args);
        {
            let mut pending = self.backend.pending.lock().unwrap();
            pending.approvals.insert(id.clone(), tx);
            let mut prompt_request = request.clone();
            prompt_request.args = prompt_args.clone();
            pending.active_approval = Some((id.clone(), prompt_request));
        }
        let workspace_root = {
            let active = self.backend.active.lock().unwrap();
            active.workspace_id.and_then(|workspace_id| {
                self.backend
                    .workspaces
                    .lock()
                    .unwrap()
                    .get(workspace_id)
                    .map(|entry| entry.path.clone())
            })
        };
        let diff = approval_diff(
            &self.backend,
            workspace_root
                .as_deref()
                .and_then(|root| preview_file_diff(root, request)),
        );
        let _ = self.channel.send(ApprovalPrompt {
            id,
            tool: request.tool.clone(),
            args: prompt_args.clone(),
            side_effects: format!("{:?}", request.side_effects),
            diff,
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
        let prompt_question = AskUserQuestion {
            question: redact_text(&self.backend, &question.question),
            kind: question.kind,
            options: question
                .options
                .iter()
                .map(|option| redact_text(&self.backend, option))
                .collect(),
        };
        {
            let mut pending = self.backend.pending.lock().unwrap();
            pending.ask_user.insert(id.clone(), tx);
            pending.active_ask = Some((id.clone(), prompt_question.clone()));
        }
        let _ = self.channel.send(AskUserPrompt {
            id,
            question: prompt_question.question,
            kind: format!("{:?}", prompt_question.kind),
            options: prompt_question.options,
        });
        rx.await.ok().flatten()
    }
}

/// Result of a compaction attempt (Phase 9.5).
#[allow(dead_code)]
pub enum CompactionOutcome {
    Compacted {
        new_history: Vec<Message>,
        archive_batch: store::ArchiveBatch,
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
    system_prompt: &str,
    force: bool,
) -> CompactionOutcome {
    let config = backend.config.lock().unwrap().clone();
    let settings = &config.compaction;
    let tokenizer = harness_core::TokenizerKind::from_setting(&config.general.tokenizer, model);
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
        let window = effective_context_window(backend, provider_id, model);
        let threshold = window * usize::from(settings.trigger_percent) / 100;
        if harness_core::prompt::estimate_tokens_with_system(system_prompt, history, tokenizer)
            < threshold
        {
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
            _ => {
                return CompactionOutcome::Failed {
                    error: "dedicated compaction provider and model must both be configured"
                        .to_string(),
                };
            }
        }
    };
    let Some(client) = build_provider(backend, &compact_provider_id) else {
        return CompactionOutcome::Failed {
            error: format!("compaction provider {compact_provider_id} not found"),
        };
    };
    let started = std::time::Instant::now();
    let tokens_before =
        harness_core::prompt::estimate_tokens_with_system(system_prompt, history, tokenizer);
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
    request.max_tokens = Some(settings.max_summary_tokens);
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
    let compaction_message = Message::new(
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
    );
    let archive_batch = store::ArchiveBatch {
        compaction_message_id: compaction_message.id.clone(),
        messages: plan.archive.clone(),
    };
    new_history.push(compaction_message);
    let keep_len = plan.keep.len();
    new_history.extend(plan.keep);
    let tokens_after =
        harness_core::prompt::estimate_tokens_with_system(system_prompt, &new_history, tokenizer);
    let block_index = new_history.len() - keep_len - 1;
    if let Some(harness_core::Block::Compaction {
        tokens_after: slot, ..
    }) = new_history[block_index].blocks.get_mut(0)
    {
        *slot = tokens_after;
    }
    CompactionOutcome::Compacted {
        new_history,
        archive_batch,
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
    archive_sink: Arc<std::sync::Mutex<Vec<store::ArchiveBatch>>>,
    system_prompt: String,
    in_flight: std::sync::atomic::AtomicBool,
}

#[async_trait::async_trait]
impl harness_core::hooks::CompactionHook for CompactionHookImpl {
    async fn before_request(
        &self,
        messages: &mut Vec<Message>,
        _estimated_tokens: usize,
    ) -> harness_core::hooks::CompactionAction {
        if self
            .in_flight
            .swap(true, std::sync::atomic::Ordering::AcqRel)
        {
            return harness_core::hooks::CompactionAction::NotNeeded;
        }
        let outcome = attempt_compaction(
            &self.backend,
            messages,
            &self.provider_id,
            &self.model,
            &self.system_prompt,
            false,
        )
        .await;
        self.in_flight
            .store(false, std::sync::atomic::Ordering::Release);
        match outcome {
            CompactionOutcome::Compacted {
                new_history,
                archive_batch,
                ..
            } => {
                self.archive_sink.lock().unwrap().push(archive_batch);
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
    checkpoint_dir: std::sync::Mutex<Option<PathBuf>>,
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
        match git::capture_with_retention(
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
            Ok(checkpoint) => {
                *self.checkpoint_dir.lock().unwrap() =
                    Some(root.join(self.session_id.to_string()).join(checkpoint.id));
            }
            Err(err) => tracing::warn!("checkpoint capture failed: {err}"),
        }
    }

    async fn after_turn(&self, workspace_root: &std::path::Path) {
        let dir = self.checkpoint_dir.lock().unwrap().clone();
        let Some(dir) = dir else {
            return;
        };
        if dir.join("post/manifest.json").exists() {
            return;
        }
        if let Err(err) = git::finalize_checkpoint(workspace_root, &dir) {
            tracing::warn!("checkpoint finalization failed: {err}");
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
            Ok(result) => result.failure_text_with_warnings(settings.include_warnings),
            Err(err) => Some(format!("[Diagnostics error] {err}")),
        }
    }
}

/// Steer source draining the backend's steer queue between
/// tool batches.
pub struct QueueSteer {
    backend: Arc<Backend>,
    run_id: Uuid,
}

impl SteerSource for QueueSteer {
    fn poll_steer(&self) -> Vec<harness_core::hooks::SteerMessage> {
        let mut active = self.backend.active.lock().unwrap();
        if active.run_id != Some(self.run_id) {
            return Vec::new();
        }
        active.steer.drain(..).collect()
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

fn capability_key(provider_id: &str, model: &str) -> String {
    format!("{provider_id}:{model}")
}

/// Return probed capabilities with the user's per-model overrides applied.
pub fn effective_capabilities(
    backend: &Backend,
    provider_id: &str,
    model: &str,
) -> provider::ModelCapabilities {
    let key = capability_key(provider_id, model);
    let stored = backend
        .model_capabilities
        .lock()
        .unwrap()
        .get(&key)
        .cloned()
        .unwrap_or_default();
    let overrides = backend
        .config
        .lock()
        .unwrap()
        .model_overrides
        .get(&key)
        .cloned()
        .unwrap_or_default();
    let info = provider::ModelInfo {
        id: model.to_string(),
        context_window: stored.context_window,
        capabilities: stored,
    };
    provider::apply_overrides(&info, &overrides).capabilities
}

/// Resolve the context window shown by the UI and used by compaction.
pub fn effective_context_window(backend: &Backend, provider_id: &str, model: &str) -> usize {
    let general_cap = backend.config.lock().unwrap().general.context_size_cap;
    let capabilities = effective_capabilities(backend, provider_id, model);
    let mut window = capabilities
        .context_window
        .map_or(harness_core::compaction::DEFAULT_CONTEXT_WINDOW, |value| {
            value as usize
        });
    if general_cap > 0 {
        window = window.min(general_cap as usize);
    }
    window
}

fn is_active_run(backend: &Backend, run_id: Uuid) -> bool {
    backend.active.lock().unwrap().run_id == Some(run_id)
}

struct RunGuard {
    backend: Arc<Backend>,
    run_id: Uuid,
}

impl RunGuard {
    fn new(backend: Arc<Backend>, run_id: Uuid) -> Self {
        Self { backend, run_id }
    }
}

impl Drop for RunGuard {
    fn drop(&mut self) {
        let mut active = self.backend.active.lock().unwrap();
        if active.run_id == Some(self.run_id) {
            active.token = None;
            active.workspace_id = None;
            active.session_id = None;
            active.run_id = None;
            active.queued.clear();
            active.steer.clear();
        }
        drop(active);
        let mut pending = self.backend.pending.lock().unwrap();
        if pending.run_id == Some(self.run_id) {
            pending.clear_all();
            pending.run_id = None;
        }
    }
}

fn todo_state_for_session(
    session: &store::Session,
    history: &[Message],
) -> Vec<harness_core::TodoItem> {
    // Todo snapshots live in tool-result details. Include archived
    // messages so compaction cannot reset the active branch's list.
    let archived = if session.archived_messages.is_empty() {
        session
            .archive_batches
            .iter()
            .flat_map(|batch| batch.messages.iter().cloned())
            .collect::<Vec<_>>()
    } else {
        session.archived_messages.clone()
    };
    let messages = archived
        .into_iter()
        .chain(history.iter().cloned())
        .collect::<Vec<_>>();
    harness_core::todo::state_from_messages(&messages)
}

/// Run one turn (plus any queued follow-ups in order) for a
/// session, streaming events and persisting after each turn.
/// Cancellation stops at the next safe point; what streamed so
/// far is persisted.
#[allow(clippy::too_many_arguments, clippy::too_many_lines)]
pub async fn run_turn_task(
    backend: Arc<Backend>,
    run_id: Uuid,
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
    let _guard = RunGuard::new(backend.clone(), run_id);
    let _run_permit = backend.run_lock.lock().await;
    if token.is_cancelled() || !is_active_run(&backend, run_id) {
        return;
    }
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
    if let Err(err) = skills::seed_project_files(&workspace_root) {
        let _ = channel.send(StreamEvent::Error {
            message: format!("could not seed project files: {err}"),
        });
        return;
    }
    session.provider_id = Some(provider_id.clone());
    session.model = Some(model.clone());
    let mut history: Vec<Message> = session.messages.clone();
    let general = backend.config.lock().unwrap().general.clone();
    // The setting is a token/window cap, while the prompt loader uses
    // a byte budget. Use the crate's bounded default when uncapped and
    // a chars-per-token estimate when a cap is explicitly configured.
    let context_window = effective_context_window(&backend, &provider_id, &model);
    let context_budget = if general.context_size_cap == 0 {
        skills::DEFAULT_CONTEXT_BUDGET_BYTES
    } else {
        context_window.saturating_mul(4)
    };
    let file_cap = harness_core::prompt::DEFAULT_FILE_CAP_CHARS.min(context_budget);
    let sources = harness_core::prompt::load_prompt_sources_with_limits(
        &backend.global_dir,
        &workspace_root,
        context_budget,
        file_cap,
    );
    let mut registry = harness_core::ToolRegistry::new();
    let workspace_policies = backend
        .workspaces
        .lock()
        .unwrap()
        .get(workspace_id)
        .map(|entry| entry.tool_policies.clone())
        .unwrap_or_default();
    let load_skill_enabled = workspace_policies
        .get("load_skill")
        .and_then(|policy| policy.enabled)
        .unwrap_or(true);
    if load_skill_enabled && let Some(skill_registry) = sources.skill_registry.clone() {
        registry.register(Arc::new(harness_core::LoadSkillTool::new(Arc::new(
            harness_core::SkillsProvider(skill_registry),
        ))));
    }
    registry.extend(
        backend
            .tools
            .lock()
            .unwrap()
            .build_registry_with_policies(&workspace_policies),
    );

    let approval_state = {
        let mut approvals = backend.session_approvals.lock().unwrap();
        approvals
            .entry((workspace_id, session_id))
            .or_insert_with(|| Arc::new(std::sync::Mutex::new(std::collections::HashSet::new())))
            .clone()
    };
    let approver = harness_core::SessionApprover::with_shared_state(
        AutoApproveApprover::new(backend.clone(), approval_channel.clone(), workspace_id),
        approval_state,
    );

    let archive_sink: Arc<std::sync::Mutex<Vec<store::ArchiveBatch>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut pending_text: VecDeque<harness_core::hooks::SteerMessage> = VecDeque::new();
    pending_text.push_back(harness_core::hooks::SteerMessage { text, attachments });
    while let Some(pending_message) = pending_text.pop_front() {
        if token.is_cancelled() || !is_active_run(&backend, run_id) {
            break;
        }
        let user_text = pending_message.text;
        let attachments = pending_message.attachments;
        let mut hooks = Hooks::new();
        hooks.reporter = Box::new(ChannelReporter::new(channel.clone()));
        hooks.ask_user = Box::new(FrontendAskUser::new(
            backend.clone(),
            ask_user_channel.clone(),
        ));
        hooks.steer = Box::new(QueueSteer {
            backend: backend.clone(),
            run_id,
        });
        hooks.checkpoint = Box::new(CheckpointCapture {
            backend: backend.clone(),
            session_id,
            turn: session.turns.len() + 1,
            checkpoint_dir: std::sync::Mutex::new(None),
        });
        hooks.diagnostics = Box::new(DiagnosticsRunner {
            backend: backend.clone(),
        });
        hooks.compaction = Box::new(CompactionHookImpl {
            backend: backend.clone(),
            provider_id: provider_id.clone(),
            model: model.clone(),
            archive_sink: archive_sink.clone(),
            system_prompt: harness_core::build_system_prompt(&sources),
            in_flight: std::sync::atomic::AtomicBool::new(false),
        });
        let mut input = TurnInput::new(user_text, model.clone());
        input.todo_items = Some(todo_state_for_session(&session, &history));
        input.attachments = attachments;
        input.thinking = parse_thinking(&thinking);
        input.tokenizer = harness_core::TokenizerKind::from_setting(&general.tokenizer, &model);
        let capabilities = effective_capabilities(&backend, &provider_id, &model);
        input.supports_tools = capabilities.supports_tools.unwrap_or(true);
        input.supports_reasoning = capabilities.supports_reasoning.unwrap_or(false);
        let outcome = harness_core::run_turn(
            &provider,
            &approver,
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
        let archive_batches = archive_sink.lock().unwrap().drain(..).collect::<Vec<_>>();
        for batch in &archive_batches {
            session
                .archived_messages
                .extend(batch.messages.iter().cloned());
        }
        session.archive_batches.extend(archive_batches);
        session.messages = history.clone();
        if let Ok(outcome) = outcome {
            session.record_turn(&outcome.stats);
        }
        // The run lock is held for this entire task, so this is the
        // only session writer at this point. A successor cannot load or
        // save until this partial state has been persisted.
        if let Err(err) = backend.sessions.save(&session) {
            tracing::warn!("failed to persist session {session_id}: {err}");
            let _ = channel.send(StreamEvent::Error {
                message: format!("could not save session: {err}"),
            });
        }
        // Queue-mode follow-ups run in order after the turn.
        let mut active = backend.active.lock().unwrap();
        if active.run_id == Some(run_id) && !token.is_cancelled() {
            while let Some(queued) = active.queued.pop_front() {
                pending_text.push_back(queued);
            }
        } else {
            pending_text.clear();
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tools::SideEffects;

    fn request(tool: &str, args: serde_json::Value) -> ApprovalRequest {
        ApprovalRequest {
            tool: tool.to_string(),
            args,
            side_effects: SideEffects::Mutating,
        }
    }

    #[test]
    fn todo_state_includes_archived_messages() {
        let mut session = store::Session::new(Uuid::new_v4());
        let archived = harness_core::todo::execute_todo(
            &serde_json::json!({
                "action": "write",
                "todos": [{"id": "archived", "content": "before compaction"}]
            }),
            &[],
        );
        session.archived_messages = vec![harness_core::Message::new(
            harness_core::MessageRole::Tool,
            vec![harness_core::Block::ToolResult {
                tool_call_id: "archived-call".to_string(),
                tool: "todo".to_string(),
                content: archived.content,
                is_error: false,
                redacted: false,
                details: archived.details,
            }],
        )];
        assert_eq!(
            todo_state_for_session(&session, &[]),
            vec![harness_core::TodoItem {
                id: "archived".to_string(),
                content: "before compaction".to_string(),
                status: harness_core::TodoStatus::Pending,
                priority: harness_core::TodoPriority::Medium,
            }]
        );

        let current = harness_core::todo::execute_todo(
            &serde_json::json!({
                "action": "write",
                "todos": [{"id": "current", "content": "after compaction"}]
            }),
            &[],
        );
        let current_message = harness_core::Message::new(
            harness_core::MessageRole::Tool,
            vec![harness_core::Block::ToolResult {
                tool_call_id: "current-call".to_string(),
                tool: "todo".to_string(),
                content: current.content,
                is_error: false,
                redacted: false,
                details: current.details,
            }],
        );
        assert_eq!(
            todo_state_for_session(&session, &[current_message])[0].id,
            "current"
        );
    }

    #[test]
    fn write_and_edit_previews_are_unified_diffs() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("a.txt"), "old\n").unwrap();
        let write = request(
            "write",
            serde_json::json!({"path": "a.txt", "content": "new\n"}),
        );
        let diff = preview_file_diff(root.path(), &write).unwrap();
        assert!(diff.contains("-old"), "{diff}");
        assert!(diff.contains("+new"), "{diff}");
        let edit = request(
            "edit",
            serde_json::json!({"path": "a.txt", "old_text": "old", "new_text": "new"}),
        );
        assert!(preview_file_diff(root.path(), &edit).is_some());
    }

    #[cfg(unix)]
    #[test]
    fn preview_rejects_symlink_escape() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), root.path().join("link")).unwrap();
        let request = request(
            "write",
            serde_json::json!({"path": "link/secret.txt", "content": "bad"}),
        );
        assert!(preview_file_diff(root.path(), &request).is_none());
    }
}
