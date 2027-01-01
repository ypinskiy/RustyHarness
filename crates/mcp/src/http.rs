//! Streamable HTTP transport: JSON-RPC over `POST` to the
//! server URL, accepting either a direct JSON response or an
//! SSE stream carrying the response. `Mcp-Session-Id` from the
//! initialize response is echoed on subsequent requests.

use std::{collections::BTreeMap, sync::Mutex};

use async_trait::async_trait;
use futures_util::StreamExt;
use serde_json::{Value, json};

use crate::{
    client::{DEFAULT_REQUEST_TIMEOUT, McpClient},
    error::McpError,
    jsonrpc::{self, Inbound, Request},
    types::{CallToolResult, InitializeResult, ServerInfo, ToolDefinition},
};

/// A connected Streamable HTTP MCP server.
pub struct HttpClient {
    server_info: ServerInfo,
    url: String,
    client: reqwest::Client,
    headers: BTreeMap<String, String>,
    session_id: Mutex<Option<String>>,
}

impl HttpClient {
    /// Perform the `initialize` handshake against `url`.
    ///
    /// # Errors
    ///
    /// Returns [`McpError`] when the handshake fails.
    pub async fn connect(
        id: &str,
        url: &str,
        headers: &BTreeMap<String, String>,
    ) -> std::result::Result<Self, McpError> {
        let client = reqwest::Client::builder()
            .timeout(DEFAULT_REQUEST_TIMEOUT)
            .build()
            .map_err(|e| McpError::Transport(format!("building HTTP client: {e}")))?;
        let mut this = Self {
            server_info: ServerInfo::fallback(id),
            url: url.to_string(),
            client,
            headers: headers.clone(),
            session_id: Mutex::new(None),
        };
        let result = this
            .request(
                "initialize",
                Some(jsonrpc::initialize_params(
                    "rusty-harness",
                    env!("CARGO_PKG_VERSION"),
                )),
            )
            .await?;
        let parsed: InitializeResult = serde_json::from_value(result)
            .map_err(|e| McpError::bad_response(format!("initialize result: {e}")))?;
        if let Some(info) = parsed.server_info {
            this.server_info = info;
        }
        this.notify("notifications/initialized", None).await?;
        Ok(this)
    }

    fn session_header(&self) -> Option<String> {
        self.session_id.lock().unwrap().clone()
    }

    fn apply_headers(&self, mut builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        for (key, value) in &self.headers {
            builder = builder.header(key.as_str(), value.as_str());
        }
        if let Some(session) = self.session_header() {
            builder = builder.header("Mcp-Session-Id", session);
        }
        builder
    }

    /// POST one JSON-RPC request and return the matching
    /// `result`, tolerating both JSON and SSE responses.
    async fn request(
        &self,
        method: &str,
        params: Option<Value>,
    ) -> std::result::Result<Value, McpError> {
        let next_id = Self::next_id();
        let body = serde_json::to_string(&Request::new(next_id, method, params))?;
        let response = self
            .apply_headers(
                self.client
                    .post(&self.url)
                    .header("Accept", "application/json, text/event-stream")
                    .header("Content-Type", "application/json"),
            )
            .body(body)
            .send()
            .await
            .map_err(|e| McpError::Transport(format!("POST {method}: {e}")))?;
        if let Some(session) = response
            .headers()
            .get("Mcp-Session-Id")
            .and_then(|v| v.to_str().ok())
        {
            *self.session_id.lock().unwrap() = Some(session.to_string());
        }
        if !response.status().is_success() {
            return Err(McpError::Transport(format!(
                "POST {method} returned HTTP {}",
                response.status()
            )));
        }
        let content_type = response
            .headers()
            .get("Content-Type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string();
        if content_type.contains("text/event-stream") {
            self.await_sse_response(response, next_id).await
        } else {
            let text = response
                .text()
                .await
                .map_err(|e| McpError::Transport(format!("reading {method} response: {e}")))?;
            parse_json_response(&text, next_id)
        }
    }

    fn next_id() -> u64 {
        // HTTP requests to one server are sequential in this
        // client, but a process-wide counter keeps ids unique
        // across servers anyway.
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    }

    /// Read SSE `data:` payloads until one is the response to
    /// the request with `request_id`.
    async fn await_sse_response(
        &self,
        response: reqwest::Response,
        request_id: u64,
    ) -> std::result::Result<Value, McpError> {
        let mut stream = response.bytes_stream();
        let mut buffer = String::new();
        while let Some(chunk) = stream.next().await {
            let chunk =
                chunk.map_err(|e| McpError::Transport(format!("reading SSE stream: {e}")))?;
            buffer.push_str(&String::from_utf8_lossy(&chunk));
            while let Some(pos) = buffer.find('\n') {
                let line: String = buffer.drain(..=pos).collect();
                let Some(data) = line.strip_prefix("data:") else {
                    continue;
                };
                match jsonrpc::parse_inbound(data.trim()) {
                    Ok(Inbound::Result { id, result }) if id == request_id => return Ok(result),
                    Ok(Inbound::Error { id, error }) if id == request_id => return Err(error),
                    Ok(_) => {}
                    Err(_) => {
                        return Err(McpError::bad_response(
                            "malformed SSE data payload from MCP server",
                        ));
                    }
                }
            }
        }
        Err(McpError::Transport(format!(
            "SSE stream ended before the response to request {request_id}"
        )))
    }

    async fn notify(
        &self,
        method: &str,
        params: Option<Value>,
    ) -> std::result::Result<(), McpError> {
        let body = serde_json::to_string(&jsonrpc::Notification::new(method, params))?;
        let response = self
            .apply_headers(
                self.client
                    .post(&self.url)
                    .header("Accept", "application/json, text/event-stream")
                    .header("Content-Type", "application/json"),
            )
            .body(body)
            .send()
            .await
            .map_err(|e| McpError::Transport(format!("POST {method}: {e}")))?;
        if response.status().is_success() {
            Ok(())
        } else {
            Err(McpError::Transport(format!(
                "POST {method} returned HTTP {}",
                response.status()
            )))
        }
    }
}

fn parse_json_response(text: &str, request_id: u64) -> std::result::Result<Value, McpError> {
    match jsonrpc::parse_inbound(text)? {
        Inbound::Result { id, result } if id == request_id => Ok(result),
        Inbound::Error { id, error } if id == request_id => Err(error),
        Inbound::Result { id, .. } | Inbound::Error { id, .. } => Err(McpError::bad_response(
            format!("response id {id} does not match request id {request_id}"),
        )),
        _ => Err(McpError::bad_response("expected a JSON-RPC response")),
    }
}

#[async_trait]
impl McpClient for HttpClient {
    fn server_info(&self) -> &ServerInfo {
        &self.server_info
    }

    async fn list_tools(&self) -> std::result::Result<Vec<ToolDefinition>, McpError> {
        let result = self.request("tools/list", None).await?;
        let tools = result
            .get("tools")
            .and_then(Value::as_array)
            .ok_or_else(|| McpError::bad_response("tools/list result has no tools array"))?;
        tools
            .iter()
            .map(|value| {
                serde_json::from_value(value.clone())
                    .map_err(|e| McpError::bad_response(format!("tools/list entry: {e}")))
            })
            .collect()
    }

    async fn call_tool(
        &self,
        name: &str,
        arguments: Value,
    ) -> std::result::Result<CallToolResult, McpError> {
        let result = self
            .request(
                "tools/call",
                Some(json!({ "name": name, "arguments": arguments })),
            )
            .await?;
        serde_json::from_value(result)
            .map_err(|e| McpError::bad_response(format!("tools/call result: {e}")))
    }

    async fn shutdown(&self) {
        // HTTP servers hold no local process; nothing to tear down.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_response_must_match_request_id() {
        let response = r#"{"jsonrpc":"2.0","id":7,"result":{"ok":true}}"#;
        assert_eq!(
            parse_json_response(response, 7).unwrap(),
            json!({"ok": true})
        );
        assert!(parse_json_response(response, 8).is_err());
        let error = r#"{"jsonrpc":"2.0","id":9,"error":{"code":-1,"message":"bad"}}"#;
        assert!(parse_json_response(error, 9).is_err());
        assert!(parse_json_response(error, 10).is_err());
    }
}
