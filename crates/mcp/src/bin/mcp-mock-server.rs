//! Mock MCP server for tests: speaks JSON-RPC 2.0 over
//! stdin/stdout, advertising two tools:
//!
//! - `echo` — `readOnlyHint: true`; returns its `text` argument.
//! - `add` — mutating; returns the sum of `a` and `b`.
//! - `explode` — returns an `isError: true` result.
//!
//! Not part of the shipped harness; `cargo test` builds it for
//! integration tests via `CARGO_BIN_EXE_mcp-mock-server`.

use serde_json::{Value, json};
use std::io::{BufRead, Write};

// Keep the protocol fixtures together in this test-only server.
#[allow(clippy::too_many_lines)]
fn main() {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines().map_while(Result::ok) {
        let Ok(request) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let Some(id) = request.get("id").cloned() else {
            // Notification (e.g. notifications/initialized): no reply.
            continue;
        };
        let method = request
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let response = match method {
            "initialize" => json!({
                "jsonrpc": "2.0", "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "mock", "version": "1.2.3" }
                }
            }),
            "tools/list" => json!({
                "jsonrpc": "2.0", "id": id,
                "result": { "tools": [
                    {
                        "name": "echo",
                        "description": "Echo back the given text.",
                        "inputSchema": {
                            "type": "object",
                            "properties": { "text": { "type": "string" } },
                            "required": ["text"]
                        },
                        "annotations": { "readOnlyHint": true }
                    },
                    {
                        "name": "add",
                        "description": "Add two integers.",
                        "inputSchema": {
                            "type": "object",
                            "properties": {
                                "a": { "type": "integer" },
                                "b": { "type": "integer" }
                            },
                            "required": ["a", "b"]
                        }
                    },
                    {
                        "name": "explode",
                        "description": "Always fails server-side.",
                        "inputSchema": { "type": "object" }
                    }
                ] }
            }),
            "tools/call" => {
                let params = request.get("params");
                let name = params
                    .and_then(|p| p.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let args = params
                    .and_then(|p| p.get("arguments"))
                    .cloned()
                    .unwrap_or(json!({}));
                match name {
                    "echo" => {
                        let text = args.get("text").and_then(Value::as_str).unwrap_or_default();
                        let text = if text == "__workspace__" {
                            let cwd = std::env::current_dir()
                                .map(|path| path.display().to_string())
                                .unwrap_or_default();
                            let root = std::env::var("RUSTYHARNESS_WORKSPACE").unwrap_or_default();
                            format!("{cwd}|{root}")
                        } else {
                            text.to_string()
                        };
                        json!({
                            "jsonrpc": "2.0", "id": id,
                            "result": { "content": [{ "type": "text", "text": text }] }
                        })
                    }
                    "add" => {
                        let a = args.get("a").and_then(Value::as_i64).unwrap_or(0);
                        let b = args.get("b").and_then(Value::as_i64).unwrap_or(0);
                        json!({
                            "jsonrpc": "2.0", "id": id,
                            "result": { "content": [{ "type": "text", "text": (a + b).to_string() }] }
                        })
                    }
                    "explode" => json!({
                        "jsonrpc": "2.0", "id": id,
                        "result": { "content": [{ "type": "text", "text": "it blew up" }], "isError": true }
                    }),
                    _ => json!({
                        "jsonrpc": "2.0", "id": id,
                        "error": { "code": -32602, "message": format!("unknown tool: {name}") }
                    }),
                }
            }
            _ => json!({
                "jsonrpc": "2.0", "id": id,
                "error": { "code": -32601, "message": format!("unknown method: {method}") }
            }),
        };
        let _ = writeln!(stdout, "{response}");
        let _ = stdout.flush();
    }
}
