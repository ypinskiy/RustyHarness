//! Phase 5 glue QA: a turn run through the agent loop is
//! recorded into a session, saved atomically, reloaded after
//! a simulated restart, and exported — intact.

use std::{collections::VecDeque, sync::Mutex};

use async_trait::async_trait;
use futures_util::stream;
use harness_core::{
    AutoApproveApprover, Block, CancellationToken, Hooks, LoopConfig, PromptSources, TurnInput,
    run_turn,
};
use provider::{ChatChunk, ChatProvider, ChatRequest, ChatStream, FinishReason, ToolCallDelta};
use tools::{Result, SideEffects, Tool, ToolContext, ToolOutput};

struct ScriptedProvider {
    responses: Mutex<VecDeque<Vec<ChatChunk>>>,
}

#[async_trait]
impl ChatProvider for ScriptedProvider {
    async fn list_models(&self) -> provider::Result<Vec<provider::ModelInfo>> {
        Ok(Vec::new())
    }

    async fn test_connection(&self) -> provider::Result<()> {
        Ok(())
    }

    async fn chat_stream(&self, _request: ChatRequest) -> provider::Result<ChatStream> {
        let chunks = self
            .responses
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_default();
        Ok(Box::pin(stream::iter(chunks)))
    }
}

struct EchoTool;

#[async_trait]
impl Tool for EchoTool {
    fn name(&self) -> &'static str {
        "echo"
    }

    fn description(&self) -> &'static str {
        "Echo the text."
    }

    fn args_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": { "text": { "type": "string" } },
            "required": ["text"]
        })
    }

    fn side_effects(&self) -> SideEffects {
        SideEffects::ReadOnly
    }

    fn version(&self) -> &'static str {
        "1.4.2"
    }

    async fn execute(&self, args: serde_json::Value, _ctx: &ToolContext) -> Result<ToolOutput> {
        Ok(ToolOutput::ok(
            args.get("text")
                .and_then(serde_json::Value::as_str)
                .unwrap_or(""),
        ))
    }
}

#[tokio::test]
async fn turn_survives_save_reload_and_exports() {
    let root = tempfile::tempdir().unwrap();
    let store = store::SessionStore::new(root.path());
    let workspace_id = uuid::Uuid::new_v4();
    let mut session = store.create(workspace_id);
    session.title = store::Session::title_from_first_message("Say hello via echo");

    let provider = ScriptedProvider {
        responses: Mutex::new(VecDeque::from(vec![
            vec![
                ChatChunk::ToolCallDelta(ToolCallDelta {
                    index: 0,
                    id: Some("call_1".into()),
                    name: Some("echo".into()),
                    arguments_fragment: r#"{"text":"hello"}"#.into(),
                }),
                ChatChunk::Finish {
                    reason: FinishReason::ToolCalls,
                    usage: None,
                },
            ],
            vec![
                ChatChunk::Text("Echoed hello.".into()),
                ChatChunk::Finish {
                    reason: FinishReason::Stop,
                    usage: None,
                },
            ],
        ])),
    };
    let mut registry = tools::ToolRegistry::new();
    registry.register(std::sync::Arc::new(EchoTool));
    let mut history = Vec::new();
    let outcome = run_turn(
        &provider,
        &AutoApproveApprover,
        &registry,
        Hooks::new(),
        &LoopConfig::default(),
        root.path(),
        &PromptSources::new(),
        TurnInput::new("Say hello via echo", "test-model"),
        &mut history,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert!(
        outcome.stats.estimated,
        "no provider usage -> labelled estimate"
    );
    session.messages = history;
    session.record_turn(&outcome.stats);
    store.save(&session).unwrap();

    // Simulated restart: fresh store instance, load by id.
    let restarted = store::SessionStore::new(root.path());
    let loaded = restarted.load(workspace_id, session.id).unwrap();
    assert_eq!(loaded, session);
    assert_eq!(loaded.stats.turn_count, 1);
    assert_eq!(loaded.stats.tool_calls, 1);
    assert_eq!(
        loaded.tool_versions.get("echo").map(String::as_str),
        Some("1.4.2")
    );
    let result = loaded
        .messages
        .iter()
        .flat_map(|m| m.blocks.iter())
        .find_map(|b| match b {
            Block::ToolResult { content, .. } => Some(content.clone()),
            _ => None,
        })
        .expect("tool result persisted");
    assert_eq!(result, "hello");

    let markdown = store::export_markdown(&loaded, "demo");
    assert!(markdown.contains("echo (1.4.2)"));
    assert!(markdown.contains("Say hello via echo"));
}
