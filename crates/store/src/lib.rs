//! Persistence: global/workspace path resolution (Phase 1), then
//! workspaces, sessions, config, and export (Phase 5).
//!
//! [`paths`] is the single place that knows where things live:
//! the global directory (ADR 0013) and each workspace's
//! `.rustyharness/` directory (PLAN §5.1/§5.2).

pub mod config;
pub mod error;
pub mod export;
pub mod paths;
pub mod session;
pub mod workspaces;

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
pub use config::OsKeyStore;
pub use config::{
    AppConfig, CompactionSettings, DiagnosticsSettings, GeneralSettings, KeyStore, MemoryKeyStore,
    ProviderConfig, load_api_key, load_config, save_api_key, save_config,
};
pub use error::StoreError;
pub use export::{export_json, export_jsonl, export_markdown, format_timestamp};
pub use paths::{GlobalPaths, WorkspacePaths};
pub use session::{
    ArchiveBatch, ResumeWarning, SCHEMA_VERSION, Session, SessionStats, SessionStore, TurnRecord,
    resume_warnings,
};
pub use workspaces::{WorkspaceEntry, WorkspaceRegistry, WorkspaceToolPolicy};
