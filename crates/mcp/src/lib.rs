//! MCP client (Phase 3.6). Direction decided in ADR 0009:
//! stdio first, Streamable HTTP second, `rmcp` primary with a
//! hand-rolled JSON-RPC fallback if `rmcp` does not fit.
//!
//! Phase 1 establishes only the [`Transport`] enum.

pub mod transport;

pub use transport::Transport;
