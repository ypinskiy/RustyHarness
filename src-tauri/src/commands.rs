//! Tauri commands: the frontend's API into the backend. Each
//! command is a thin wrapper over [`Backend`] state; the heavy
//! lifting lives in [`crate::run`] and the `store`/`skills`
//! crates so it stays testable without a Tauri runtime.

use std::{path::PathBuf, sync::Arc};

use harness_core::{ApprovalDecision, CancellationToken, hooks::StreamEvent};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State, ipc::Channel};
use uuid::Uuid;

use crate::{
    run::{ApprovalPrompt, AskUserPrompt},
    state::{Backend, ProviderView, SessionView, SettingsView, ToolView, WorkspaceView},
};

fn err<T>(message: impl Into<String>) -> Result<T, String> {
    Err(message.into())
}

/// Health-check payload returned to the frontend.
#[derive(Debug, Serialize)]
pub struct HealthCheck {
    pub ok: bool,
    pub version: &'static str,
    pub global_dir: Option<String>,
}

#[tauri::command]
pub fn health_check(backend: State<'_, Arc<Backend>>) -> HealthCheck {
    HealthCheck {
        ok: true,
        version: env!("CARGO_PKG_VERSION"),
        global_dir: Some(backend.global_dir.display().to_string()),
    }
}

// ---------------------------------------------------------------------------
// Workspaces
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn list_workspaces(backend: State<'_, Arc<Backend>>) -> Vec<WorkspaceView> {
    backend
        .workspaces
        .lock()
        .unwrap()
        .list()
        .iter()
        .map(|entry| WorkspaceView {
            id: entry.id.to_string(),
            path: entry.path.display().to_string(),
            name: entry.name.clone(),
            last_opened_at: entry.last_opened_at.to_rfc3339(),
        })
        .collect()
}

#[tauri::command]
pub fn add_workspace(
    backend: State<'_, Arc<Backend>>,
    path: String,
) -> Result<WorkspaceView, String> {
    let mut workspaces = backend.workspaces.lock().unwrap();
    let entry = workspaces
        .add(PathBuf::from(&path))
        .map_err(|e| e.to_string())?
        .clone();
    Ok(WorkspaceView {
        id: entry.id.to_string(),
        path: entry.path.display().to_string(),
        name: entry.name,
        last_opened_at: entry.last_opened_at.to_rfc3339(),
    })
}

#[tauri::command]
pub fn rename_workspace(
    backend: State<'_, Arc<Backend>>,
    id: String,
    name: String,
) -> Result<(), String> {
    let id = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    backend
        .workspaces
        .lock()
        .unwrap()
        .rename(id, &name)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn remove_workspace(backend: State<'_, Arc<Backend>>, id: String) -> Result<(), String> {
    let id = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    backend
        .workspaces
        .lock()
        .unwrap()
        .remove(id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn select_workspace(
    app: AppHandle,
    backend: State<'_, Arc<Backend>>,
    id: String,
) -> Result<(), String> {
    let id = Uuid::parse_str(&id).map_err(|e| e.to_string())?;
    let path = backend
        .workspaces
        .lock()
        .unwrap()
        .get(id)
        .map(|entry| entry.path.clone());
    backend
        .workspaces
        .lock()
        .unwrap()
        .touch(id)
        .map_err(|e| e.to_string())?;
    if let Some(path) = path {
        backend.restart_watcher(&app, &path);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Sessions
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn list_sessions(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
) -> Result<Vec<SessionView>, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    Ok(backend
        .sessions
        .list(workspace_id)
        .iter()
        .map(|session| SessionView {
            id: session.id.to_string(),
            workspace_id: session.workspace_id.to_string(),
            title: session.title.clone(),
            updated_at: session.updated_at.to_rfc3339(),
            turn_count: session.stats.turn_count,
        })
        .collect())
}

#[tauri::command]
pub fn create_session(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
) -> Result<SessionView, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let session = backend.sessions.create(workspace_id);
    backend.sessions.save(&session).map_err(|e| e.to_string())?;
    Ok(SessionView {
        id: session.id.to_string(),
        workspace_id: session.workspace_id.to_string(),
        title: session.title,
        updated_at: session.updated_at.to_rfc3339(),
        turn_count: 0,
    })
}

#[tauri::command]
pub fn load_session(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    session_id: String,
) -> Result<store::Session, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let session_id = Uuid::parse_str(&session_id).map_err(|e| e.to_string())?;
    backend
        .sessions
        .load(workspace_id, session_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn rename_session(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    session_id: String,
    title: String,
) -> Result<(), String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let session_id = Uuid::parse_str(&session_id).map_err(|e| e.to_string())?;
    backend
        .sessions
        .rename(workspace_id, session_id, &title)
        .map_err(|e| e.to_string())
        .map(|_| ())
}

#[tauri::command]
pub fn delete_session(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    session_id: String,
) -> Result<(), String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let session_id = Uuid::parse_str(&session_id).map_err(|e| e.to_string())?;
    backend
        .sessions
        .delete(workspace_id, session_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn fork_session(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    session_id: String,
    message_id: String,
) -> Result<SessionView, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let session_id = Uuid::parse_str(&session_id).map_err(|e| e.to_string())?;
    let session = backend
        .sessions
        .load(workspace_id, session_id)
        .map_err(|e| e.to_string())?;
    let forked = session.fork(&message_id).map_err(|e| e.to_string())?;
    backend.sessions.save(&forked).map_err(|e| e.to_string())?;
    Ok(SessionView {
        id: forked.id.to_string(),
        workspace_id: forked.workspace_id.to_string(),
        title: forked.title,
        updated_at: forked.updated_at.to_rfc3339(),
        turn_count: 0,
    })
}

#[tauri::command]
pub fn export_session(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    session_id: String,
    format: String,
) -> Result<String, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let session_id = Uuid::parse_str(&session_id).map_err(|e| e.to_string())?;
    let session = backend
        .sessions
        .load(workspace_id, session_id)
        .map_err(|e| e.to_string())?;
    let name = backend
        .workspaces
        .lock()
        .unwrap()
        .get(workspace_id)
        .map_or_else(|| "workspace".to_string(), |entry| entry.name.clone());
    Ok(match format.as_str() {
        "markdown" | "md" => store::export_markdown(&session, &name),
        "json" => store::export_json(&session),
        "jsonl" => store::export_jsonl(&session),
        other => return err(format!("unknown export format: {other}")),
    })
}

// ---------------------------------------------------------------------------
// Running turns
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn send_message(
    backend: State<'_, Arc<Backend>>,
    channel: Channel<StreamEvent>,
    approval_channel: Channel<ApprovalPrompt>,
    ask_user_channel: Channel<AskUserPrompt>,
    session_id: String,
    text: String,
    provider_id: String,
    model: String,
    thinking: String,
    attachments: Vec<harness_core::Attachment>,
) -> Result<(), String> {
    let session_id = Uuid::parse_str(&session_id).map_err(|e| e.to_string())?;
    let session = backend
        .sessions
        .load(
            backend
                .active
                .lock()
                .unwrap()
                .workspace_id
                .ok_or("no workspace selected")?,
            session_id,
        )
        .map_err(|e| e.to_string())?;
    let workspace_id = session.workspace_id;
    let workspace_root = backend
        .workspaces
        .lock()
        .unwrap()
        .get(workspace_id)
        .map(|entry| entry.path.clone())
        .ok_or("workspace not registered")?;
    let token = CancellationToken::new();
    {
        let mut active = backend.active.lock().unwrap();
        if let Some(previous) = active.token.take() {
            previous.cancel();
        }
        active.workspace_id = Some(workspace_id);
        active.session_id = Some(session_id);
        active.token = Some(token.clone());
        active.queued.clear();
        active.steer.clear();
    }
    let backend = backend.inner().clone();
    tauri::async_runtime::spawn(crate::run::run_turn_task(
        backend,
        session_id,
        workspace_id,
        workspace_root,
        text,
        provider_id,
        model,
        thinking,
        attachments,
        channel,
        approval_channel,
        ask_user_channel,
        token,
    ));
    Ok(())
}

#[tauri::command]
pub fn cancel_run(backend: State<'_, Arc<Backend>>) {
    if let Some(token) = backend.active.lock().unwrap().token.take() {
        token.cancel();
    }
    backend.pending.lock().unwrap().clear_all();
}

#[tauri::command]
pub fn enqueue_message(backend: State<'_, Arc<Backend>>, text: String) {
    backend.active.lock().unwrap().queued.push_back(text);
}

#[tauri::command]
pub fn steer_message(backend: State<'_, Arc<Backend>>, text: String) {
    backend.active.lock().unwrap().steer.push_back(text);
}

#[tauri::command]
pub fn answer_approval(
    backend: State<'_, Arc<Backend>>,
    id: String,
    decision: String,
) -> Result<(), String> {
    let parsed = match decision.as_str() {
        "once" => ApprovalDecision::Once,
        "session" => ApprovalDecision::Session,
        "deny" => ApprovalDecision::Deny,
        other => return err(format!("unknown approval decision: {other}")),
    };
    let sender = backend
        .pending
        .lock()
        .unwrap()
        .approvals
        .remove(&id)
        .ok_or("no pending approval")?;
    let _ = sender.send(parsed);
    Ok(())
}

#[tauri::command]
pub fn answer_ask_user(
    backend: State<'_, Arc<Backend>>,
    id: String,
    answer: Option<String>,
) -> Result<(), String> {
    let sender = backend
        .pending
        .lock()
        .unwrap()
        .ask_user
        .remove(&id)
        .ok_or("no pending question")?;
    let _ = sender.send(answer);
    Ok(())
}

#[tauri::command]
pub fn dequeue_message(backend: State<'_, Arc<Backend>>, index: usize) {
    backend.active.lock().unwrap().queued.remove(index);
}

/// List workspace files for the `@` picker: recursive walk
/// skipping `.git`/`node_modules` and dot-dirs, fuzzy-matched
/// by substring (case-insensitive), capped at 50 entries.
#[tauri::command]
pub fn list_files(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    query: String,
) -> Result<Vec<String>, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let Some(workspace) = backend
        .workspaces
        .lock()
        .unwrap()
        .get(workspace_id)
        .cloned()
    else {
        return err("workspace not registered");
    };
    let needle = query.to_ascii_lowercase();
    let mut matches = Vec::new();
    let mut stack = vec![workspace.path.clone()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_string)
            else {
                continue;
            };
            if name == ".git" || name == "node_modules" || name == "target" {
                continue;
            }
            if path.is_dir() {
                if !name.starts_with('.') {
                    stack.push(path);
                }
            } else if path.is_file() {
                let relative = path
                    .strip_prefix(&workspace.path)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                if needle.is_empty() || relative.to_ascii_lowercase().contains(&needle) {
                    matches.push(relative);
                }
            }
            if matches.len() >= 50 {
                break;
            }
        }
        if matches.len() >= 50 {
            break;
        }
    }
    matches.sort();
    Ok(matches)
}

// ---------------------------------------------------------------------------
// Project files & file tree (Phase 7)
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn read_project_file(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    which: String,
) -> Result<String, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let Some(workspace) = backend
        .workspaces
        .lock()
        .unwrap()
        .get(workspace_id)
        .cloned()
    else {
        return err("workspace not registered");
    };
    let file = match which.as_str() {
        "todo" => "TODO.md",
        "scratch" => "SCRATCH.md",
        "project" => "PROJECT.md",
        other => return err(format!("unknown project file: {other}")),
    };
    std::fs::read_to_string(workspace.path.join(".rustyharness").join(file))
        .map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct TreeEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
}

/// One directory level of the workspace tree (lazy). Skips
/// `.git`, `node_modules`, `target`, and simple `.gitignore`
/// basename patterns; full gitignore semantics land in Phase 8.
#[tauri::command]
pub fn list_tree(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    path: String,
) -> Result<Vec<TreeEntry>, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let Some(workspace) = backend
        .workspaces
        .lock()
        .unwrap()
        .get(workspace_id)
        .cloned()
    else {
        return err("workspace not registered");
    };
    let root = workspace.path.join(&path);
    if !root.starts_with(&workspace.path) {
        return err("path escapes workspace");
    }
    let mut ignored: Vec<String> = Vec::new();
    if let Ok(text) = std::fs::read_to_string(workspace.path.join(".gitignore")) {
        for line in text.lines() {
            let line = line.trim();
            if !line.is_empty() && !line.starts_with('#') {
                ignored.push(line.trim_end_matches('/').to_string());
            }
        }
    }
    let mut entries: Vec<TreeEntry> = Vec::new();
    let Ok(read_dir) = std::fs::read_dir(&root) else {
        return err("directory not found");
    };
    for entry in read_dir.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if matches!(name.as_str(), ".git" | "node_modules" | "target") {
            continue;
        }
        if ignored.contains(&name) {
            continue;
        }
        let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
        let relative = entry
            .path()
            .strip_prefix(&workspace.path)
            .unwrap_or(&entry.path())
            .to_string_lossy()
            .replace('\\', "/");
        entries.push(TreeEntry {
            name,
            path: relative,
            is_dir,
        });
    }
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.cmp(&b.name)));
    Ok(entries)
}

// ---------------------------------------------------------------------------
// Git & checkpoints (Phase 8)
// ---------------------------------------------------------------------------

fn workspace_path(backend: &Backend, workspace_id: Uuid) -> Result<PathBuf, String> {
    backend
        .workspaces
        .lock()
        .unwrap()
        .get(workspace_id)
        .map(|entry| entry.path.clone())
        .ok_or_else(|| "workspace not registered".to_string())
}

#[tauri::command]
pub fn git_status(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
) -> Result<git::RepoStatus, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let path = workspace_path(&backend, workspace_id)?;
    git::GitRepo::status(&git::Git2Repo::new(), &path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn git_diff(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    path: String,
    staged: bool,
) -> Result<String, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let workspace = workspace_path(&backend, workspace_id)?;
    git::GitRepo::diff(&git::Git2Repo::new(), &workspace, &path, staged).map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct UndoView {
    pub restored: Vec<String>,
    pub unrestored: Vec<String>,
    pub conflicts: Vec<String>,
}

/// Undo the last turn: restore the newest checkpoint and append
/// an "Undid turn N" note to the transcript (ADR 0010).
#[tauri::command]
pub fn undo_last_turn(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    session_id: String,
) -> Result<UndoView, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let session_id = Uuid::parse_str(&session_id).map_err(|e| e.to_string())?;
    let workspace = workspace_path(&backend, workspace_id)?;
    let root = backend.global_dir.join("checkpoints");
    let report = git::restore_latest(&workspace, &root, &session_id.to_string())
        .map_err(|e| e.to_string())?;
    if !report.refused()
        && let Ok(mut session) = backend.sessions.load(workspace_id, session_id)
    {
        session.messages.push(harness_core::Message::new(
            harness_core::MessageRole::System,
            vec![harness_core::Block::text(format!(
                "[Undid last turn] restored {} file(s)",
                report.restored.len()
            ))],
        ));
        session.updated_at = chrono::Utc::now();
        let _ = backend.sessions.save(&session);
    }
    Ok(UndoView {
        restored: report.restored,
        unrestored: report.unrestored,
        conflicts: report.conflicts,
    })
}

// ---------------------------------------------------------------------------
// Providers & settings
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn list_providers(backend: State<'_, Arc<Backend>>) -> Vec<ProviderView> {
    let config = backend.config.lock().unwrap();
    config
        .providers
        .iter()
        .map(|provider| ProviderView {
            id: provider.id.clone(),
            name: provider.name.clone(),
            base_url: provider.base_url.clone(),
            default_model: provider.default_model.clone(),
            has_key: provider.api_key_fallback.is_some()
                || store::load_api_key(
                    &backend.global.config_file(),
                    &store::OsKeyStore,
                    &provider.id,
                )
                .is_some(),
        })
        .collect()
}

#[derive(Debug, Deserialize)]
pub struct ProviderInput {
    pub id: String,
    pub name: String,
    pub base_url: Option<String>,
    pub default_model: Option<String>,
    #[serde(default)]
    pub headers: std::collections::BTreeMap<String, String>,
}

#[tauri::command]
pub fn save_provider(backend: State<'_, Arc<Backend>>, input: ProviderInput) -> Result<(), String> {
    let mut config = backend.config.lock().unwrap();
    if let Some(existing) = config.providers.iter_mut().find(|p| p.id == input.id) {
        existing.name = input.name;
        existing.base_url = input.base_url;
        existing.default_model = input.default_model;
        existing.headers = input.headers;
    } else {
        config.providers.push(store::ProviderConfig {
            id: input.id,
            name: input.name,
            base_url: input.base_url,
            default_model: input.default_model,
            headers: input.headers,
            api_key_fallback: None,
        });
    }
    store::save_config(&backend.global.config_file(), &config).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_provider(backend: State<'_, Arc<Backend>>, id: String) -> Result<(), String> {
    let mut config = backend.config.lock().unwrap();
    config.providers.retain(|p| p.id != id);
    store::save_config(&backend.global.config_file(), &config).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_api_key(
    backend: State<'_, Arc<Backend>>,
    id: String,
    key: String,
) -> Result<bool, String> {
    store::save_api_key(&backend.global.config_file(), &store::OsKeyStore, &id, &key)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_models(
    backend: State<'_, Arc<Backend>>,
    provider_id: String,
) -> Result<Vec<provider::ModelInfo>, String> {
    let stored = backend
        .config
        .lock()
        .unwrap()
        .providers
        .iter()
        .find(|p| p.id == provider_id)
        .cloned()
        .ok_or("provider not found")?;
    let base_url = stored.base_url.clone().unwrap_or_default();
    let client = provider::OpenAiCompatibleProvider::new(provider::ProviderConfig {
        id: stored.id.clone(),
        name: stored.name,
        base_url: base_url.clone(),
        api_key: store::load_api_key(
            &backend.global.config_file(),
            &store::OsKeyStore,
            &provider_id,
        ),
        headers: stored.headers,
        default_model: stored.default_model,
        thinking_style: provider::ThinkingStyle::from_base_url(&base_url),
    })
    .map_err(|e| e.to_string())?;
    let models = provider::ChatProvider::list_models(&client)
        .await
        .map_err(|e| e.to_string())?;
    for model in &models {
        if let Some(window) = model.context_window {
            backend
                .context_windows
                .lock()
                .unwrap()
                .insert(format!("{provider_id}:{}", model.id), window as usize);
        }
    }
    Ok(models)
}

#[tauri::command]
pub fn get_settings(backend: State<'_, Arc<Backend>>) -> SettingsView {
    let config = backend.config.lock().unwrap();
    SettingsView {
        default_provider: config.general.default_provider.clone(),
        default_model: config.general.default_model.clone(),
        default_thinking: config.general.default_thinking.clone(),
        providers: config
            .providers
            .iter()
            .map(|provider| ProviderView {
                id: provider.id.clone(),
                name: provider.name.clone(),
                base_url: provider.base_url.clone(),
                default_model: provider.default_model.clone(),
                has_key: provider.api_key_fallback.is_some(),
            })
            .collect(),
    }
}

#[derive(Debug, Deserialize)]
#[allow(clippy::struct_field_names)]
pub struct GeneralInput {
    pub default_provider: Option<String>,
    pub default_model: Option<String>,
    pub default_thinking: Option<String>,
}

#[tauri::command]
pub fn set_settings(backend: State<'_, Arc<Backend>>, general: GeneralInput) -> Result<(), String> {
    let mut config = backend.config.lock().unwrap();
    config.general = store::GeneralSettings {
        default_provider: general.default_provider,
        default_model: general.default_model,
        default_thinking: general.default_thinking,
    };
    store::save_config(&backend.global.config_file(), &config).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------
// Tools, skills, dialogs
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct ToolsView {
    pub tools: Vec<ToolView>,
    pub errors: Vec<String>,
}

#[tauri::command]
pub fn list_tools(backend: State<'_, Arc<Backend>>) -> ToolsView {
    let state = backend.tools.lock().unwrap();
    ToolsView {
        tools: state.list(),
        errors: state.errors.clone(),
    }
}

#[tauri::command]
pub fn set_tool_enabled(backend: State<'_, Arc<Backend>>, name: String, enabled: bool) {
    let mut state = backend.tools.lock().unwrap();
    crate::tools::set_enabled(&backend.global_dir, &mut state, &name, enabled);
}

#[tauri::command]
pub fn restore_builtin_tool(
    app: AppHandle,
    backend: State<'_, Arc<Backend>>,
    id: String,
) -> Result<(), String> {
    let resource_dir = app.path().resource_dir().ok();
    crate::tools::restore_builtin(&backend.global_dir, resource_dir.as_deref(), &id)
}

#[derive(Debug, Serialize)]
pub struct SkillView {
    pub name: String,
    pub description: String,
    pub activation: String,
    pub source: String,
    pub enabled: bool,
}

#[tauri::command]
pub fn list_skills(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
) -> Result<Vec<SkillView>, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let Some(workspace) = backend
        .workspaces
        .lock()
        .unwrap()
        .get(workspace_id)
        .cloned()
    else {
        return err("workspace not registered");
    };
    let disabled = skills::load_disabled(&backend.global_dir);
    let mut report = skills::discover(&backend.global_dir, &workspace.path, &disabled);
    let mut views: Vec<SkillView> = report
        .skills
        .iter()
        .map(|skill| SkillView {
            name: skill.name.clone(),
            description: skill.description.clone(),
            activation: format!("{:?}", skill.activation).to_lowercase(),
            source: skill.source.label().to_string(),
            enabled: true,
        })
        .collect();
    for name in std::mem::take(&mut report.disabled) {
        views.push(SkillView {
            name,
            description: String::new(),
            activation: "on-demand".to_string(),
            source: String::new(),
            enabled: false,
        });
    }
    Ok(views)
}

#[tauri::command]
pub fn set_skill_enabled(
    backend: State<'_, Arc<Backend>>,
    name: String,
    enabled: bool,
) -> Result<(), String> {
    skills::set_enabled(&backend.global_dir, &name, enabled)
        .map_err(|e| e.to_string())
        .map(|_| ())
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    app.dialog()
        .file()
        .blocking_pick_folder()
        .and_then(|path| match path {
            tauri_plugin_dialog::FilePath::Path(p) => Some(p.display().to_string()),
            tauri_plugin_dialog::FilePath::Url(_) => None,
        })
}

#[tauri::command]
pub fn context_window(
    backend: State<'_, Arc<Backend>>,
    provider_id: String,
    model: String,
) -> Option<usize> {
    backend
        .context_windows
        .lock()
        .unwrap()
        .get(&format!("{provider_id}:{model}"))
        .copied()
}
