//! Phase 3.6 QA: an MCP server (Streamable HTTP mock on a
//! local port) connected at launch, its tool driven by a
//! scripted provider through the agent loop, with
//! `tool_version` recorded on the `tool_call` block (§3.32).

use std::{
    collections::{BTreeMap, VecDeque},
    sync::Mutex,
};

use async_trait::async_trait;
use futures_util::stream;
use harness_core::{
    AutoApproveApprover, Block, CancellationToken, Hooks, LoopConfig, PromptSources, TurnInput,
    run_turn,
};
use provider::{ChatChunk, ChatProvider, ChatRequest, ChatStream, FinishReason, ToolCallDelta};
use tools::ToolRegistry;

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

/// Minimal Streamable HTTP MCP responder: JSON for
/// initialize/tools/list, SSE for tools/call, session header
/// on initialize.
async fn serve_http_mock() -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                loop {
                    match socket.read(&mut tmp).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => {
                            buf.extend_from_slice(&tmp[..n]);
                            if buf.windows(4).any(|w| w == b"\r\n\r\n") {
                                break;
                            }
                        }
                    }
                }
                let Ok(value) = serde_json::from_slice::<serde_json::Value>(
                    &buf[buf
                        .windows(4)
                        .position(|w| w == b"\r\n\r\n")
                        .map_or(0, |pos| pos + 4)..],
                ) else {
                    return;
                };
                let Some(id) = value.get("id").cloned() else {
                    let _ = socket
                        .write_all(b"HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\n\r\n")
                        .await;
                    return;
                };
                let method = value
                    .get("method")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default();
                let (extra, payload) = match method {
                    "initialize" => (
                        "Content-Type: application/json\r\nMcp-Session-Id: qa-session",
                        serde_json::to_string(&serde_json::json!({
                            "jsonrpc": "2.0", "id": id,
                            "result": {
                                "protocolVersion": "2024-11-05",
                                "capabilities": { "tools": {} },
                                "serverInfo": { "name": "qa-mock", "version": "3.1.4" }
                            }
                        }))
                        .unwrap(),
                    ),
                    "tools/list" => (
                        "Content-Type: application/json",
                        serde_json::to_string(&serde_json::json!({
                            "jsonrpc": "2.0", "id": id,
                            "result": { "tools": [{
                                "name": "ping",
                                "description": "Ping the MCP server.",
                                "inputSchema": { "type": "object" }
                            }] }
                        }))
                        .unwrap(),
                    ),
                    _ => (
                        "Content-Type: text/event-stream",
                        format!(
                            "data: {}\n\n",
                            serde_json::to_string(&serde_json::json!({
                                "jsonrpc": "2.0", "id": id,
                                "result": { "content": [{ "type": "text", "text": "pong from mcp" }] }
                            }))
                            .unwrap()
                        ),
                    ),
                };
                let response = format!(
                    "HTTP/1.1 200 OK\r\n{extra}\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n{payload}",
                    len = payload.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });
    format!("http://{addr}/mcp")
}

#[tokio::test]
async fn mcp_tool_runs_through_loop_with_server_version() {
    let url = serve_http_mock().await;
    let mut registry = ToolRegistry::new();
    let report = mcp::connect_all(
        &[(
            "qa-mock".to_string(),
            mcp::ServerConfig {
                transport: mcp::Transport::Http,
                command: None,
                args: Vec::new(),
                env: BTreeMap::new(),
                url: Some(url),
                headers: BTreeMap::new(),
                enabled: true,
            },
        )],
        &mut registry,
    )
    .await;
    assert!(matches!(
        report.servers[0].1,
        mcp::ServerStatus::Connected { .. }
    ));
    assert_eq!(registry.list().len(), 1);
    assert_eq!(registry.list()[0].name, "mcp:qa-mock:ping");

    let provider = ScriptedProvider {
        responses: Mutex::new(VecDeque::from(vec![
            tool_call("call_1", "mcp:qa-mock:ping", "{}"),
            text_response("Got a pong."),
        ])),
    };
    let dir = tempfile::tempdir().unwrap();
    let mut history = Vec::new();
    let outcome = run_turn(
        &provider,
        &AutoApproveApprover,
        &registry,
        Hooks::new(),
        &LoopConfig::default(),
        dir.path(),
        &PromptSources::new(),
        TurnInput::new("ping the mcp server", "test-model"),
        &mut history,
        &CancellationToken::new(),
    )
    .await
    .unwrap();
    assert_eq!(outcome.stats.tool_calls, 1);

    let (tool_version, status) = history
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
        tool_version.as_deref(),
        Some("3.1.4"),
        "MCP server version recorded"
    );
    assert_eq!(status, harness_core::ToolCallStatus::Succeeded);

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
    assert!(!result.1);
    assert_eq!(result.0, "pong from mcp");
}
