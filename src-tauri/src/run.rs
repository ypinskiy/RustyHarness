//! Turn execution: build the provider, wire `Hooks` to the
//! frontend (streaming `Channel`, approval and `ask_user`
//! round-trips, steer queue), run the loop, and persist the
//! session after each turn.

use std::{collections::VecDeque, path::PathBuf, sync::Arc};

use async_trait::async_trait;
use harness_core::{
    ApprovalDecision, ApprovalRequest, Approver, CancellationToken, Hooks, LoopConfig, Message,
    TurnInput,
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
        thinking_style: provider::ThinkingStyle::from_base_url(&base_url),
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
        let mut input = TurnInput::new(user_text, model.clone());
        input.attachments = attachments.clone();
        input.thinking = parse_thinking(&thinking);
        let outcome = harness_core::run_turn(
            &provider,
            &harness_core::SessionApprover::new(FrontendApprover::new(
                backend.clone(),
                approval_channel.clone(),
            )),
            &registry,
            hooks,
            &LoopConfig::default(),
            &workspace_root,
            &sources,
            input,
            &mut history,
            &token,
        )
        .await;
        // Persist what streamed so far, whatever the outcome.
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
