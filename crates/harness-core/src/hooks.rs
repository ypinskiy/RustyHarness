//! Loop hooks: extension points wired to real subsystems in later
//! phases (checkpoints Phase 8, diagnostics Phase 8, compaction
//! Phase 9.5, `ask_user`/steer UI Phase 6). Phase 3 defines the
//! traits and no-op implementations so the loop already calls them
//! in the right places.

use std::path::Path;

use async_trait::async_trait;
use chrono::Utc;
use provider::ChatMessage;

use crate::model::Message;

// ---------------------------------------------------------------------------
// Checkpoint — before the first mutating call of a turn (§3.34).
// ---------------------------------------------------------------------------

#[async_trait]
pub trait CheckpointHook: Send + Sync {
    /// Called exactly once per turn, before the first mutating
    /// tool call executes. Read-only-only turns never trigger it.
    async fn before_first_mutation(&self, workspace_root: &Path);

    /// Capture the post-turn side of a checkpoint after all tool calls.
    async fn after_turn(&self, _workspace_root: &Path) {}
}

pub struct NoOpCheckpointHook;

#[async_trait]
impl CheckpointHook for NoOpCheckpointHook {
    async fn before_first_mutation(&self, _workspace_root: &Path) {}
}

// ---------------------------------------------------------------------------
// ask_user — pauses the run, resumes with the answer (§3.18).
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskUserQuestion {
    pub question: String,
    pub kind: QuestionKind,
    pub options: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestionKind {
    Freeform,
    MultipleChoice,
}

/// `None` means the user cancelled: the pending question is
/// discarded and the tool result reports the cancellation.
#[async_trait]
pub trait AskUserHandler: Send + Sync {
    async fn ask(&self, question: &AskUserQuestion) -> Option<String>;
}

/// Auto-answer with a fixed string (headless tests).
pub struct ScriptedAskUser(pub String);

#[async_trait]
impl AskUserHandler for ScriptedAskUser {
    async fn ask(&self, _question: &AskUserQuestion) -> Option<String> {
        Some(self.0.clone())
    }
}

/// Always cancels (tests denial-style handling).
pub struct CancelAskUser;

#[async_trait]
impl AskUserHandler for CancelAskUser {
    async fn ask(&self, _question: &AskUserQuestion) -> Option<String> {
        None
    }
}

// ---------------------------------------------------------------------------
// Steer — inject user messages between batches (§3.33).
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct SteerMessage {
    pub text: String,
    pub attachments: Vec<crate::loop_::Attachment>,
}

pub trait SteerSource: Send + Sync {
    /// Poll for queued steer messages. Called between tool batches,
    /// never mid-stream. Returned messages are appended with
    /// `steered: true` and included in the next model request.
    fn poll_steer(&self) -> Vec<SteerMessage>;
}

pub struct NoSteer;

impl SteerSource for NoSteer {
    fn poll_steer(&self) -> Vec<SteerMessage> {
        Vec::new()
    }
}

// ---------------------------------------------------------------------------
// Diagnostics — after each mutating batch (§3.27).
// ---------------------------------------------------------------------------

#[async_trait]
pub trait DiagnosticsHook: Send + Sync {
    /// Run checks; return failure text to inject into the next
    /// model request, or `None` when clean/no checks apply.
    async fn run_diagnostics(&self, workspace_root: &Path) -> Option<String>;
}

pub struct NoOpDiagnostics;

#[async_trait]
impl DiagnosticsHook for NoOpDiagnostics {
    async fn run_diagnostics(&self, _workspace_root: &Path) -> Option<String> {
        None
    }
}

// ---------------------------------------------------------------------------
// Compaction — checked before each model request (§3.13, Phase 9.5).
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompactionAction {
    /// Proceed with the request as-is.
    NotNeeded,
    /// The hook compacted history itself; the loop should rebuild
    /// the request from the (now compacted) session messages.
    Compacted,
}

#[async_trait::async_trait]
pub trait CompactionHook: Send + Sync {
    /// Decide whether `messages` needs compaction before the next
    /// request, rewriting `messages` in place when it compacts.
    /// Phase 9.5 implements the real engine; until then
    /// [`NoOpCompaction`] returns `NotNeeded` — the check point
    /// already lives in the loop, not bolted on later.
    async fn before_request(
        &self,
        messages: &mut Vec<Message>,
        estimated_tokens: usize,
    ) -> CompactionAction;
}

pub struct NoOpCompaction;

#[async_trait::async_trait]
impl CompactionHook for NoOpCompaction {
    async fn before_request(
        &self,
        _messages: &mut Vec<Message>,
        _estimated_tokens: usize,
    ) -> CompactionAction {
        CompactionAction::NotNeeded
    }
}

/// Streaming progress events for the UI (PLAN §3.15). Every
/// event for a timed block carries `started_at`; the finishing
/// event carries `duration_ms`.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamEvent {
    UserMessage {
        message: crate::model::Message,
    },
    TextDelta {
        message_id: String,
        text: String,
        started_at: chrono::DateTime<Utc>,
    },
    ThinkingDelta {
        message_id: String,
        text: String,
        started_at: chrono::DateTime<Utc>,
    },
    ToolCallStarted {
        message_id: String,
        id: String,
        tool: String,
        args: serde_json::Value,
        tool_version: Option<String>,
        started_at: chrono::DateTime<Utc>,
    },
    ToolCallFinished {
        message_id: String,
        id: String,
        status: crate::model::ToolCallStatus,
        result: String,
        is_error: bool,
        redacted: bool,
        duration_ms: u64,
        finished_at: chrono::DateTime<Utc>,
    },
    TurnDone {
        status: String,
        stats: crate::loop_::TurnStats,
    },
    Error {
        message: String,
    },
}

/// Sink for [`StreamEvent`]s. The Tauri shell forwards events
/// over a `Channel`; headless runs use the no-op default.
pub trait StreamReporter: Send + Sync {
    fn report(&self, event: StreamEvent);
}

pub struct NoOpReporter;

impl StreamReporter for NoOpReporter {
    fn report(&self, _event: StreamEvent) {}
}

/// All loop hooks bundled. [`default_hooks`] gives the no-op set;
/// tests and later phases replace individual fields.
pub struct Hooks {
    pub checkpoint: Box<dyn CheckpointHook>,
    pub ask_user: Box<dyn AskUserHandler>,
    pub steer: Box<dyn SteerSource>,
    pub diagnostics: Box<dyn DiagnosticsHook>,
    pub compaction: Box<dyn CompactionHook>,
    pub reporter: Box<dyn StreamReporter>,
}

impl Hooks {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl Default for Hooks {
    fn default() -> Self {
        Self {
            checkpoint: Box::new(NoOpCheckpointHook),
            ask_user: Box::new(CancelAskUser),
            steer: Box::new(NoSteer),
            diagnostics: Box::new(NoOpDiagnostics),
            compaction: Box::new(NoOpCompaction),
            reporter: Box::new(NoOpReporter),
        }
    }
}

// ---------------------------------------------------------------------------
// Verification gate — test confirmation before the final answer (§3.19).
// ---------------------------------------------------------------------------

/// Whether the turn has confirmed its work. `NotApplicable` for
/// pure Q&A turns (no mutations).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerificationStatus {
    NotApplicable,
    Verified,
    Unverified,
}

/// A verification follow-up was issued (at most once per turn).
pub const VERIFICATION_FOLLOWUP: &str = "Before finishing: you changed files this turn but have not run any build or test. Run the appropriate build/test command, or state explicitly that tests were not run and why.";

/// Provider-message conversion lives here so hooks that inject
/// feedback can share it with the loop.
#[must_use]
pub fn to_provider_message(message: &Message) -> Option<ChatMessage> {
    use crate::model::{Block, MessageRole};
    match message.role {
        MessageRole::System => Some(ChatMessage::system(
            message
                .blocks
                .iter()
                .filter_map(|b| match b {
                    Block::Text { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n"),
        )),
        MessageRole::User => Some(ChatMessage::user(
            message
                .blocks
                .iter()
                .filter_map(|b| match b {
                    Block::Text { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n"),
        )),
        MessageRole::Assistant => {
            let mut msg = ChatMessage::assistant(
                message
                    .blocks
                    .iter()
                    .filter_map(|b| match b {
                        Block::Text { text, .. } => Some(text.clone()),
                        // Compaction summaries must reach the model
                        // (ADR 0006); without this the summary is
                        // transcript-only and context is lost.
                        Block::Compaction { text, .. } => {
                            Some(format!("[Compaction summary]\n{text}"))
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
            for block in &message.blocks {
                if let Block::ToolCall { id, tool, args, .. } = block {
                    msg.tool_calls.push(provider::ToolCall {
                        id: id.clone(),
                        name: tool.clone(),
                        arguments: args.to_string(),
                    });
                }
            }
            Some(msg)
        }
        MessageRole::Tool => {
            let first = message.blocks.first();
            let (id, content) = match first {
                Some(Block::ToolResult {
                    tool_call_id,
                    content,
                    ..
                }) => (tool_call_id.clone(), content.clone()),
                _ => (String::new(), String::new()),
            };
            Some(ChatMessage::tool(id, content))
        }
    }
}
