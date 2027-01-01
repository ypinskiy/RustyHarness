//! Phase 3.6 QA: a mock MCP server driven through `connect` /
//! `connect_all` and the tool registry pipeline.

use std::{collections::BTreeMap, sync::Arc};

use mcp::{ServerConfig, ServerStatus, Transport, connect, connect_all};
use serde_json::json;
use tools::{ToolContext, ToolRegistry};

fn mock_binary() -> String {
    std::env::var("CARGO_BIN_EXE_mcp-mock-server").expect("mock server binary")
}

fn stdio_config(command: String) -> ServerConfig {
    ServerConfig {
        transport: Transport::Stdio,
        command: Some(command),
        args: Vec::new(),
        env: BTreeMap::new(),
        url: None,
        headers: BTreeMap::new(),
        enabled: true,
    }
}

#[tokio::test]
async fn stdio_handshake_discovers_tools_and_calls_them() {
    let client = connect("mock", &stdio_config(mock_binary()))
        .await
        .expect("handshake");
    assert_eq!(client.server_info().name, "mock");
    assert_eq!(client.server_info().version, "1.2.3");

    let tools = client.list_tools().await.expect("list_tools");
    assert_eq!(tools.len(), 3);
    assert_eq!(tools[0].name, "echo");
    assert!(tools[0].annotations.read_only_hint);
    assert!(!tools[1].annotations.read_only_hint, "add has no hint");

    let result = client
        .call_tool("echo", json!({ "text": "hello mcp" }))
        .await
        .expect("echo call");
    assert!(!result.is_error);
    assert_eq!(result.content[0].text.as_deref(), Some("hello mcp"));

    let result = client
        .call_tool("add", json!({ "a": 20, "b": 22 }))
        .await
        .expect("add call");
    assert_eq!(result.content[0].text.as_deref(), Some("42"));

    // Server-side failure: is_error, not a JSON-RPC error.
    let result = client
        .call_tool("explode", json!({}))
        .await
        .expect("explode call");
    assert!(result.is_error);
    assert_eq!(result.content[0].text.as_deref(), Some("it blew up"));

    // Unknown tool: JSON-RPC error.
    assert!(client.call_tool("nope", json!({})).await.is_err());
    client.shutdown().await;
}

#[tokio::test]
async fn connect_all_merges_tools_with_side_effects_and_validation() {
    let mut registry = ToolRegistry::new();
    let report = connect_all(
        &[("mock".to_string(), stdio_config(mock_binary()))],
        &mut registry,
    )
    .await;
    assert_eq!(
        report.servers,
        vec![(
            "mock".to_string(),
            ServerStatus::Connected {
                version: "1.2.3".into(),
                tools: vec![
                    "mcp:mock:echo".into(),
                    "mcp:mock:add".into(),
                    "mcp:mock:explode".into(),
                ],
            }
        )]
    );

    let ctx = ToolContext {
        workspace_root: std::env::temp_dir(),
    };
    let echo = registry.get("mcp:mock:echo").unwrap();
    assert_eq!(echo.side_effects(), tools::SideEffects::ReadOnly);
    assert_eq!(echo.version(), "1.2.3", "server version recorded");
    let out = echo.execute(json!({ "text": "hi" }), &ctx).await.unwrap();
    assert!(!out.is_error);
    assert_eq!(out.content, "hi");

    let workspace = tempfile::tempdir().unwrap();
    let workspace_ctx = ToolContext {
        workspace_root: workspace.path().to_path_buf(),
    };
    let out = echo
        .execute(json!({ "text": "__workspace__" }), &workspace_ctx)
        .await
        .unwrap();
    let expected = workspace.path().canonicalize().unwrap();
    assert!(
        out.content
            .contains(&expected.to_string_lossy().to_string()),
        "server did not receive workspace cwd/env: {}",
        out.content
    );

    let add = registry.get("mcp:mock:add").unwrap();
    assert_eq!(add.side_effects(), tools::SideEffects::Mutating);
    // Invalid args are rejected before the server is called.
    assert!(
        add.validate_args(&json!({ "a": "twenty", "b": 2 }))
            .is_err()
    );
    let out = add.execute(json!({ "a": 1, "b": 2 }), &ctx).await.unwrap();
    assert_eq!(out.content, "3");
}

#[tokio::test]
async fn connect_all_skips_disabled_and_isolates_failures() {
    let mut disabled = stdio_config(mock_binary());
    disabled.enabled = false;
    let mut registry = ToolRegistry::new();
    let report = connect_all(
        &[
            (
                "gone".to_string(),
                stdio_config("definitely-not-a-real-mcp-server-xyz".into()),
            ),
            ("off".to_string(), disabled),
            ("mock".to_string(), stdio_config(mock_binary())),
        ],
        &mut registry,
    )
    .await;
    assert_eq!(report.servers.len(), 3);
    assert!(matches!(report.servers[0].1, ServerStatus::Failed { .. }));
    assert_eq!(report.servers[1].1, ServerStatus::Disabled);
    assert!(matches!(
        report.servers[2].1,
        ServerStatus::Connected { .. }
    ));
    assert_eq!(registry.list().len(), 3, "healthy server still loads");
}

#[allow(clippy::too_many_lines)]
/// Minimal Streamable HTTP responder for tests: JSON responses
/// for initialize/tools/list, an SSE response for tools/call,
/// and it records whether the session header came back.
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
                let request = String::from_utf8_lossy(&buf).into_owned();
                let Some(body_start) = request.find("\r\n\r\n") else {
                    return;
                };
                let body = &request[body_start + 4..];
                let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else {
                    return;
                };
                let Some(id) = value.get("id").cloned() else {
                    // Notification: 202 Accepted, no body.
                    let _ = socket
                        .write_all(b"HTTP/1.1 202 Accepted\r\nContent-Length: 0\r\n\r\n")
                        .await;
                    return;
                };
                let method = value
                    .get("method")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or_default();
                // reqwest lowercases header names on the wire.
                let has_session = request
                    .to_ascii_lowercase()
                    .contains("mcp-session-id: test-session");
                let (status_line, extra, payload) = match method {
                    "initialize" => (
                        "HTTP/1.1 200 OK",
                        "Content-Type: application/json\r\nMcp-Session-Id: test-session",
                        serde_json::to_string(&serde_json::json!({
                            "jsonrpc": "2.0", "id": id,
                            "result": {
                                "protocolVersion": "2024-11-05",
                                "capabilities": { "tools": {} },
                                "serverInfo": { "name": "http-mock", "version": "2.0.0" }
                            }
                        }))
                        .unwrap(),
                    ),
                    "tools/list" => (
                        "HTTP/1.1 200 OK",
                        "Content-Type: application/json",
                        serde_json::to_string(&serde_json::json!({
                            "jsonrpc": "2.0", "id": id,
                            "result": { "tools": [{
                                "name": "ping",
                                "description": "Ping.",
                                "inputSchema": { "type": "object" }
                            }] }
                        }))
                        .unwrap(),
                    ),
                    "tools/call" => (
                        "HTTP/1.1 200 OK",
                        "Content-Type: text/event-stream",
                        format!(
                            "data: {}\n\n",
                            serde_json::to_string(&serde_json::json!({
                                "jsonrpc": "2.0", "id": id,
                                "result": { "content": [{ "type": "text",
                                    "text": if has_session { "pong (session ok)" } else { "pong (no session)" } }] }
                            }))
                            .unwrap()
                        ),
                    ),
                    _ => (
                        "HTTP/1.1 200 OK",
                        "Content-Type: application/json",
                        serde_json::to_string(&serde_json::json!({
                            "jsonrpc": "2.0", "id": id,
                            "error": { "code": -32601, "message": "unknown method" }
                        }))
                        .unwrap(),
                    ),
                };
                let response = format!(
                    "{status_line}\r\n{extra}\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n{payload}",
                    len = payload.len()
                );
                let _ = socket.write_all(response.as_bytes()).await;
            });
        }
    });
    format!("http://{addr}/mcp")
}

#[tokio::test]
async fn http_client_handles_json_and_sse_responses() {
    let url = serve_http_mock().await;
    let client = connect(
        "http-mock",
        &ServerConfig {
            transport: Transport::Http,
            command: None,
            args: Vec::new(),
            env: BTreeMap::new(),
            url: Some(url),
            headers: BTreeMap::new(),
            enabled: true,
        },
    )
    .await
    .expect("http handshake");
    assert_eq!(client.server_info().version, "2.0.0");

    let tools = client.list_tools().await.expect("list_tools");
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].name, "ping");

    let result = client.call_tool("ping", json!({})).await.expect("call");
    assert_eq!(
        result.content[0].text.as_deref(),
        Some("pong (session ok)"),
        "session id from initialize must be echoed"
    );
    client.shutdown().await;
}

#[tokio::test]
async fn connect_all_merges_http_tools_too() {
    let url = serve_http_mock().await;
    let mut registry = ToolRegistry::new();
    let report = connect_all(
        &[(
            "http-mock".to_string(),
            ServerConfig {
                transport: Transport::Http,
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
    assert_eq!(
        report.servers,
        vec![(
            "http-mock".to_string(),
            ServerStatus::Connected {
                version: "2.0.0".into(),
                tools: vec!["mcp:http-mock:ping".into()],
            }
        )]
    );
    let _ = Arc::new(registry);
}
