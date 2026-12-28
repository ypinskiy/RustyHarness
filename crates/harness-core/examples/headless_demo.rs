//! Phase 3 QA: headless example running a scripted task end-to-end.
//!
//! A scripted provider first asks to read `hello.txt`, then answers
//! from the tool result. Run with:
//!
//! ```sh
//! cargo run -p harness-core --example headless_demo
//! ```

use std::{collections::VecDeque, sync::Mutex};

use async_trait::async_trait;
use futures_util::stream;
use harness_core::{
    AutoApproveApprover, Block, CancellationToken, Hooks, LoopConfig, PromptSources, Tool,
    ToolContext, ToolOutput, ToolRegistry, TurnInput, run_turn,
};
use provider::{
    ChatChunk, ChatProvider, ChatRequest, ChatStream, FinishReason, ToolCallDelta, Usage,
};
use serde_json::{Value, json};
use tools::SideEffects;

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
        "1.0.0"
    }
    async fn execute(&self, args: Value, ctx: &ToolContext) -> tools::Result<ToolOutput> {
        let path = args["path"].as_str().unwrap_or_default();
        if path.split('/').any(|part| part == "..") {
            return Ok(ToolOutput::error(format!("Path escapes workspace: {path}")));
        }
        match std::fs::read_to_string(ctx.workspace_root.join(path)) {
            Ok(content) => Ok(ToolOutput::ok(content)),
            Err(err) => Ok(ToolOutput::error(format!("Cannot read {path}: {err}"))),
        }
    }
}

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

#[tokio::main]
async fn main() -> harness_core::Result<()> {
    let workspace = std::env::temp_dir().join("rustyharness-headless-demo");
    std::fs::create_dir_all(&workspace).map_err(|e| harness_core::HarnessError::io("mkdir", e))?;
    std::fs::write(workspace.join("hello.txt"), "Hello, headless world!")
        .map_err(|e| harness_core::HarnessError::io("seed file", e))?;

    let mut registry = ToolRegistry::new();
    registry.register(std::sync::Arc::new(ReadFileTool));

    let provider = ScriptedProvider {
        responses: Mutex::new(VecDeque::from(vec![
            vec![
                ChatChunk::ToolCallDelta(ToolCallDelta {
                    index: 0,
                    id: Some("call_1".into()),
                    name: Some("read_file".into()),
                    arguments_fragment: r#"{"path":"hello.txt"}"#.into(),
                }),
                ChatChunk::Finish {
                    reason: FinishReason::ToolCalls,
                    usage: None,
                },
            ],
            vec![
                ChatChunk::Reasoning("Read the file, then quote it.".into()),
                ChatChunk::Text("The file says: Hello, headless world!".into()),
                ChatChunk::Finish {
                    reason: FinishReason::Stop,
                    usage: Some(Usage {
                        prompt_tokens: 42,
                        completion_tokens: 12,
                        total_tokens: Some(54),
                    }),
                },
            ],
        ])),
    };

    let mut history = Vec::new();
    let outcome = run_turn(
        &provider,
        &AutoApproveApprover,
        &registry,
        Hooks::new(),
        &LoopConfig::default(),
        &workspace,
        &PromptSources::new(),
        TurnInput::new("Read hello.txt and quote it.", "scripted-model"),
        &mut history,
        &CancellationToken::new(),
    )
    .await?;

    println!("status: {:?}", outcome.status);
    println!("stats: {:?}", outcome.stats);
    for message in &history {
        println!("--- {:?} ---", message.role);
        for block in &message.blocks {
            match block {
                Block::Text {
                    text, duration_ms, ..
                } => {
                    println!("text ({duration_ms:?}ms): {text}");
                }
                Block::Thinking {
                    text, duration_ms, ..
                } => {
                    println!("thinking ({duration_ms:?}ms): {text}");
                }
                Block::ToolCall {
                    tool,
                    status,
                    duration_ms,
                    ..
                } => {
                    println!("tool_call {tool} -> {status:?} ({duration_ms:?}ms)");
                }
                Block::ToolResult { tool, content, .. } => {
                    println!("tool_result {tool}: {content}");
                }
                Block::Compaction {
                    text, duration_ms, ..
                } => {
                    println!("compaction ({duration_ms:?}ms): {text}");
                }
            }
        }
    }

    let _ = std::fs::remove_dir_all(&workspace);
    Ok(())
}
