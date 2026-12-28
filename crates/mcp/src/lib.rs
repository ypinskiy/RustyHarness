//! MCP client (Phase 3.6). Direction decided in ADR 0009,
//! verified at implementation time: the wire protocol is
//! small enough that a minimal hand-rolled JSON-RPC 2.0
//! client behind [`McpClient`] fits better than the `rmcp`
//! SDK's churn and duplicated reqwest/hyper dependency tree.
//! The registry-facing [`McpTool`] adapter is unchanged either
//! way, so `rmcp` can be swapped in later behind the same trait.
//!
//! Transports: stdio first, Streamable HTTP second, both over
//! the same `initialize` / `tools/list` / `tools/call` surface.

pub mod client;
pub mod error;
pub mod http;
pub mod jsonrpc;
pub mod stdio;
pub mod tool;
pub mod transport;
pub mod types;

pub use client::{DEFAULT_REQUEST_TIMEOUT, McpClient, connect};
pub use error::McpError;
pub use tool::{McpStartupReport, McpTool, ServerStatus, connect_all};
pub use transport::{ServerConfig, Transport, parse_config};
pub use types::{CallToolResult, ContentBlock, ServerInfo, ToolDefinition};
