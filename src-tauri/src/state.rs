//! Application state shared by Tauri commands: config,
//! workspace registry, session store, loaded tools, the
//! active run, and pending approval/`ask_user` requests.

use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use harness_core::{ApprovalDecision, CancellationToken, hooks::AskUserQuestion};
use serde::Serialize;
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::tools::ToolState;

pub type PendingId = String;
pub type SessionApprovalMap = std::collections::HashMap<
    (Uuid, Uuid),
    Arc<std::sync::Mutex<std::collections::HashSet<String>>>,
>;

/// Serializable view of a workspace (sidebar).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkspaceView {
    pub id: String,
    pub path: String,
    pub name: String,
    pub last_opened_at: String,
}

/// Serializable view of a session (sidebar).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionView {
    pub id: String,
    pub workspace_id: String,
    pub title: String,
    pub updated_at: String,
    pub turn_count: usize,
}

/// Serializable view of a provider (Settings / picker).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProviderView {
    pub id: String,
    pub name: String,
    pub base_url: Option<String>,
    pub default_model: Option<String>,
    pub thinking_style: Option<String>,
    pub has_key: bool,
    /// Custom headers, returned so editing a provider does not
    /// silently wipe them (the edit form previously hardcoded
    /// an empty map).
    pub headers: std::collections::BTreeMap<String, String>,
}

/// Serializable view of a loaded tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ToolView {
    pub name: String,
    pub description: String,
    pub args_schema: serde_json::Value,
    pub side_effects: String,
    pub version: String,
    pub builtin: Option<bool>,
    pub enabled: bool,
    /// `None` inherits the global enabled setting.
    pub workspace_enabled: Option<bool>,
    /// `None` inherits the global auto-approve setting.
    pub workspace_auto_approve: Option<bool>,
    /// A bundled built-in whose folder is currently missing.
    pub missing: bool,
}

/// Serializable settings (keys never leave the backend).
#[derive(Debug, Serialize)]
pub struct SettingsView {
    pub general: store::GeneralSettings,
    pub diagnostics: store::DiagnosticsSettings,
    pub compaction: store::CompactionSettings,
    pub providers: Vec<ProviderView>,
    pub model_overrides: std::collections::BTreeMap<String, provider::ModelCapabilityOverrides>,
}

/// The currently running turn, if any.
#[derive(Default)]
pub struct ActiveRun {
    pub workspace_id: Option<Uuid>,
    pub session_id: Option<Uuid>,
    pub run_id: Option<Uuid>,
    pub token: Option<CancellationToken>,
    /// Queue-mode messages, sent in order after the turn.
    pub queued: VecDeque<harness_core::hooks::SteerMessage>,
    /// Steer-mode messages, injected between tool batches.
    pub steer: VecDeque<harness_core::hooks::SteerMessage>,
}

/// Requests blocked on a frontend answer.
#[derive(Debug, Default)]
pub struct PendingRequests {
    pub run_id: Option<Uuid>,
    pub ask_user: std::collections::HashMap<PendingId, oneshot::Sender<Option<String>>>,
    pub approvals: std::collections::HashMap<PendingId, oneshot::Sender<ApprovalDecision>>,
    /// Session id the pending question belongs to (for UI state).
    pub active_ask: Option<(PendingId, AskUserQuestion)>,
    pub active_approval: Option<(PendingId, harness_core::ApprovalRequest)>,
}

impl PendingRequests {
    pub fn clear_all(&mut self) {
        self.ask_user.clear();
        self.approvals.clear();
        self.active_ask = None;
        self.active_approval = None;
    }
}

/// Backend state. All fields are behind `Mutex` (except the
/// session store, which is stateless) so commands stay simple.
pub struct Backend {
    pub global: store::GlobalPaths,
    pub config: Mutex<store::AppConfig>,
    pub workspaces: Mutex<store::WorkspaceRegistry>,
    pub sessions: store::SessionStore,
    pub tools: Mutex<ToolState>,
    pub active: Mutex<ActiveRun>,
    /// Serializes agent runs so an old task cannot save over a newer run.
    pub run_lock: tokio::sync::Mutex<()>,
    pub pending: Mutex<PendingRequests>,
    /// Session-scoped tool approvals shared by all runs of a session.
    pub session_approvals: Mutex<SessionApprovalMap>,
    /// model id -> context window, from probe / metadata.
    pub context_windows: Mutex<std::collections::HashMap<String, usize>>,
    /// model id -> last probed capabilities. Overrides are applied when
    /// capabilities are read, so saved settings always take effect.
    pub model_capabilities: Mutex<std::collections::HashMap<String, provider::ModelCapabilities>>,
    /// Live file watcher for the selected workspace (Phase 7).
    pub watcher: Mutex<Option<notify::RecommendedWatcher>>,
    /// Launch-time MCP connection health by server id.
    pub mcp_health: Mutex<std::collections::HashMap<String, bool>>,
    /// Last compaction failure, for the UI indicator.
    pub last_compaction_error: Mutex<Option<String>>,
    pub compaction_failure_count: Mutex<usize>,
    pub global_dir: PathBuf,
}

impl Backend {
    /// Resolve the global directory and load persisted state.
    /// Tool loading (seeding + discovery + MCP) happens
    /// asynchronously at startup via [`Self::load_tools`].
    ///
    /// # Errors
    ///
    /// Returns an error when the global directory cannot be
    /// resolved or persisted state is corrupt.
    pub fn init() -> Result<Self, Box<dyn std::error::Error>> {
        let global = store::GlobalPaths::resolve()?;
        let root = global.root().to_path_buf();
        let config = store::load_config(&global.config_file())?;
        let workspaces = store::WorkspaceRegistry::load(root.join("workspaces.json"))?;
        let sessions = store::SessionStore::new(global.sessions_dir());
        Ok(Self {
            global_dir: root,
            global,
            config: Mutex::new(config),
            workspaces: Mutex::new(workspaces),
            sessions,
            tools: Mutex::new(ToolState::empty()),
            active: Mutex::new(ActiveRun::default()),
            run_lock: tokio::sync::Mutex::new(()),
            pending: Mutex::new(PendingRequests::default()),
            session_approvals: Mutex::new(std::collections::HashMap::new()),
            context_windows: Mutex::new(std::collections::HashMap::new()),
            model_capabilities: Mutex::new(std::collections::HashMap::new()),
            watcher: Mutex::new(None),
            mcp_health: Mutex::new(std::collections::HashMap::new()),
            last_compaction_error: Mutex::new(None),
            compaction_failure_count: Mutex::new(0),
        })
    }

    /// Test-only constructor over an explicit root.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn init_from_root(root: PathBuf) -> Self {
        let global = store::GlobalPaths::from_root(root.clone());
        let sessions_root = global.sessions_dir();
        let config_file = global.config_file();
        Self {
            global_dir: root.clone(),
            global,
            config: Mutex::new(store::load_config(&config_file).unwrap_or_default()),
            workspaces: Mutex::new(
                store::WorkspaceRegistry::load(root.join("workspaces.json")).unwrap_or_default(),
            ),
            sessions: store::SessionStore::new(sessions_root),
            tools: Mutex::new(ToolState::empty()),
            active: Mutex::new(ActiveRun::default()),
            run_lock: tokio::sync::Mutex::new(()),
            pending: Mutex::new(PendingRequests::default()),
            session_approvals: Mutex::new(std::collections::HashMap::new()),
            context_windows: Mutex::new(std::collections::HashMap::new()),
            model_capabilities: Mutex::new(std::collections::HashMap::new()),
            watcher: Mutex::new(None),
            mcp_health: Mutex::new(std::collections::HashMap::new()),
            last_compaction_error: Mutex::new(None),
            compaction_failure_count: Mutex::new(0),
        }
    }

    /// (Re)start the skills/context/project-file watcher for a
    /// workspace, emitting `loaded-change` events as the user
    /// or agent edits files.
    /// Best-effort shutdown of every stdio/HTTP MCP client. Stdio
    /// managers also kill their children on drop as a fallback.
    pub async fn shutdown_mcp(&self) {
        let clients = self
            .tools
            .lock()
            .unwrap()
            .mcp_tools
            .iter()
            .map(|spec| spec.client.clone())
            .collect::<Vec<_>>();
        for client in clients {
            client.shutdown().await;
        }
    }

    pub fn restart_watcher(&self, app: &tauri::AppHandle, workspace_root: &std::path::Path) {
        use tauri::Emitter;
        let (tx, mut rx) = tokio::sync::mpsc::channel(16);
        let app_clone = app.clone();
        let runtime = tauri::async_runtime::handle();
        let watcher_runtime = runtime.inner().clone();
        runtime.spawn(async move {
            while let Some(change) = rx.recv().await {
                let _ = app_clone.emit("loaded-change", change);
            }
        });
        if let Ok(watcher) =
            skills::watch_with_runtime(&self.global_dir, workspace_root, tx, &watcher_runtime)
        {
            *self.watcher.lock().unwrap() = Some(watcher);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_from_root_starts_empty() {
        let root = tempfile::tempdir().unwrap();
        let backend = Backend::init_from_root(root.path().to_path_buf());
        assert_eq!(backend.config.lock().unwrap().providers, Vec::new());
        assert_eq!(backend.workspaces.lock().unwrap().list().len(), 0);
        assert_eq!(backend.tools.lock().unwrap().list(), Vec::new());
    }
}
