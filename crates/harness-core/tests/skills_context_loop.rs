//! Phase 4 QA: skills/context discovery feeding the system
//! prompt, `load_skill` through the loop, and the ADR 0012
//! approval exemption for harness-owned files.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use async_trait::async_trait;
use futures_util::stream;
use harness_core::{
    Block, CancellationToken, DenyAllApprover, Hooks, LoadSkillTool, LoopConfig, PromptSources,
    SkillsProvider, TurnInput, load_prompt_sources, run_turn,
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

/// Mutating fake that records every call it executes.
struct RecordingWriter {
    calls: Mutex<Vec<String>>,
}

#[async_trait]
impl Tool for RecordingWriter {
    fn name(&self) -> &'static str {
        "write"
    }

    fn description(&self) -> &'static str {
        "Write a file."
    }

    fn args_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "properties": { "path": { "type": "string" }, "content": { "type": "string" } },
            "required": ["path", "content"]
        })
    }

    fn side_effects(&self) -> SideEffects {
        SideEffects::Mutating
    }

    fn version(&self) -> &'static str {
        "test"
    }

    fn allows_harness_file_bypass(&self) -> bool {
        true
    }

    async fn execute(&self, args: serde_json::Value, _ctx: &ToolContext) -> Result<ToolOutput> {
        self.calls.lock().unwrap().push(args.to_string());
        Ok(ToolOutput::ok("written"))
    }
}

fn write_file(root: &std::path::Path, rel: &str, content: &str) {
    let path = root.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

#[tokio::test]
async fn discovery_feeds_prompt_and_loop_loads_skill() {
    let root = tempfile::tempdir().unwrap();
    let global = root.path().join("global");
    let ws = root.path().join("ws");
    write_file(
        &global,
        "skills/rust-tests.md",
        "---\nname: rust-tests\ndescription: Rust testing guidance.\n---\nAlways write tests first.",
    );
    write_file(
        &global,
        "skills/always-on.md",
        "---\nname: house-rules\ndescription: Always applied.\nactivation: always\n---\nBe concise.",
    );
    write_file(&global, "context/conventions.md", "Use snake_case.");
    write_file(
        &ws,
        ".rustyharness/context/conventions.md",
        "Project conventions win.",
    );
    skills::seed_project_files(&ws).unwrap();
    write_file(&ws, ".rustyharness/PROJECT.md", "A demo project.");

    let sources = load_prompt_sources(&global, &ws);
    let prompt = harness_core::build_system_prompt(&sources);
    assert!(prompt.contains("rust-tests"), "on-demand skill in catalog");
    assert!(
        prompt.contains("## Skill: house-rules"),
        "always-on skill inlined"
    );
    assert!(
        prompt.contains("Project conventions win."),
        "project context wins"
    );
    assert!(
        !prompt.contains("Use snake_case."),
        "global context replaced"
    );
    assert!(prompt.contains("A demo project."), "PROJECT.md injected");

    let report = skills::discover(&global, &ws, &skills::load_disabled(&global));
    let registry = skills::SkillRegistry::from_report(&report);
    let mut tools = tools::ToolRegistry::new();
    tools.register(Arc::new(LoadSkillTool::new(Arc::new(SkillsProvider(
        Arc::new(registry),
    )))));
    let writer = Arc::new(RecordingWriter {
        calls: Mutex::new(Vec::new()),
    });
    tools.register(writer.clone());

    let provider = ScriptedProvider {
        responses: Mutex::new(VecDeque::from(vec![
            tool_call("call_1", "load_skill", r#"{"name":"rust-tests"}"#),
            tool_call(
                "call_2",
                "write",
                r#"{"path":".rustyharness/TODO.md","content":"- [ ] done"}"#,
            ),
            text_response("Skill loaded and TODO updated."),
        ])),
    };
    let mut history = Vec::new();
    let outcome = run_turn(
        &provider,
        &DenyAllApprover,
        &tools,
        Hooks::new(),
        &LoopConfig::default(),
        &ws,
        &PromptSources::new(),
        TurnInput::new("load the rust skill and update TODO", "test-model"),
        &mut history,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(outcome.stats.tool_calls, 2);

    let results: Vec<_> = history
        .iter()
        .flat_map(|m| m.blocks.iter())
        .filter_map(|b| match b {
            Block::ToolResult {
                content, is_error, ..
            } => Some((content.clone(), *is_error)),
            _ => None,
        })
        .collect();
    assert_eq!(results[0].0, "Always write tests first.");
    assert!(
        !results[1].1,
        "harness-file write must bypass DenyAllApprover"
    );
    assert_eq!(writer.calls.lock().unwrap().len(), 1, "write executed once");
}

#[tokio::test]
async fn prompt_sources_empty_for_bare_workspace() {
    let root = tempfile::tempdir().unwrap();
    let sources = load_prompt_sources(root.path(), root.path());
    assert_eq!(sources.available_skills, Vec::new());
    assert_eq!(sources.context_files, Vec::new());
    assert!(sources.project_file.is_none());
}
