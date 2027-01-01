//! Tauri commands: the frontend's API into the backend. Each
//! command is a thin wrapper over [`Backend`] state; the heavy
//! lifting lives in [`crate::run`] and the `store`/`skills`
//! crates so it stays testable without a Tauri runtime.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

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

const REDACTED_CONFIG_VALUE: &str = "[REDACTED]";

fn is_sensitive_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    [
        "auth",
        "key",
        "token",
        "secret",
        "password",
        "passwd",
        "credential",
        "cookie",
    ]
    .iter()
    .any(|part| key.contains(part))
}

fn redact_sensitive_map(values: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    values
        .iter()
        .map(|(key, value)| {
            let redacted = is_sensitive_key(key)
                || value.to_ascii_lowercase().starts_with("bearer ")
                || harness_core::secrets::detect_and_redact(value).1;
            (
                key.clone(),
                if redacted {
                    REDACTED_CONFIG_VALUE.to_string()
                } else {
                    value.clone()
                },
            )
        })
        .collect()
}

fn merge_redacted_values(
    existing: Option<&BTreeMap<String, String>>,
    input: BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    input
        .into_iter()
        .map(|(key, value)| {
            if value == REDACTED_CONFIG_VALUE
                && let Some(existing_value) = existing.and_then(|values| values.get(&key))
            {
                return (key, existing_value.clone());
            }
            (key, value)
        })
        .collect()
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
    let entry = {
        let mut workspaces = backend.workspaces.lock().unwrap();
        workspaces
            .add(PathBuf::from(&path))
            .map_err(|e| e.to_string())?
            .clone()
    };
    skills::seed_project_files(&entry.path).map_err(|e| e.to_string())?;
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
        skills::seed_project_files(&path).map_err(|e| e.to_string())?;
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

fn session_view(session: &store::Session) -> SessionView {
    SessionView {
        id: session.id.to_string(),
        workspace_id: session.workspace_id.to_string(),
        title: session.title.clone(),
        updated_at: session.updated_at.to_rfc3339(),
        turn_count: session.stats.turn_count,
    }
}

#[tauri::command]
pub fn search_sessions(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    query: String,
) -> Result<Vec<SessionView>, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    Ok(backend
        .sessions
        .search(workspace_id, &query)
        .iter()
        .map(session_view)
        .collect())
}

/// Import a full JSON session export into a workspace. A fresh session
/// id is always assigned so importing the same file twice is safe.
#[tauri::command]
pub fn import_session(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    json: String,
) -> Result<SessionView, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let mut imported: store::Session =
        serde_json::from_str(&json).map_err(|e| format!("invalid session JSON: {e}"))?;
    imported.id = Uuid::new_v4();
    imported.workspace_id = workspace_id;
    imported.schema_version = store::SCHEMA_VERSION;
    imported.created_at = chrono::Utc::now();
    imported.updated_at = imported.created_at;
    if imported.title.trim().is_empty() {
        imported.title = "Imported session".to_string();
    }
    backend
        .sessions
        .save(&imported)
        .map_err(|e| e.to_string())?;
    Ok(session_view(&imported))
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

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ResumeWarningView {
    VersionChanged {
        tool: String,
        was: String,
        now: String,
    },
    Disabled {
        tool: String,
    },
    Removed {
        tool: String,
    },
}

/// Compare the session's tool-version snapshot with the
/// currently loaded tools (§3.32).
#[tauri::command]
pub fn resume_warnings(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    session_id: String,
) -> Result<Vec<ResumeWarningView>, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let session_id = Uuid::parse_str(&session_id).map_err(|e| e.to_string())?;
    let session = backend
        .sessions
        .load(workspace_id, session_id)
        .map_err(|e| e.to_string())?;
    let state = backend.tools.lock().unwrap();
    let available: Vec<tools::ToolInfo> = state.build_registry().list();
    Ok(
        store::resume_warnings(&session, &available, &state.disabled)
            .into_iter()
            .map(|warning| match warning {
                store::ResumeWarning::VersionChanged { tool, was, now } => {
                    ResumeWarningView::VersionChanged { tool, was, now }
                }
                store::ResumeWarning::Disabled { tool } => ResumeWarningView::Disabled { tool },
                store::ResumeWarning::Removed { tool } => ResumeWarningView::Removed { tool },
            })
            .collect(),
    )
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

fn delete_session_resources(
    backend: &Backend,
    workspace_id: Uuid,
    session_id: Uuid,
) -> Result<(), String> {
    backend
        .session_approvals
        .lock()
        .unwrap()
        .remove(&(workspace_id, session_id));
    backend
        .sessions
        .delete(workspace_id, session_id)
        .map_err(|e| e.to_string())?;
    let checkpoint_dir = backend
        .global_dir
        .join("checkpoints")
        .join(session_id.to_string());
    if checkpoint_dir.exists() {
        std::fs::remove_dir_all(&checkpoint_dir).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn delete_session(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    session_id: String,
) -> Result<(), String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let session_id = Uuid::parse_str(&session_id).map_err(|e| e.to_string())?;
    cancel_active_run_for(backend.inner().as_ref(), workspace_id, session_id);
    let _permit = backend.run_lock.lock().await;
    // A new send may have registered while we waited for the lock.
    // Cancel it too if it targets the session being deleted.
    cancel_active_run_for(backend.inner().as_ref(), workspace_id, session_id);
    delete_session_resources(backend.inner().as_ref(), workspace_id, session_id)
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

fn resolve_send_target(
    backend: &Backend,
    workspace_id: Uuid,
    session_id: Uuid,
) -> Result<(Uuid, PathBuf), String> {
    let session = backend
        .sessions
        .load(workspace_id, session_id)
        .map_err(|e| e.to_string())?;
    if session.workspace_id != workspace_id {
        return err("session does not belong to the selected workspace");
    }
    let workspace_root = backend
        .workspaces
        .lock()
        .unwrap()
        .get(workspace_id)
        .map(|entry| entry.path.clone())
        .ok_or("workspace not registered")?;
    Ok((session.workspace_id, workspace_root))
}

#[tauri::command]
pub fn send_message(
    backend: State<'_, Arc<Backend>>,
    channel: Channel<StreamEvent>,
    approval_channel: Channel<ApprovalPrompt>,
    ask_user_channel: Channel<AskUserPrompt>,
    workspace_id: String,
    session_id: String,
    text: String,
    provider_id: String,
    model: String,
    thinking: String,
    attachments: Vec<harness_core::Attachment>,
) -> Result<(), String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let session_id = Uuid::parse_str(&session_id).map_err(|e| e.to_string())?;
    let (workspace_id, workspace_root) =
        resolve_send_target(backend.inner().as_ref(), workspace_id, session_id)?;
    let token = CancellationToken::new();
    let run_id = Uuid::new_v4();
    {
        let mut active = backend.active.lock().unwrap();
        if let Some(previous) = active.token.take() {
            previous.cancel();
        }
        active.workspace_id = Some(workspace_id);
        active.session_id = Some(session_id);
        active.run_id = Some(run_id);
        active.token = Some(token.clone());
        active.queued.clear();
        active.steer.clear();
    }
    {
        let mut pending = backend.pending.lock().unwrap();
        pending.clear_all();
        pending.run_id = Some(run_id);
    }
    let backend = backend.inner().clone();
    tauri::async_runtime::spawn(crate::run::run_turn_task(
        backend,
        run_id,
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

fn cancel_active_run_for(backend: &Backend, workspace_id: Uuid, session_id: Uuid) {
    let targeted = {
        let active = backend.active.lock().unwrap();
        active.workspace_id == Some(workspace_id) && active.session_id == Some(session_id)
    };
    if targeted {
        cancel_active_run(backend);
    }
}

fn cancel_active_run(backend: &Backend) {
    let token = {
        let mut active = backend.active.lock().unwrap();
        let token = active.token.take();
        active.run_id = None;
        active.workspace_id = None;
        active.session_id = None;
        active.queued.clear();
        active.steer.clear();
        token
    };
    if let Some(token) = token {
        token.cancel();
    }
    let mut pending = backend.pending.lock().unwrap();
    pending.clear_all();
    pending.run_id = None;
}

#[tauri::command]
pub async fn cancel_run(backend: State<'_, Arc<Backend>>) -> Result<(), String> {
    cancel_active_run(backend.inner().as_ref());
    // Wait until the old task has persisted its final partial state and
    // released the run lock before callers reload or delete the session.
    let _permit = backend.run_lock.lock().await;
    Ok(())
}

#[tauri::command]
pub fn enqueue_message(
    backend: State<'_, Arc<Backend>>,
    text: String,
    attachments: Vec<harness_core::Attachment>,
) {
    backend
        .active
        .lock()
        .unwrap()
        .queued
        .push_back(harness_core::hooks::SteerMessage { text, attachments });
}

#[tauri::command]
pub fn steer_message(
    backend: State<'_, Arc<Backend>>,
    text: String,
    attachments: Vec<harness_core::Attachment>,
) {
    backend
        .active
        .lock()
        .unwrap()
        .steer
        .push_back(harness_core::hooks::SteerMessage { text, attachments });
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
    let root = workspace.path.canonicalize().map_err(|e| e.to_string())?;
    let needle = query.to_ascii_lowercase();
    let mut matches = Vec::new();
    let mut builder = ignore::WalkBuilder::new(&root);
    builder
        .standard_filters(true)
        .hidden(false)
        .follow_links(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .filter_entry(|entry| {
            let name = entry.file_name().to_string_lossy();
            !matches!(name.as_ref(), ".git" | "node_modules" | "target")
                && !entry.file_type().is_some_and(|kind| kind.is_symlink())
        });
    for result in builder.build() {
        let Ok(entry) = result else {
            continue;
        };
        if !entry.file_type().is_some_and(|kind| kind.is_file()) {
            continue;
        }
        let Ok(path) = entry.path().canonicalize() else {
            continue;
        };
        if !path.starts_with(&root) {
            continue;
        }
        let Ok(relative) = path.strip_prefix(&root) else {
            continue;
        };
        let relative = relative.to_string_lossy().replace('\\', "/");
        if needle.is_empty() || relative.to_ascii_lowercase().contains(&needle) {
            matches.push(relative);
        }
        if matches.len() >= 50 {
            break;
        }
    }
    matches.sort();
    Ok(matches)
}

/// Read one text attachment from the selected workspace. The path is
/// canonicalized before reading, and both size and UTF-8/binary checks are
/// enforced at the trust boundary.
#[tauri::command]
pub fn read_attachment(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    path: String,
) -> Result<String, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let workspace = backend
        .workspaces
        .lock()
        .unwrap()
        .get(workspace_id)
        .cloned()
        .ok_or("workspace not registered")?;
    let root = workspace.path.canonicalize().map_err(|e| e.to_string())?;
    let target = root.join(&path).canonicalize().map_err(|e| e.to_string())?;
    if !target.starts_with(&root) {
        return err("path escapes workspace");
    }
    let metadata = std::fs::metadata(&target).map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > 1_000_000 {
        return err("attachment must be a text file no larger than 1 MB");
    }
    let bytes = std::fs::read(&target).map_err(|e| e.to_string())?;
    if bytes.contains(&0) {
        return err("binary attachments are not supported");
    }
    String::from_utf8(bytes).map_err(|_| "attachment is not valid UTF-8 text".to_string())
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
    let path = skills::confined_path(
        &workspace.path,
        PathBuf::from(".rustyharness").join(file).as_path(),
        false,
    )
    .map_err(|e| e.to_string())?;
    std::fs::read_to_string(path).map_err(|e| e.to_string())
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
    let workspace_root = workspace.path.canonicalize().map_err(|e| e.to_string())?;
    let root = workspace_root
        .join(&path)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !root.starts_with(&workspace_root) {
        return err("path escapes workspace");
    }
    let relative_depth = root
        .strip_prefix(&workspace_root)
        .map_err(|e| e.to_string())?
        .components()
        .count();
    let mut builder = ignore::WalkBuilder::new(&workspace_root);
    builder
        .max_depth(Some(relative_depth + 1))
        .standard_filters(true)
        .hidden(false)
        .follow_links(false)
        .git_ignore(true)
        .git_global(true)
        .git_exclude(true)
        .filter_entry(|entry| {
            let name = entry.file_name().to_string_lossy();
            !matches!(name.as_ref(), ".git" | "node_modules" | "target")
                && !entry.file_type().is_some_and(|kind| kind.is_symlink())
        });
    let mut entries: Vec<TreeEntry> = Vec::new();
    for result in builder.build() {
        let Ok(entry) = result else {
            continue;
        };
        if entry.depth() == 0 || entry.path().parent() != Some(root.as_path()) {
            continue;
        }
        let Some(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let relative = entry
            .path()
            .strip_prefix(&workspace_root)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        entries.push(TreeEntry {
            name,
            path: relative,
            is_dir: kind.is_dir(),
        });
    }
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.cmp(&b.name)));
    Ok(entries)
}

// ---------------------------------------------------------------------------
// Compaction (Phase 9.5)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
pub struct CompactNowView {
    pub compacted: bool,
    pub message: String,
    pub tokens_before: Option<usize>,
    pub tokens_after: Option<usize>,
}

/// Manual compaction (PLAN §9.9): reports "nothing to compact"
/// instead of erroring; refused while a run is active.
#[tauri::command]
pub async fn compact_now(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    session_id: String,
) -> Result<CompactNowView, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let session_id = Uuid::parse_str(&session_id).map_err(|e| e.to_string())?;
    if backend.active.lock().unwrap().token.is_some() {
        return Err("cannot compact while a run is active".to_string());
    }
    let _permit = backend.run_lock.lock().await;
    if backend.active.lock().unwrap().token.is_some() {
        return Err("cannot compact while a run is active".to_string());
    }
    let mut session = backend
        .sessions
        .load(workspace_id, session_id)
        .map_err(|e| e.to_string())?;
    let provider_id = session
        .provider_id
        .clone()
        .ok_or("no provider selected for this session")?;
    let model = session.model.clone().ok_or("no model selected")?;
    let workspace = workspace_path(&backend, workspace_id)?;
    let sources = harness_core::load_prompt_sources(&backend.global_dir, &workspace);
    let system_prompt = harness_core::build_system_prompt(&sources);
    match crate::run::attempt_compaction(
        &backend,
        &session.messages,
        &provider_id,
        &model,
        &system_prompt,
        true,
    )
    .await
    {
        crate::run::CompactionOutcome::Compacted {
            new_history,
            archive_batch,
            model,
            tokens_before,
            tokens_after,
            duration_ms,
            ..
        } => {
            session
                .archived_messages
                .extend(archive_batch.messages.iter().cloned());
            session.archive_batches.push(archive_batch);
            session.messages = new_history;
            session.updated_at = chrono::Utc::now();
            backend.sessions.save(&session).map_err(|e| e.to_string())?;
            Ok(CompactNowView {
                compacted: true,
                message: format!(
                    "Compacted by {model} — {tokens_before} → {tokens_after} tokens (est.) in {duration_ms} ms"
                ),
                tokens_before: Some(tokens_before),
                tokens_after: Some(tokens_after),
            })
        }
        crate::run::CompactionOutcome::NotNeeded { reason } => Ok(CompactNowView {
            compacted: false,
            message: format!("Nothing to compact ({reason})"),
            tokens_before: None,
            tokens_after: None,
        }),
        crate::run::CompactionOutcome::Failed { error } => {
            *backend.last_compaction_error.lock().unwrap() = Some(error.clone());
            *backend.compaction_failure_count.lock().unwrap() += 1;
            Err(format!("compaction failed: {error}"))
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CompactionStatusView {
    pub last_error: Option<String>,
    pub failure_count: usize,
}

#[tauri::command]
pub fn compaction_status(backend: State<'_, Arc<Backend>>) -> CompactionStatusView {
    CompactionStatusView {
        last_error: backend.last_compaction_error.lock().unwrap().clone(),
        failure_count: *backend.compaction_failure_count.lock().unwrap(),
    }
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
pub async fn undo_last_turn(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    session_id: String,
) -> Result<UndoView, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let session_id = Uuid::parse_str(&session_id).map_err(|e| e.to_string())?;
    cancel_active_run_for(backend.inner().as_ref(), workspace_id, session_id);
    let _permit = backend.run_lock.lock().await;
    cancel_active_run_for(backend.inner().as_ref(), workspace_id, session_id);
    let workspace = workspace_path(&backend, workspace_id)?;
    let root = backend.global_dir.join("checkpoints");
    let report = git::restore_latest(&workspace, &root, &session_id.to_string())
        .map_err(|e| e.to_string())?;
    if !report.refused() {
        let mut session = backend
            .sessions
            .load(workspace_id, session_id)
            .map_err(|e| e.to_string())?;
        session.messages.push(harness_core::Message::new(
            harness_core::MessageRole::System,
            vec![harness_core::Block::text(format!(
                "[Undid last turn] restored {} file(s)",
                report.restored.len()
            ))],
        ));
        session.updated_at = chrono::Utc::now();
        backend.sessions.save(&session).map_err(|e| e.to_string())?;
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
            thinking_style: provider.thinking_style.clone(),
            headers: redact_sensitive_map(&provider.headers),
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
    #[serde(default)]
    pub thinking_style: Option<String>,
}

#[tauri::command]
pub fn save_provider(backend: State<'_, Arc<Backend>>, input: ProviderInput) -> Result<(), String> {
    let mut config = backend.config.lock().unwrap();
    let existing_headers = config
        .providers
        .iter()
        .find(|provider| provider.id == input.id)
        .map(|provider| provider.headers.clone());
    let headers = merge_redacted_values(existing_headers.as_ref(), input.headers);
    if let Some(existing) = config.providers.iter_mut().find(|p| p.id == input.id) {
        existing.name = input.name;
        existing.base_url = input.base_url;
        existing.default_model = input.default_model;
        existing.headers = headers;
        existing.thinking_style = input.thinking_style;
    } else {
        config.providers.push(store::ProviderConfig {
            id: input.id,
            name: input.name,
            base_url: input.base_url,
            default_model: input.default_model,
            headers,
            thinking_style: input.thinking_style,
            api_key_fallback: None,
        });
    }
    store::save_config(&backend.global.config_file(), &config).map_err(|e| e.to_string())
}

/// Build a provider client from unsaved form input (Phase 9:
/// Fetch models / Test connection before saving).
fn resolve_thinking_style(override_value: Option<&str>, base_url: &str) -> provider::ThinkingStyle {
    override_value
        .and_then(|value| {
            serde_json::from_value::<provider::ThinkingStyle>(serde_json::Value::String(
                value.to_owned(),
            ))
            .ok()
        })
        .unwrap_or_else(|| provider::ThinkingStyle::from_base_url(base_url))
}

fn provider_from_input(
    backend: &Backend,
    input: &ProviderInput,
    api_key: Option<String>,
) -> Result<provider::OpenAiCompatibleProvider, String> {
    let base_url = input.base_url.clone().unwrap_or_default();
    let existing_headers = backend
        .config
        .lock()
        .unwrap()
        .providers
        .iter()
        .find(|provider| provider.id == input.id)
        .map(|provider| provider.headers.clone());
    let headers = merge_redacted_values(existing_headers.as_ref(), input.headers.clone());
    provider::OpenAiCompatibleProvider::new(provider::ProviderConfig {
        id: input.id.clone(),
        name: input.name.clone(),
        base_url: base_url.clone(),
        api_key,
        headers,
        default_model: input.default_model.clone(),
        thinking_style: resolve_thinking_style(input.thinking_style.as_deref(), &base_url),
    })
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn fetch_models(
    backend: State<'_, Arc<Backend>>,
    input: ProviderInput,
    api_key: Option<String>,
) -> Result<Vec<provider::ModelInfo>, String> {
    let client = provider_from_input(backend.inner().as_ref(), &input, api_key)?;
    provider::ChatProvider::list_models(&client)
        .await
        .map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct ConnectionTest {
    pub ok: bool,
    pub detail: String,
    pub model_count: usize,
}

#[tauri::command]
pub async fn test_connection(
    backend: State<'_, Arc<Backend>>,
    input: ProviderInput,
    api_key: Option<String>,
) -> Result<ConnectionTest, String> {
    let attempt = async {
        let client = provider_from_input(backend.inner().as_ref(), &input, api_key)?;
        let models = provider::ChatProvider::list_models(&client)
            .await
            .map_err(|e| e.to_string())?;
        Ok::<usize, String>(models.len())
    }
    .await;
    Ok(match attempt {
        Ok(count) => ConnectionTest {
            ok: true,
            detail: format!("Connected — {count} model(s) found"),
            model_count: count,
        },
        Err(err) => ConnectionTest {
            ok: false,
            detail: err,
            model_count: 0,
        },
    })
}

#[tauri::command]
pub fn duplicate_provider(
    backend: State<'_, Arc<Backend>>,
    id: String,
) -> Result<ProviderView, String> {
    let mut config = backend.config.lock().unwrap();
    let Some(source) = config.providers.iter().find(|p| p.id == id).cloned() else {
        return Err("provider not found".to_string());
    };
    let mut existing_id = format!("{}-copy", source.id);
    let mut suffix = 2;
    while config.providers.iter().any(|p| p.id == existing_id) {
        existing_id = format!("{}-copy-{suffix}", source.id);
        suffix += 1;
    }
    let display_name = format!("{} (copy)", source.name);
    config.providers.push(store::ProviderConfig {
        id: existing_id.clone(),
        name: display_name.clone(),
        base_url: source.base_url.clone(),
        default_model: source.default_model.clone(),
        headers: source.headers.clone(),
        thinking_style: source.thinking_style.clone(),
        api_key_fallback: None,
    });
    store::save_config(&backend.global.config_file(), &config).map_err(|e| e.to_string())?;
    Ok(ProviderView {
        id: existing_id,
        name: display_name,
        base_url: source.base_url,
        default_model: source.default_model,
        thinking_style: source.thinking_style.clone(),
        headers: redact_sensitive_map(&source.headers),
        has_key: false,
    })
}

#[tauri::command]
pub fn delete_provider(backend: State<'_, Arc<Backend>>, id: String) -> Result<(), String> {
    let mut config = backend.config.lock().unwrap();
    config.providers.retain(|p| p.id != id);
    store::save_config(&backend.global.config_file(), &config).map_err(|e| e.to_string())?;
    if let Err(error) = <store::OsKeyStore as store::KeyStore>::delete(&store::OsKeyStore, &id) {
        tracing::warn!("could not delete keyring credential for provider {id}: {error}");
    }
    Ok(())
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
        thinking_style: resolve_thinking_style(stored.thinking_style.as_deref(), &base_url),
    })
    .map_err(|e| e.to_string())?;
    let models = provider::ChatProvider::list_models(&client)
        .await
        .map_err(|e| e.to_string())?;
    for model in &models {
        let key = format!("{provider_id}:{}", model.id);
        backend
            .model_capabilities
            .lock()
            .unwrap()
            .insert(key.clone(), model.capabilities.clone());
        if let Some(window) = model.capabilities.context_window {
            backend
                .context_windows
                .lock()
                .unwrap()
                .insert(key, window as usize);
        }
    }
    Ok(models)
}

#[tauri::command]
pub fn get_settings(backend: State<'_, Arc<Backend>>) -> SettingsView {
    let config = backend.config.lock().unwrap();
    SettingsView {
        general: config.general.clone(),
        diagnostics: config.diagnostics.clone(),
        compaction: config.compaction.clone(),
        providers: config
            .providers
            .iter()
            .map(|provider| ProviderView {
                id: provider.id.clone(),
                name: provider.name.clone(),
                base_url: provider.base_url.clone(),
                default_model: provider.default_model.clone(),
                thinking_style: provider.thinking_style.clone(),
                headers: redact_sensitive_map(&provider.headers),
                has_key: provider.api_key_fallback.is_some()
                    || store::load_api_key(
                        &backend.global.config_file(),
                        &store::OsKeyStore,
                        &provider.id,
                    )
                    .is_some(),
            })
            .collect(),
        model_overrides: config.model_overrides.clone(),
    }
}

#[tauri::command]
pub fn set_compaction(
    backend: State<'_, Arc<Backend>>,
    compaction: store::CompactionSettings,
) -> Result<store::CompactionSettings, String> {
    let mut config = backend.config.lock().unwrap();
    let effective = compaction.clamped();
    config.compaction = effective.clone();
    store::save_config(&backend.global.config_file(), &config).map_err(|e| e.to_string())?;
    Ok(effective)
}

#[tauri::command]
pub fn set_diagnostics(
    backend: State<'_, Arc<Backend>>,
    diagnostics: store::DiagnosticsSettings,
) -> Result<(), String> {
    let mut config = backend.config.lock().unwrap();
    config.diagnostics = diagnostics;
    store::save_config(&backend.global.config_file(), &config).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn save_model_override(
    backend: State<'_, Arc<Backend>>,
    key: String,
    overrides: provider::ModelCapabilityOverrides,
) -> Result<(), String> {
    let mut config = backend.config.lock().unwrap();
    config.model_overrides.insert(key, overrides);
    store::save_config(&backend.global.config_file(), &config).map_err(|e| e.to_string())
}

fn default_tokenizer_input() -> String {
    "auto".to_string()
}

#[derive(Debug, Deserialize)]
#[allow(clippy::struct_field_names)]
pub struct GeneralInput {
    #[serde(default)]
    pub default_provider: Option<String>,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub default_thinking: Option<String>,
    #[serde(default)]
    pub auto_approve_tools: bool,
    #[serde(default)]
    pub context_size_cap: u32,
    #[serde(default)]
    pub thinking_card_default: String,
    #[serde(default)]
    pub steer_default: String,
    #[serde(default)]
    pub checkpoint_retention: usize,
    #[serde(default)]
    pub output_truncation_cap: usize,
    #[serde(default)]
    pub secret_detection: bool,
    #[serde(default)]
    pub theme: String,
    #[serde(default)]
    pub theme_mode: String,
    #[serde(default = "default_tokenizer_input")]
    pub tokenizer: String,
    #[serde(default)]
    pub turn_cap: usize,
    #[serde(default)]
    pub verification_tools: Vec<String>,
}

#[tauri::command]
pub fn set_settings(
    backend: State<'_, Arc<Backend>>,
    // Tauri maps JS `general` to this parameter; the previous
    // `general_input` name made every call fail with a missing-
    // argument error, so General settings (incl. theme) never
    // persisted and the UI showed no confirmation.
    general: GeneralInput,
) -> Result<(), String> {
    let mut config = backend.config.lock().unwrap();
    let mut updated = config.general.clone();
    updated.default_provider = general.default_provider;
    updated.default_model = general.default_model;
    updated.default_thinking = general.default_thinking;
    updated.auto_approve_tools = general.auto_approve_tools;
    updated.context_size_cap = general.context_size_cap;
    updated.thinking_card_default = general.thinking_card_default;
    updated.steer_default = general.steer_default;
    updated.checkpoint_retention = general.checkpoint_retention;
    updated.output_truncation_cap = general.output_truncation_cap;
    updated.secret_detection = general.secret_detection;
    updated.theme = general.theme;
    updated.theme_mode = general.theme_mode;
    updated.tokenizer = general.tokenizer;
    updated.turn_cap = general.turn_cap.max(1);
    updated.verification_tools = general.verification_tools;
    let truncation_cap = updated.output_truncation_cap;
    config.general = updated;
    store::save_config(&backend.global.config_file(), &config).map_err(|e| e.to_string())?;
    // Apply truncation immediately to already-loaded tools.
    backend.tools.lock().unwrap().truncation =
        crate::tools::truncation_config_from_cap(truncation_cap);
    Ok(())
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
pub fn list_tools(backend: State<'_, Arc<Backend>>, workspace_id: Option<String>) -> ToolsView {
    let policies = workspace_id
        .and_then(|id| Uuid::parse_str(&id).ok())
        .and_then(|id| {
            backend
                .workspaces
                .lock()
                .unwrap()
                .get(id)
                .map(|entry| entry.tool_policies.clone())
        })
        .unwrap_or_default();
    let mut state = backend.tools.lock().unwrap();
    state.folder = tools::discover(&backend.global_dir.join("tools"));
    state.provenance = state
        .folder
        .loaded
        .iter()
        .map(|loaded| (loaded.manifest.name.clone(), Some(loaded.manifest.builtin)))
        .collect();
    state.refresh_missing_builtins(&backend.global_dir.join("tools"));
    let mut tools = state.list();
    for tool in &mut tools {
        if let Some(policy) = policies.get(&tool.name) {
            tool.workspace_enabled = policy.enabled;
            tool.workspace_auto_approve = policy.auto_approve;
        }
    }
    ToolsView {
        tools,
        errors: state.errors.clone(),
    }
}

#[tauri::command]
pub fn set_tool_enabled(backend: State<'_, Arc<Backend>>, name: String, enabled: bool) {
    let mut state = backend.tools.lock().unwrap();
    crate::tools::set_enabled(&backend.global_dir, &mut state, &name, enabled);
}

#[tauri::command]
pub fn set_workspace_tool_policy(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    name: String,
    enabled: Option<bool>,
    auto_approve: Option<bool>,
) -> Result<(), String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    backend
        .workspaces
        .lock()
        .unwrap()
        .set_tool_policy(
            workspace_id,
            &name,
            store::WorkspaceToolPolicy {
                enabled,
                auto_approve,
            },
        )
        .map_err(|e| e.to_string())
}

/// MCP server view (PLAN §3.31). Health is the launch-time
/// connection result, surfaced by the Tools/MCP loader.
#[derive(Debug, Serialize)]
pub struct McpServerView {
    pub id: String,
    pub config: mcp::ServerConfig,
    pub healthy: bool,
}

#[tauri::command]
pub fn list_mcp_servers(backend: State<'_, Arc<Backend>>) -> Result<Vec<McpServerView>, String> {
    let text = std::fs::read_to_string(backend.global.config_file()).map_err(|e| e.to_string())?;
    let parsed = mcp::parse_config(&text).map_err(|e| e.to_string())?;
    let healthy = backend.mcp_health.lock().unwrap().clone();
    Ok(parsed
        .into_iter()
        .map(|(id, mut config)| {
            config.env = redact_sensitive_map(&config.env);
            config.headers = redact_sensitive_map(&config.headers);
            McpServerView {
                healthy: healthy.get(&id).copied().unwrap_or(false),
                id,
                config,
            }
        })
        .collect())
}

#[tauri::command]
pub fn save_mcp_server(
    backend: State<'_, Arc<Backend>>,
    id: String,
    config: mcp::ServerConfig,
) -> Result<(), String> {
    let mut app_config = backend.config.lock().unwrap();
    let mut servers = app_config
        .mcp
        .get("servers")
        .cloned()
        .and_then(|v| v.as_table().cloned())
        .unwrap_or_default();
    let existing: Option<mcp::ServerConfig> = servers
        .get(&id)
        .and_then(|value| value.clone().try_into().ok());
    let mut config = config;
    if let Some(existing) = existing {
        config.env = merge_redacted_values(Some(&existing.env), config.env);
        config.headers = merge_redacted_values(Some(&existing.headers), config.headers);
    }
    servers.insert(
        id,
        toml::Value::try_from(&config).map_err(|e| e.to_string())?,
    );
    app_config
        .mcp
        .insert("servers".to_string(), toml::Value::Table(servers));
    store::save_config(&backend.global.config_file(), &app_config).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn delete_mcp_server(backend: State<'_, Arc<Backend>>, id: String) -> Result<(), String> {
    let mut app_config = backend.config.lock().unwrap();
    if let Some(toml::Value::Table(servers)) = app_config.mcp.get_mut("servers") {
        servers.remove(&id);
    }
    store::save_config(&backend.global.config_file(), &app_config).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_mcp_enabled(
    backend: State<'_, Arc<Backend>>,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    let mut app_config = backend.config.lock().unwrap();
    let Some(toml::Value::Table(servers)) = app_config.mcp.get_mut("servers") else {
        return Err("no MCP servers configured".to_string());
    };
    let Some(toml::Value::Table(server)) = servers.get_mut(&id) else {
        return Err("server not found".to_string());
    };
    server.insert("enabled".to_string(), toml::Value::Boolean(enabled));
    store::save_config(&backend.global.config_file(), &app_config).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_tools_folder(backend: State<'_, Arc<Backend>>) -> Result<(), String> {
    let path = backend.global_dir.join("tools");
    std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        std::process::Command::new("explorer")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&path)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct ExtensionView {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub enabled: bool,
    pub tool_definitions: Vec<extensions::ExtensionTool>,
}

#[derive(Debug, Serialize)]
pub struct ExtensionsView {
    pub extensions: Vec<ExtensionView>,
    pub warnings: Vec<String>,
}

#[tauri::command]
pub fn list_extensions(backend: State<'_, Arc<Backend>>) -> ExtensionsView {
    let report = extensions::discover(&backend.global_dir);
    ExtensionsView {
        extensions: report
            .extensions
            .into_iter()
            .map(|extension| ExtensionView {
                tool_definitions: extension.tool_definitions().to_vec(),
                id: extension.id,
                name: extension.name,
                version: extension.version,
                description: extension.description,
                enabled: extension.enabled,
            })
            .collect(),
        warnings: report.warnings,
    }
}

#[tauri::command]
pub fn set_extension_enabled(
    backend: State<'_, Arc<Backend>>,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    extensions::set_enabled(&backend.global_dir, &id, enabled).map_err(|e| e.to_string())
}

#[derive(Debug, Serialize)]
pub struct ThemesView {
    pub themes: Vec<themes::Theme>,
    pub warnings: Vec<String>,
}

#[tauri::command]
pub fn list_themes(backend: State<'_, Arc<Backend>>) -> ThemesView {
    let report = themes::discover(&backend.global_dir);
    ThemesView {
        themes: report.themes,
        warnings: report.warnings,
    }
}

#[tauri::command]
pub fn restore_builtin_tool(
    app: AppHandle,
    backend: State<'_, Arc<Backend>>,
    id: String,
) -> Result<(), String> {
    let resource_dir = app.path().resource_dir().ok();
    crate::tools::restore_builtin(&backend.global_dir, resource_dir.as_deref(), &id)?;
    let mut state = backend.tools.lock().unwrap();
    state.folder = tools::discover(&backend.global_dir.join("tools"));
    state.provenance = state
        .folder
        .loaded
        .iter()
        .map(|loaded| (loaded.manifest.name.clone(), Some(loaded.manifest.builtin)))
        .collect();
    state.missing_builtins.retain(|tool| tool.name != id);
    Ok(())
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
            source: skill.source.clone().label(),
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

#[derive(Debug, Serialize)]
pub struct ContextUsageView {
    pub total: usize,
    pub system: usize,
    pub history: usize,
    pub skills: usize,
    pub attachments: usize,
}

fn context_usage_at(
    global_dir: &Path,
    workspace: &Path,
    messages: &[harness_core::Message],
    draft: &str,
    attachments: &[harness_core::Attachment],
    tokenizer: harness_core::TokenizerKind,
) -> ContextUsageView {
    let sources = harness_core::load_prompt_sources(global_dir, workspace);
    let prompt = harness_core::build_system_prompt(&sources);
    let system =
        harness_core::estimate_text_tokens(harness_core::prompt::BASE_INSTRUCTIONS, tokenizer);
    // Everything beyond the base instructions is skill/context/project
    // material. Keeping the full prompt as the numerator avoids dropping
    // labels, overflow notices, or project files from the estimate.
    let skills = harness_core::estimate_text_tokens(&prompt, tokenizer).saturating_sub(system);
    let mut history = harness_core::estimate_tokens_with(messages, tokenizer);
    if !draft.is_empty() {
        history = history.saturating_add(harness_core::estimate_text_tokens(draft, tokenizer));
    }
    let attachments = attachments
        .iter()
        .map(|attachment| {
            harness_core::estimate_text_tokens(
                &harness_core::prompt::attachment_block_text(&attachment.name, &attachment.content),
                tokenizer,
            )
        })
        .sum::<usize>();
    let total = system
        .saturating_add(skills)
        .saturating_add(history)
        .saturating_add(attachments);
    ContextUsageView {
        total,
        system,
        history,
        skills,
        attachments,
    }
}

#[tauri::command]
pub fn count_tokens(
    backend: State<'_, Arc<Backend>>,
    messages: Vec<harness_core::Message>,
    model: String,
) -> usize {
    let setting = backend.config.lock().unwrap().general.tokenizer.clone();
    let tokenizer = harness_core::TokenizerKind::from_setting(&setting, &model);
    harness_core::estimate_tokens_with(&messages, tokenizer)
}

#[tauri::command]
pub fn context_usage(
    backend: State<'_, Arc<Backend>>,
    workspace_id: String,
    messages: Vec<harness_core::Message>,
    model: String,
    draft: String,
    attachments: Vec<harness_core::Attachment>,
) -> Result<ContextUsageView, String> {
    let workspace_id = Uuid::parse_str(&workspace_id).map_err(|e| e.to_string())?;
    let workspace = workspace_path(&backend, workspace_id)?;
    let setting = backend.config.lock().unwrap().general.tokenizer.clone();
    let tokenizer = harness_core::TokenizerKind::from_setting(&setting, &model);
    Ok(context_usage_at(
        &backend.global_dir,
        &workspace,
        &messages,
        &draft,
        &attachments,
        tokenizer,
    ))
}

#[tauri::command]
pub fn context_window(
    backend: State<'_, Arc<Backend>>,
    provider_id: String,
    model: String,
) -> usize {
    crate::run::effective_context_window(&backend, &provider_id, &model)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_usage_includes_prompt_draft_and_attachments() {
        let root = tempfile::tempdir().unwrap();
        let workspace = root.path().join("workspace");
        std::fs::create_dir_all(workspace.join(".rustyharness")).unwrap();
        std::fs::write(
            workspace.join(".rustyharness/PROJECT.md"),
            "project context",
        )
        .unwrap();
        let usage = context_usage_at(
            root.path(),
            &workspace,
            &[],
            "draft text",
            &[harness_core::Attachment {
                name: "note.txt".to_string(),
                content: "attached text".to_string(),
            }],
            harness_core::TokenizerKind::Char,
        );
        assert!(usage.system > 0);
        assert!(usage.skills > 0);
        assert!(usage.history > 0);
        assert!(usage.attachments > 0);
        assert_eq!(
            usage.total,
            usage.system + usage.skills + usage.history + usage.attachments
        );
    }

    #[test]
    fn targeted_cancellation_leaves_other_runs_alone() {
        let root = tempfile::tempdir().unwrap();
        let backend = Backend::init_from_root(root.path().to_path_buf());
        let workspace = Uuid::new_v4();
        let session = Uuid::new_v4();
        let other_workspace = Uuid::new_v4();
        let other_session = Uuid::new_v4();
        let other_token = CancellationToken::new();
        {
            let mut active = backend.active.lock().unwrap();
            active.workspace_id = Some(other_workspace);
            active.session_id = Some(other_session);
            active.run_id = Some(Uuid::new_v4());
            active.token = Some(other_token.clone());
        }
        cancel_active_run_for(&backend, workspace, session);
        assert!(!other_token.is_cancelled());

        let target_token = CancellationToken::new();
        {
            let mut active = backend.active.lock().unwrap();
            active.workspace_id = Some(workspace);
            active.session_id = Some(session);
            active.run_id = Some(Uuid::new_v4());
            active.token = Some(target_token.clone());
        }
        cancel_active_run_for(&backend, workspace, session);
        assert!(target_token.is_cancelled());
    }

    #[test]
    fn deleting_session_removes_its_checkpoints() {
        let root = tempfile::tempdir().unwrap();
        let backend = Backend::init_from_root(root.path().to_path_buf());
        let workspace_path = root.path().join("workspace");
        std::fs::create_dir(&workspace_path).unwrap();
        let workspace = {
            let mut workspaces = backend.workspaces.lock().unwrap();
            workspaces.add(workspace_path).unwrap().clone()
        };
        let session = backend.sessions.create(workspace.id);
        backend.sessions.save(&session).unwrap();
        let checkpoint_dir = backend
            .global_dir
            .join("checkpoints")
            .join(session.id.to_string());
        std::fs::create_dir_all(&checkpoint_dir).unwrap();
        std::fs::write(checkpoint_dir.join("checkpoint.json"), "{}").unwrap();

        delete_session_resources(&backend, workspace.id, session.id).unwrap();
        assert!(!checkpoint_dir.exists());
        assert!(backend.sessions.load(workspace.id, session.id).is_err());
    }

    #[test]
    fn sensitive_values_are_redacted_and_preserved_when_merged() {
        let mut existing = BTreeMap::new();
        existing.insert("Authorization".to_string(), "Bearer secret".to_string());
        existing.insert("X-Request-ID".to_string(), "request-123".to_string());
        let redacted = redact_sensitive_map(&existing);
        assert_eq!(redacted["Authorization"], REDACTED_CONFIG_VALUE);
        assert_eq!(redacted["X-Request-ID"], "request-123");
        let merged = merge_redacted_values(Some(&existing), redacted);
        assert_eq!(merged, existing);
    }

    #[test]
    fn send_target_uses_explicit_workspace_without_active_run() {
        let root = tempfile::tempdir().unwrap();
        let backend = Backend::init_from_root(root.path().to_path_buf());
        let workspace_path = root.path().join("workspace");
        std::fs::create_dir(&workspace_path).unwrap();
        let workspace = {
            let mut workspaces = backend.workspaces.lock().unwrap();
            workspaces.add(workspace_path.clone()).unwrap().clone()
        };
        let session = backend.sessions.create(workspace.id);
        backend.sessions.save(&session).unwrap();

        assert!(backend.active.lock().unwrap().workspace_id.is_none());
        let (resolved_workspace, resolved_root) =
            resolve_send_target(&backend, workspace.id, session.id).unwrap();
        assert_eq!(resolved_workspace, workspace.id);
        assert_eq!(resolved_root, workspace_path);
    }
}
