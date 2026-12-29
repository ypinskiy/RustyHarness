//! Agent-loop tests: scripted mock provider + fake tools in a
//! temp workspace. The fake tools prove the harness itself adds
//! no special-casing — it executes whatever the registry holds.

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use async_trait::async_trait;
use futures_util::stream;
use harness_core::approval::{AutoApproveApprover, DenyAllApprover};
use harness_core::hooks::{
    AskUserHandler, AskUserQuestion, CheckpointHook, CompactionAction, CompactionHook,
    VerificationStatus,
};
use harness_core::{
    Block, CancellationToken, Hooks, LoadSkillTool, LoopConfig, Message, MessageRole,
    PromptSources, SkillProvider, Tool, ToolContext, ToolOutput, ToolRegistry, TurnInput,
    TurnStatus, run_turn,
};
use provider::{
    ChatChunk, ChatProvider, ChatRequest, ChatStream, FinishReason, ProviderError, ToolCallDelta,
    Usage,
};
use serde_json::{Value, json};
use tools::SideEffects;

// ---------------------------------------------------------------------------
// Scripted provider
// ---------------------------------------------------------------------------

struct ScriptedProvider {
    responses: Mutex<VecDeque<Vec<ChatChunk>>>,
    requests: Mutex<Vec<ChatRequest>>,
    cancel_on_chunk: Option<(usize, CancellationToken)>,
}

impl ScriptedProvider {
    fn new(responses: Vec<Vec<ChatChunk>>) -> Self {
        Self {
            responses: Mutex::new(responses.into()),
            requests: Mutex::new(Vec::new()),
            cancel_on_chunk: None,
        }
    }

    fn with_cancel(mut self, chunk_index: usize, token: CancellationToken) -> Self {
        self.cancel_on_chunk = Some((chunk_index, token));
        self
    }
}

#[async_trait]
impl ChatProvider for ScriptedProvider {
    async fn list_models(&self) -> provider::Result<Vec<provider::ModelInfo>> {
        Ok(Vec::new())
    }

    async fn test_connection(&self) -> provider::Result<()> {
        Ok(())
    }

    async fn chat_stream(&self, request: ChatRequest) -> provider::Result<ChatStream> {
        self.requests.lock().unwrap().push(request);
        let chunks = self
            .responses
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_default();
        let (cancel_at, token) = match &self.cancel_on_chunk {
            Some((at, t)) => (*at, t.clone()),
            None => (usize::MAX, CancellationToken::new()),
        };
        let stream = stream::iter(chunks.into_iter().enumerate().map(move |(i, chunk)| {
            if i == cancel_at {
                token.cancel();
            }
            chunk
        }));
        Ok(Box::pin(stream))
    }
}

// ---------------------------------------------------------------------------
// Fake tools (workspace-confined, like real folder tools must be)
// ---------------------------------------------------------------------------

fn confine(workspace: &Path, relative: &str) -> Option<PathBuf> {
    let joined = workspace.join(relative);
    let normalized = joined.components().collect::<PathBuf>();
    if relative.split('/').any(|part| part == "..") {
        return None;
    }
    Some(normalized)
}

struct ReadFileTool;
#[async_trait]
impl Tool for ReadFileTool {
    fn name(&self) -> &'static str {
        "read_file"
    }
    fn description(&self) -> &'static str {
        "Read a workspace file"
    }
    fn args_schema(&self) -> Value {
        json!({"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]})
    }
    fn side_effects(&self) -> SideEffects {
        SideEffects::ReadOnly
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    async fn execute(&self, args: Value, ctx: &ToolContext) -> tools::Result<ToolOutput> {
        let path = args["path"].as_str().unwrap_or_default();
        let Some(full) = confine(&ctx.workspace_root, path) else {
            return Ok(ToolOutput::error(format!("Path escapes workspace: {path}")));
        };
        match std::fs::read_to_string(&full) {
            Ok(content) => Ok(ToolOutput::ok(content)),
            Err(err) => Ok(ToolOutput::error(format!("Cannot read {path}: {err}"))),
        }
    }
}

struct WriteFileTool;
#[async_trait]
impl Tool for WriteFileTool {
    fn name(&self) -> &'static str {
        "write_file"
    }
    fn description(&self) -> &'static str {
        "Write a workspace file"
    }
    fn args_schema(&self) -> Value {
        json!({"type": "object", "properties": {"path": {"type": "string"}, "content": {"type": "string"}}, "required": ["path", "content"]})
    }
    fn side_effects(&self) -> SideEffects {
        SideEffects::Mutating
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    async fn execute(&self, args: Value, ctx: &ToolContext) -> tools::Result<ToolOutput> {
        let path = args["path"].as_str().unwrap_or_default();
        let Some(full) = confine(&ctx.workspace_root, path) else {
            return Ok(ToolOutput::error(format!("Path escapes workspace: {path}")));
        };
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).map_err(|e| tools::ToolError::io("mkdir", e))?;
        }
        std::fs::write(&full, args["content"].as_str().unwrap_or_default())
            .map_err(|e| tools::ToolError::io("write file", e))?;
        Ok(ToolOutput::ok(format!("Wrote {path}")))
    }
}

struct FakeShellTool;
#[async_trait]
impl Tool for FakeShellTool {
    fn name(&self) -> &'static str {
        "shell"
    }
    fn description(&self) -> &'static str {
        "Run a command (fake)"
    }
    fn args_schema(&self) -> Value {
        json!({"type": "object", "properties": {"command": {"type": "string"}}, "required": ["command"]})
    }
    fn side_effects(&self) -> SideEffects {
        SideEffects::Mutating
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    async fn execute(&self, args: Value, _ctx: &ToolContext) -> tools::Result<ToolOutput> {
        Ok(ToolOutput::ok(format!(
            "ran: {}",
            args["command"].as_str().unwrap_or_default()
        )))
    }
}

struct FailingTool;
#[async_trait]
impl Tool for FailingTool {
    fn name(&self) -> &'static str {
        "flaky"
    }
    fn description(&self) -> &'static str {
        "Always fails"
    }
    fn args_schema(&self) -> Value {
        json!({"type": "object"})
    }
    fn side_effects(&self) -> SideEffects {
        SideEffects::ReadOnly
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    async fn execute(&self, _args: Value, _ctx: &ToolContext) -> tools::Result<ToolOutput> {
        Ok(ToolOutput::error("boom: simulated tool failure"))
    }
}

struct SlowReadTool;
#[async_trait]
impl Tool for SlowReadTool {
    fn name(&self) -> &'static str {
        "slow_read"
    }
    fn description(&self) -> &'static str {
        "Slow read-only tool"
    }
    fn args_schema(&self) -> Value {
        json!({"type": "object"})
    }
    fn side_effects(&self) -> SideEffects {
        SideEffects::ReadOnly
    }
    fn version(&self) -> &'static str {
        "0.1.0"
    }
    async fn execute(&self, _args: Value, _ctx: &ToolContext) -> tools::Result<ToolOutput> {
        tokio::time::sleep(Duration::from_millis(120)).await;
        Ok(ToolOutput::ok("slow"))
    }
}

struct FakeSkills;
impl SkillProvider for FakeSkills {
    fn load(&self, name: &str) -> Option<String> {
        (name == "rust-tests").then(|| "Write idiomatic Rust tests.".to_string())
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn text_response(parts: &[&str]) -> Vec<ChatChunk> {
    let mut chunks: Vec<ChatChunk> = parts
        .iter()
        .map(|p| ChatChunk::Text((*p).to_string()))
        .collect();
    chunks.push(ChatChunk::Finish {
        reason: FinishReason::Stop,
        usage: Some(Usage {
            prompt_tokens: 10,
            completion_tokens: 5,
            total_tokens: Some(15),
        }),
    });
    chunks
}

fn tool_call_response(id: &str, name: &str, args: &str) -> Vec<ChatChunk> {
    vec![
        ChatChunk::ToolCallDelta(ToolCallDelta {
            index: 0,
            id: Some(id.to_string()),
            name: Some(name.to_string()),
            arguments_fragment: args.to_string(),
        }),
        ChatChunk::Finish {
            reason: FinishReason::ToolCalls,
            usage: None,
        },
    ]
}

fn registry_with(tools: Vec<Arc<dyn Tool>>) -> ToolRegistry {
    let mut registry = ToolRegistry::new();
    for tool in tools {
        assert!(
            registry.register(tool),
            "duplicate tool name in test registry"
        );
    }
    registry
}

fn base_registry() -> ToolRegistry {
    registry_with(vec![
        Arc::new(ReadFileTool),
        Arc::new(WriteFileTool),
        Arc::new(FakeShellTool),
        Arc::new(FailingTool),
    ])
}

async fn run(
    provider: &ScriptedProvider,
    approver: &impl harness_core::approval::Approver,
    registry: &ToolRegistry,
    workspace: &Path,
    token: &CancellationToken,
) -> harness_core::TurnOutcome {
    let mut history = Vec::new();
    run_turn(
        provider,
        approver,
        registry,
        Hooks::new(),
        &LoopConfig::default(),
        workspace,
        &PromptSources::new(),
        TurnInput::new("do the task", "test-model"),
        &mut history,
        token,
    )
    .await
    .expect("turn runs")
}

fn tool_results(history: &[Message]) -> Vec<&Block> {
    history
        .iter()
        .flat_map(|m| m.blocks.iter())
        .filter(|b| matches!(b, Block::ToolResult { .. }))
        .collect()
}

struct RecordingCheckpoint(Arc<AtomicUsize>);

#[async_trait]
impl CheckpointHook for RecordingCheckpoint {
    async fn before_first_mutation(&self, _workspace_root: &Path) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

struct CountingCompaction(Arc<AtomicUsize>);

#[async_trait]
impl CompactionHook for CountingCompaction {
    async fn before_request(
        &self,
        _messages: &mut Vec<Message>,
        _estimated_tokens: usize,
    ) -> CompactionAction {
        self.0.fetch_add(1, Ordering::SeqCst);
        CompactionAction::NotNeeded
    }
}

/// Compacts once via the real planner: archives all but the
/// last two user turns, then reports `NotNeeded` (loop prevention).
struct OnceCompaction;

#[async_trait]
impl CompactionHook for OnceCompaction {
    async fn before_request(
        &self,
        messages: &mut Vec<Message>,
        _estimated_tokens: usize,
    ) -> CompactionAction {
        if messages.iter().any(|m| {
            m.blocks
                .iter()
                .any(|b| matches!(b, Block::Compaction { .. }))
        }) {
            return CompactionAction::NotNeeded;
        }
        let Some(plan) = harness_core::compaction::plan_compaction(messages, 2) else {
            return CompactionAction::NotNeeded;
        };
        let mut new_history = Vec::new();
        if let Some(previous) = plan.previous_block {
            new_history.push(previous);
        }
        new_history.push(Message::new(
            MessageRole::Assistant,
            vec![Block::Compaction {
                text: "## Current state\nTest summary.".to_string(),
                compacted_turn_count: plan.archive.len(),
                kept_turn_count: plan.keep.len(),
                model: "test-model".to_string(),
                tokens_before: 100,
                tokens_after: 40,
                started_at: None,
                finished_at: None,
                duration_ms: Some(10),
            }],
        ));
        new_history.extend(plan.keep);
        *messages = new_history;
        CompactionAction::Compacted
    }
}

struct AnswerYes;

#[async_trait]
impl AskUserHandler for AnswerYes {
    async fn ask(&self, _q: &AskUserQuestion) -> Option<String> {
        Some("Use the JSON format.".to_string())
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[tokio::test]
async fn read_then_answer_records_results_and_timing() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("hello.txt"), "hello from disk").unwrap();
    let provider = ScriptedProvider::new(vec![
        tool_call_response("call_1", "read_file", r#"{"path":"hello.txt"}"#),
        text_response(&["The file says ", "hello from disk."]),
    ]);
    let mut history = Vec::new();
    let outcome = run_turn(
        &provider,
        &AutoApproveApprover,
        &base_registry(),
        Hooks::new(),
        &LoopConfig::default(),
        dir.path(),
        &PromptSources::new(),
        TurnInput::new("read hello.txt", "test-model"),
        &mut history,
        &CancellationToken::new(),
    )
    .await
    .unwrap();

    assert_eq!(outcome.status, TurnStatus::Completed);
    let results = tool_results(&history);
    assert_eq!(results.len(), 1);
    if let Block::ToolResult {
        content, is_error, ..
    } = results[0]
    {
        assert_eq!(content, "hello from disk");
        assert!(!is_error);
    } else {
        panic!("expected tool result");
    }
    // ToolCall block carries timing + succeeded status.
    let tool_call = history
        .iter()
        .flat_map(|m| m.blocks.iter())
        .find_map(|b| match b {
            Block::ToolCall {
                status,
                duration_ms,
                ..
            } => Some((*status, *duration_ms)),
            _ => None,
        })
        .expect("tool call block");
    assert_eq!(tool_call.0, harness_core::ToolCallStatus::Succeeded);
    assert!(tool_call.1.is_some(), "tool call duration must be stamped");
    // Text block carries timing too.
    let text = history
        .iter()
        .filter(|m| m.role == MessageRole::Assistant)
        .flat_map(|m| m.blocks.iter())
        .find_map(|b| match b {
            Block::Text { duration_ms, .. } => Some(*duration_ms),
            _ => None,
        })
        .expect("assistant text block");
    assert!(text.is_some());
}

#[tokio::test]
async fn compaction_rewrites_history_once_and_keeps_last_turn_verbatim() {
    let dir = tempfile::tempdir().unwrap();
    let mut hooks = Hooks::new();
    hooks.compaction = Box::new(OnceCompaction);
    let provider = ScriptedProvider::new(vec![text_response(&["done"])]);
    let mut history = vec![
        Message::user_text("first"),
        Message::assistant_text("reply one"),
        Message::user_text("second"),
        Message::assistant_text("reply two"),
        Message::user_text("third"),
    ];
    let outcome = run_turn(
        &provider,
        &AutoApproveApprover,
        &base_registry(),
        hooks,
        &LoopConfig::default(),
        dir.path(),
        &PromptSources::new(),
        TurnInput::new("continue", "test-model"),
        &mut history,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(outcome.status, TurnStatus::Completed);
    // Exactly one compaction block, and the newest turn survived verbatim.
    let blocks: Vec<_> = history.iter().flat_map(|m| m.blocks.iter()).collect();
    assert_eq!(
        blocks
            .iter()
            .filter(|b| matches!(b, Block::Compaction { .. }))
            .count(),
        1
    );
    assert!(history.iter().any(|m| matches!(
        &m.blocks[..],
        [Block::Text { text, .. }] if text == "third"
    )));
    // The request that ran saw the compacted history, not the archive.
    let requests = provider.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    assert!(
        requests[0]
            .messages
            .iter()
            .any(|m| m.content.contains("Test summary"))
    );
    assert!(
        !requests[0]
            .messages
            .iter()
            .any(|m| m.content.contains("reply one"))
    );
}

#[tokio::test]
async fn denied_write_is_recorded_and_file_not_created() {
    let dir = tempfile::tempdir().unwrap();
    let provider = ScriptedProvider::new(vec![
        tool_call_response(
            "call_1",
            "write_file",
            r#"{"path":"out.txt","content":"hi"}"#,
        ),
        text_response(&["Understood, I will not write."]),
    ]);
    let mut history = Vec::new();
    let outcome = run_turn(
        &provider,
        &DenyAllApprover,
        &base_registry(),
        Hooks::new(),
        &LoopConfig::default(),
        dir.path(),
        &PromptSources::new(),
        TurnInput::new("write out.txt", "test-model"),
        &mut history,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(outcome.status, TurnStatus::Completed);
    assert!(!dir.path().join("out.txt").exists());
    let results = tool_results(&history);
    assert_eq!(results.len(), 1);
    if let Block::ToolResult {
        content, is_error, ..
    } = results[0]
    {
        assert!(is_error);
        assert!(content.contains("Denied"), "{content}");
    } else {
        panic!("expected tool result");
    }
}

#[tokio::test]
async fn approved_write_creates_file_and_checkpoint_fires_once() {
    let dir = tempfile::tempdir().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let mut hooks = Hooks::new();
    hooks.checkpoint = Box::new(RecordingCheckpoint(Arc::clone(&calls)));

    let provider = ScriptedProvider::new(vec![
        tool_call_response(
            "call_1",
            "write_file",
            r#"{"path":"a.txt","content":"one"}"#,
        ),
        tool_call_response(
            "call_2",
            "write_file",
            r#"{"path":"b.txt","content":"two"}"#,
        ),
        text_response(&["Both written."]),
    ]);
    let mut history = Vec::new();
    run_turn(
        &provider,
        &AutoApproveApprover,
        &base_registry(),
        hooks,
        &LoopConfig::default(),
        dir.path(),
        &PromptSources::new(),
        TurnInput::new("write two files", "test-model"),
        &mut history,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.txt")).unwrap(),
        "one"
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "checkpoint fires once per turn"
    );
}

#[tokio::test]
async fn tool_error_is_returned_and_loop_recovers() {
    let dir = tempfile::tempdir().unwrap();
    let provider = ScriptedProvider::new(vec![
        tool_call_response("call_1", "flaky", "{}"),
        text_response(&["The tool failed, but I recovered."]),
    ]);
    let outcome = run(
        &provider,
        &AutoApproveApprover,
        &base_registry(),
        dir.path(),
        &CancellationToken::new(),
    )
    .await;
    assert_eq!(outcome.status, TurnStatus::Completed);
    assert_eq!(outcome.stats.tool_calls, 1);
}

#[tokio::test]
async fn cancellation_mid_stream_flushes_pending_block_with_duration() {
    let dir = tempfile::tempdir().unwrap();
    let token = CancellationToken::new();
    let mut chunks = vec![
        ChatChunk::Text("partial ".into()),
        ChatChunk::Text("answer".into()),
        ChatChunk::Finish {
            reason: FinishReason::Stop,
            usage: None,
        },
    ];
    let _ = &mut chunks;
    let provider = ScriptedProvider::new(vec![chunks]).with_cancel(1, token.clone());
    let mut history = Vec::new();
    let outcome = run_turn(
        &provider,
        &AutoApproveApprover,
        &base_registry(),
        Hooks::new(),
        &LoopConfig::default(),
        dir.path(),
        &PromptSources::new(),
        TurnInput::new("say something", "test-model"),
        &mut history,
        &token,
    )
    .await
    .unwrap();
    assert_eq!(outcome.status, TurnStatus::Cancelled);
    let text = history
        .iter()
        .filter(|m| m.role == MessageRole::Assistant)
        .flat_map(|m| m.blocks.iter())
        .find_map(|b| match b {
            Block::Text {
                text, duration_ms, ..
            } => Some((text.clone(), *duration_ms)),
            _ => None,
        })
        .expect("pending text block flushed on cancellation");
    assert_eq!(text.0, "partial ");
    assert!(text.1.is_some(), "cancelled block still gets a duration");
}

#[tokio::test]
async fn ask_user_pauses_and_answer_becomes_tool_result() {
    let dir = tempfile::tempdir().unwrap();
    let mut hooks = Hooks::new();
    hooks.ask_user = Box::new(AnswerYes);
    let provider = ScriptedProvider::new(vec![
        tool_call_response(
            "call_1",
            "ask_user",
            r#"{"question":"JSON or XML?","kind":"multiple_choice","options":["JSON","XML"]}"#,
        ),
        text_response(&["JSON it is."]),
    ]);
    let mut history = Vec::new();
    let outcome = run_turn(
        &provider,
        &AutoApproveApprover,
        &base_registry(),
        hooks,
        &LoopConfig::default(),
        dir.path(),
        &PromptSources::new(),
        TurnInput::new("pick a format", "test-model"),
        &mut history,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(outcome.status, TurnStatus::Completed);
    let results = tool_results(&history);
    assert_eq!(results.len(), 1);
    if let Block::ToolResult {
        content, is_error, ..
    } = results[0]
    {
        assert_eq!(content, "Use the JSON format.");
        assert!(!is_error);
    } else {
        panic!("expected tool result");
    }
}

#[tokio::test]
async fn load_skill_tool_works_through_the_loop() {
    let dir = tempfile::tempdir().unwrap();
    let mut registry = base_registry();
    registry.register(Arc::new(LoadSkillTool::new(Arc::new(FakeSkills))));
    let provider = ScriptedProvider::new(vec![
        tool_call_response("call_1", "load_skill", r#"{"name":"rust-tests"}"#),
        text_response(&["Loaded the rust-tests skill."]),
    ]);
    let mut history = Vec::new();
    run_turn(
        &provider,
        &AutoApproveApprover,
        &registry,
        Hooks::new(),
        &LoopConfig::default(),
        dir.path(),
        &PromptSources::new(),
        TurnInput::new("load rust-tests", "test-model"),
        &mut history,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    let results = tool_results(&history);
    if let Block::ToolResult { content, .. } = results[0] {
        assert_eq!(content, "Write idiomatic Rust tests.");
    } else {
        panic!("expected tool result");
    }
}

#[tokio::test]
async fn verification_gate_fires_once_when_mutation_unverified() {
    let dir = tempfile::tempdir().unwrap();
    let config = LoopConfig {
        verification_tool_names: ["shell".to_string()].into_iter().collect(),
        ..Default::default()
    };
    let provider = ScriptedProvider::new(vec![
        tool_call_response("call_1", "write_file", r#"{"path":"a.txt","content":"x"}"#),
        text_response(&["Done, all good."]),
        text_response(&["I did not run tests; no test runner configured."]),
    ]);
    let mut history = Vec::new();
    let outcome = run_turn(
        &provider,
        &AutoApproveApprover,
        &base_registry(),
        Hooks::new(),
        &config,
        dir.path(),
        &PromptSources::new(),
        TurnInput::new("write a.txt", "test-model"),
        &mut history,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(
        provider.requests.lock().unwrap().len(),
        3,
        "gate issued one follow-up"
    );
    assert_eq!(outcome.verification, VerificationStatus::Unverified);
}

#[tokio::test]
async fn verification_passes_when_verification_tool_runs() {
    let dir = tempfile::tempdir().unwrap();
    let config = LoopConfig {
        verification_tool_names: ["shell".to_string()].into_iter().collect(),
        ..Default::default()
    };
    let provider = ScriptedProvider::new(vec![
        tool_call_response("call_1", "write_file", r#"{"path":"a.txt","content":"x"}"#),
        tool_call_response("call_2", "shell", r#"{"command":"cargo test"}"#),
        text_response(&["Done and tested."]),
    ]);
    let outcome = run_turn(
        &provider,
        &AutoApproveApprover,
        &base_registry(),
        Hooks::new(),
        &config,
        dir.path(),
        &PromptSources::new(),
        TurnInput::new("write and test", "test-model"),
        &mut Vec::new(),
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(outcome.verification, VerificationStatus::Verified);
    assert_eq!(provider.requests.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn compaction_hook_is_checked_before_each_request() {
    let dir = tempfile::tempdir().unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let mut hooks = Hooks::new();
    hooks.compaction = Box::new(CountingCompaction(Arc::clone(&calls)));
    let provider = ScriptedProvider::new(vec![
        tool_call_response("call_1", "read_file", r#"{"path":"hello.txt"}"#),
        text_response(&["ok"]),
    ]);
    std::fs::write(dir.path().join("hello.txt"), "x").unwrap();
    run_turn(
        &provider,
        &AutoApproveApprover,
        &base_registry(),
        hooks,
        &LoopConfig::default(),
        dir.path(),
        &PromptSources::new(),
        TurnInput::new("read it", "test-model"),
        &mut Vec::new(),
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn read_only_batch_runs_in_parallel() {
    let dir = tempfile::tempdir().unwrap();
    let mut registry = base_registry();
    registry.register(Arc::new(SlowReadTool));
    let provider = ScriptedProvider::new(vec![
        vec![
            ChatChunk::ToolCallDelta(ToolCallDelta {
                index: 0,
                id: Some("call_1".into()),
                name: Some("slow_read".into()),
                arguments_fragment: "{}".into(),
            }),
            ChatChunk::ToolCallDelta(ToolCallDelta {
                index: 1,
                id: Some("call_2".into()),
                name: Some("slow_read".into()),
                arguments_fragment: "{}".into(),
            }),
            ChatChunk::Finish {
                reason: FinishReason::ToolCalls,
                usage: None,
            },
        ],
        text_response(&["Both done."]),
    ]);
    let started = Instant::now();
    let outcome = run(
        &provider,
        &AutoApproveApprover,
        &registry,
        dir.path(),
        &CancellationToken::new(),
    )
    .await;
    assert_eq!(outcome.stats.tool_calls, 2);
    assert!(
        started.elapsed() < Duration::from_millis(230),
        "two 120ms read-only calls must overlap, not serialize"
    );
}

#[test]
fn provider_error_is_typed() {
    let _ = ProviderError::StreamInterrupted("test".to_string());
}

#[test]
fn message_role_round_trip() {
    let json = serde_json::to_string(&MessageRole::Tool).unwrap();
    assert_eq!(json, r#""tool""#);
}
