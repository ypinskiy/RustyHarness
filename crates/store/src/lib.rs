//! Persistence: global/workspace path resolution (Phase 1), then
//! workspaces, sessions, config, and export (Phase 5).
//!
//! [`paths`] is the single place that knows where things live:
//! the global directory (ADR 0013) and each workspace's
//! `.rustyharness/` directory (PLAN §5.1/§5.2).

pub mod paths;

pub use paths::{GlobalPaths, WorkspacePaths};
