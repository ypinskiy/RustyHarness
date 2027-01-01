//! The [`McpClient`] trait and the launch-time `connect`
//! dispatch. Transports (stdio / Streamable HTTP) sit behind
//! this trait so the registry pipeline never sees a transport.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use serde_json::Value;

use crate::{
    error::McpError,
    http::HttpClient,
    stdio::StdioClientManager,
    transport::{ServerConfig, Transport},
    types::{CallToolResult, ServerInfo, ToolDefinition},
};
use tools::ToolContext;

/// Default per-request timeout for MCP calls.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// A connected MCP server. Implementations perform the
/// `initialize` handshake before being returned by [`connect`].
#[async_trait]
pub trait McpClient: Send + Sync {
    /// Server identity from the `initialize` handshake.
    fn server_info(&self) -> &ServerInfo;

    /// List the server's tools.
    async fn list_tools(&self) -> std::result::Result<Vec<ToolDefinition>, McpError>;

    /// Call one tool. Server-side tool failures come back as
    /// `is_error: true` results, not JSON-RPC errors.
    async fn call_tool(
        &self,
        name: &str,
        arguments: Value,
    ) -> std::result::Result<CallToolResult, McpError>;

    /// Call with workspace context. Remote transports can ignore it;
    /// stdio transports use it to select a workspace-confined process.
    async fn call_tool_with_context(
        &self,
        name: &str,
        arguments: Value,
        _ctx: &ToolContext,
    ) -> std::result::Result<CallToolResult, McpError> {
        self.call_tool(name, arguments).await
    }

    /// Best-effort teardown (kills a stdio child; HTTP is a no-op).
    async fn shutdown(&self);
}

/// Connect to one server, performing the `initialize` handshake
/// and `notifications/initialized`. Fails when the transport
/// cannot start or the handshake errors — the caller disables
/// only this server and continues (ADR 0009).
///
/// # Errors
///
/// Returns [`McpError`] for spawn/HTTP failures, malformed
/// handshake responses, or JSON-RPC errors.
pub async fn connect(
    id: &str,
    config: &ServerConfig,
) -> std::result::Result<Arc<dyn McpClient>, McpError> {
    match config.transport {
        Transport::Stdio => {
            let command = config
                .command
                .as_deref()
                .ok_or_else(|| McpError::Config(format!("stdio server {id:?} has no command")))?;
            Ok(Arc::new(
                StdioClientManager::connect(id, command, &config.args, &config.env).await?,
            ))
        }
        Transport::Http => {
            let url = config
                .url
                .as_deref()
                .ok_or_else(|| McpError::Config(format!("http server {id:?} has no url")))?;
            Ok(Arc::new(
                HttpClient::connect(id, url, &config.headers).await?,
            ))
        }
    }
}
