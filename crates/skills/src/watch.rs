//! File watching for skills/context/project files (PLAN
//! §3.2, §3.3): directory changes emit events so the UI can
//! reload "loaded context" without a restart. The watcher
//! only observes; reloading stays explicit via [`crate::skill::discover`]
//! and [`crate::context::load_context`].

use std::path::Path;

use notify::{Config, Event, EventKind, RecursiveMode, Watcher as NotifyWatcher};

/// Which loaded-content area changed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum LoadedChange {
    Skills,
    Context,
    /// A harness-owned project file (TODO/SCRATCH/PROJECT.md).
    ProjectFile(String),
}

/// Debounce: batch rapid writes into one event per area.
const DEBOUNCE_MS: u64 = 150;

/// Watch `<global_dir>/skills`, `<global_dir>/context`,
/// `<workspace>/.rustyharness/skills`, `.../context`, and the
/// `.rustyharness` directory itself (project files) using the current
/// Tokio runtime. This compatibility wrapper delegates to
/// [`watch_with_runtime`].
///
/// # Errors
///
/// Returns a string describing why the watcher could not be installed,
/// including when no ambient Tokio runtime is available.
pub fn watch(
    global_dir: &Path,
    workspace_root: &Path,
    tx: tokio::sync::mpsc::Sender<LoadedChange>,
) -> std::result::Result<notify::RecommendedWatcher, String> {
    let runtime = tokio::runtime::Handle::try_current()
        .map_err(|e| format!("creating watcher runtime: {e}"))?;
    watch_with_runtime(global_dir, workspace_root, tx, &runtime)
}

/// Watch the same directories as [`watch`], using an explicitly supplied
/// runtime for the debounce task. The runtime may be obtained from a
/// thread without an ambient Tokio runtime, such as Tauri's main thread.
/// Returns the watcher (keep it alive; dropping stops watching) and a
/// receiver of debounced change events.
///
/// # Errors
///
/// Returns a string describing why the watcher could not be installed
/// (e.g. a directory does not exist yet).
pub fn watch_with_runtime(
    global_dir: &Path,
    workspace_root: &Path,
    tx: tokio::sync::mpsc::Sender<LoadedChange>,
    runtime: &tokio::runtime::Handle,
) -> std::result::Result<notify::RecommendedWatcher, String> {
    let (raw_tx, mut raw_rx) = tokio::sync::mpsc::unbounded_channel::<notify::Result<Event>>();
    let mut watcher = notify::RecommendedWatcher::new(
        move |result| {
            let _ = raw_tx.send(result);
        },
        Config::default(),
    )
    .map_err(|e| format!("creating watcher: {e}"))?;
    let harness_dir = workspace_root.join(".rustyharness");
    for dir in [
        global_dir.join("skills"),
        global_dir.join("context"),
        harness_dir.join("skills"),
        harness_dir.join("context"),
        harness_dir.clone(),
    ] {
        // Missing directories are created on demand by seeding;
        // watch what exists and let the caller re-watch later.
        if dir.exists() {
            watcher
                .watch(&dir, RecursiveMode::Recursive)
                .map_err(|e| format!("watching {}: {e}", dir.display()))?;
        }
    }
    let harness_owned = harness_dir.clone();
    let global_owned = global_dir.to_path_buf();
    runtime.spawn(async move {
        let mut pending: Vec<LoadedChange> = Vec::new();
        while let Some(result) = raw_rx.recv().await {
            let Ok(event) = result else { continue };
            if !matches!(
                event.kind,
                EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
            ) {
                continue;
            }
            for path in &event.paths {
                if let Some(change) = classify(&harness_owned, &global_owned, path)
                    && !pending.contains(&change)
                {
                    pending.push(change);
                }
            }
            if pending.is_empty() {
                continue;
            }
            tokio::time::sleep(std::time::Duration::from_millis(DEBOUNCE_MS)).await;
            while let Ok(result) = raw_rx.try_recv() {
                let Ok(event) = result else { continue };
                for path in &event.paths {
                    if let Some(change) = classify(&harness_owned, &global_owned, path)
                        && !pending.contains(&change)
                    {
                        pending.push(change);
                    }
                }
            }
            for change in pending.drain(..) {
                if tx.send(change).await.is_err() {
                    return;
                }
            }
        }
    });
    Ok(watcher)
}

fn classify(harness_dir: &Path, global_dir: &Path, path: &Path) -> Option<LoadedChange> {
    if path.starts_with(harness_dir.join("skills")) {
        return Some(LoadedChange::Skills);
    }
    if path.starts_with(harness_dir.join("context")) || path.starts_with(global_dir.join("context"))
    {
        return Some(LoadedChange::Context);
    }
    if path.starts_with(global_dir.join("skills")) {
        return Some(LoadedChange::Skills);
    }
    if path.parent() == Some(harness_dir)
        && let Some(file) = path.file_name().and_then(|n| n.to_str())
        && crate::project::HARNESS_FILES.contains(&file)
    {
        return Some(LoadedChange::ProjectFile(file.to_string()));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::mpsc;

    #[tokio::test]
    async fn watcher_reports_skill_and_project_file_changes() {
        let root = tempfile::tempdir().unwrap();
        let global = root.path().join("global");
        let ws = root.path().join("ws");
        std::fs::create_dir_all(global.join("skills")).unwrap();
        std::fs::create_dir_all(ws.join(".rustyharness")).unwrap();
        let (tx, mut rx) = mpsc::channel(16);
        let _watcher = watch(&global, &ws, tx).unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;

        std::fs::write(global.join("skills/new.md"), "---\nname: new\n---\nbody").unwrap();
        let mut got = Vec::new();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < deadline && !got.contains(&LoadedChange::Skills) {
            if let Ok(Some(change)) =
                tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv()).await
            {
                got.push(change);
            }
        }
        assert!(
            got.contains(&LoadedChange::Skills),
            "expected Skills event, got {got:?}"
        );

        std::fs::write(ws.join(".rustyharness/TODO.md"), "- [ ] x\n").unwrap();
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        let mut saw_project = false;
        while tokio::time::Instant::now() < deadline && !saw_project {
            if let Ok(Some(change)) =
                tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv()).await
            {
                saw_project = matches!(change, LoadedChange::ProjectFile(ref f) if f == "TODO.md");
            }
        }
        assert!(saw_project, "expected ProjectFile(TODO.md) event");
    }

    #[test]
    fn watcher_uses_explicit_runtime_without_ambient_context() {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let handle = runtime.handle().clone();
        let root = tempfile::tempdir().unwrap();
        let global = root.path().join("global");
        let ws = root.path().join("ws");
        std::fs::create_dir_all(global.join("skills")).unwrap();
        std::fs::create_dir_all(ws.join(".rustyharness")).unwrap();
        let (tx, mut rx) = mpsc::channel(16);
        let _watcher = watch_with_runtime(&global, &ws, tx, &handle).unwrap();

        std::fs::write(global.join("skills/new.md"), "---\nname: new\n---\nbody").unwrap();
        let change = runtime.block_on(async {
            tokio::time::timeout(std::time::Duration::from_secs(5), rx.recv())
                .await
                .unwrap()
                .unwrap()
        });
        assert_eq!(change, LoadedChange::Skills);
    }
}
