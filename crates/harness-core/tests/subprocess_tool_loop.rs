//! Phase 3.5 QA: a drop-in folder tool discovered at launch,
//! driven by a mock provider through the agent loop, with
//! `tool_version` recorded on the `tool_call` block (§3.32).

use std::{collections::VecDeque, path::Path, sync::Mutex};

use async_trait::async_trait;
use futures_util::stream;
use harness_core::{
    AutoApproveApprover, Block, CancellationToken, Hooks, LoopConfig, PromptSources, TurnInput,
    run_turn,
};
use provider::{ChatChunk, ChatProvider, ChatRequest, ChatStream, FinishReason, ToolCallDelta};
use tools::{ToolManifest, discover};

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

fn tool_call(id: &str, name: &str, args: &str) -> Vec<ChatChunk> {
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

fn text_response(text: &str) -> Vec<ChatChunk> {
    vec![
        ChatChunk::Text(text.to_string()),
        ChatChunk::Finish {
            reason: FinishReason::Stop,
            usage: None,
        },
    ]
}

#[cfg(windows)]
const MARKER_SCRIPT: &str =
    "@echo off\r\necho {\"content\":\"marker created\",\"is_error\":false}\r\n";
#[cfg(not(windows))]
const MARKER_SCRIPT: &str =
    "#!/bin/sh\necho '{\"content\":\"marker created\",\"is_error\":false}'\n";

fn install_tool(
    dir: &Path,
    id: &str,
    script: &str,
    args_schema: serde_json::Value,
) -> tools::ToolManifest {
    let folder = dir.join(id);
    std::fs::create_dir_all(&folder).unwrap();
    let script_name = if cfg!(windows) { "tool.bat" } else { "tool.sh" };
    std::fs::write(folder.join(script_name), script).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            folder.join(script_name),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    let manifest = ToolManifest {
        id: id.to_string(),
        name: id.to_string(),
        version: "9.9.9".into(),
        description: "marker tool".into(),
        executable: format!("./{script_name}"),
        args_schema,
        side_effects: tools::SideEffects::Mutating,
        timeout_seconds: 10,
        builtin: false,
        harness_file_bypass: false,
    };
    std::fs::write(
        folder.join("tool.json"),
        serde_json::to_string_pretty(&manifest).unwrap(),
    )
    .unwrap();
    manifest
}

#[tokio::test]
async fn discovered_subprocess_tool_runs_through_loop_with_version() {
    let dir = tempfile::tempdir().unwrap();
    let tools_dir = dir.path().join("tools");
    install_tool(
        &tools_dir,
        "marker",
        MARKER_SCRIPT,
        serde_json::json!({
            "type": "object",
            "properties": { "label": { "type": "string" } },
            "required": ["label"]
        }),
    );
    let report = discover(&tools_dir);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    let registry = tools::SubprocessTool::registry_from_report(&report);
    assert_eq!(registry.list().len(), 1);

    let provider = ScriptedProvider {
        responses: Mutex::new(VecDeque::from(vec![
            tool_call("call_1", "marker", r#"{"label":"hello"}"#),
            text_response("Marker done."),
        ])),
    };
    let mut history = Vec::new();
    let outcome = run_turn(
        &provider,
        &AutoApproveApprover,
        &registry,
        Hooks::new(),
        &LoopConfig::default(),
        dir.path(),
        &PromptSources::new(),
        TurnInput::new("run marker", "test-model"),
        &mut history,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(outcome.stats.tool_calls, 1);

    let tool_call = history
        .iter()
        .flat_map(|m| m.blocks.iter())
        .find_map(|b| match b {
            Block::ToolCall {
                tool_version,
                status,
                ..
            } => Some((tool_version.clone(), *status)),
            _ => None,
        })
        .expect("tool_call block");
    assert_eq!(
        tool_call.0.as_deref(),
        Some("9.9.9"),
        "manifest version recorded"
    );
    assert_eq!(tool_call.1, harness_core::ToolCallStatus::Succeeded);
}

#[tokio::test]
async fn invalid_args_never_spawn_the_tool() {
    let dir = tempfile::tempdir().unwrap();
    let tools_dir = dir.path().join("tools");
    install_tool(
        &tools_dir,
        "marker",
        MARKER_SCRIPT,
        serde_json::json!({
            "type": "object",
            "properties": { "label": { "type": "string" } },
            "required": ["label"]
        }),
    );
    let registry = tools::SubprocessTool::registry_from_report(&discover(&tools_dir));
    let provider = ScriptedProvider {
        responses: Mutex::new(VecDeque::from(vec![
            tool_call("call_1", "marker", r#"{"label": 42}"#),
            text_response("Args were invalid."),
        ])),
    };
    let mut history = Vec::new();
    run_turn(
        &provider,
        &AutoApproveApprover,
        &registry,
        Hooks::new(),
        &LoopConfig::default(),
        dir.path(),
        &PromptSources::new(),
        TurnInput::new("run marker badly", "test-model"),
        &mut history,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    let result = history
        .iter()
        .flat_map(|m| m.blocks.iter())
        .find_map(|b| match b {
            Block::ToolResult {
                content, is_error, ..
            } => Some((content.clone(), *is_error)),
            _ => None,
        })
        .expect("tool result");
    assert!(result.1, "invalid args must be an error result");
    assert!(
        result.0.contains("label"),
        "error names the failing field: {}",
        result.0
    );
}
