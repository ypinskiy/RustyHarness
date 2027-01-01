//! Filesystem snapshots used to make turn checkpoints verifiable.
//!
//! A checkpoint stores a pre-turn snapshot. At turn end it stores a
//! post-turn snapshot. Restore first proves the worktree still matches the
//! post-turn snapshot, then synchronizes it back to the pre-turn snapshot.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{GitError, Result};

const MAX_SNAPSHOT_FILES: usize = 10_000;
const MAX_SNAPSHOT_FILE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotManifest {
    pub files: Vec<String>,
    pub complete: bool,
}

fn skipped_dir(name: &str) -> bool {
    matches!(name, ".git" | "node_modules" | "target")
}

fn collect_files(root: &Path) -> BTreeMap<String, PathBuf> {
    let mut files = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if skipped_dir(&name) {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file()
                && let Ok(relative) = path.strip_prefix(root)
            {
                files.insert(relative.to_string_lossy().replace('\\', "/"), path);
            }
        }
    }
    files
}

fn write_manifest(dir: &Path, manifest: &SnapshotManifest) -> Result<()> {
    std::fs::create_dir_all(dir).map_err(|e| GitError::Operation(e.to_string()))?;
    std::fs::write(
        dir.join("manifest.json"),
        serde_json::to_string_pretty(manifest).map_err(|e| GitError::Operation(e.to_string()))?,
    )
    .map_err(|e| GitError::Operation(e.to_string()))?;
    Ok(())
}

fn read_manifest(dir: &Path) -> Result<SnapshotManifest> {
    let text = std::fs::read_to_string(dir.join("manifest.json"))
        .map_err(|e| GitError::Operation(e.to_string()))?;
    serde_json::from_str(&text).map_err(|e| GitError::Operation(e.to_string()))
}

fn has_unsafe_entries(root: &Path) -> bool {
    let mut stack = vec![root.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
            return true;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                return true;
            };
            if skipped_dir(&name) {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                return true;
            };
            if kind.is_symlink() {
                return true;
            }
            if kind.is_dir() {
                stack.push(path);
            }
        }
    }
    false
}

/// Capture a complete snapshot, marking it incomplete instead of silently
/// omitting large files, symlinks, or files beyond the safety limits.
/// # Errors
///
/// Returns an error when the snapshot cannot be written.
pub fn capture(workspace: &Path, dest: &Path) -> Result<SnapshotManifest> {
    std::fs::create_dir_all(dest).map_err(|e| GitError::Operation(e.to_string()))?;
    let current = collect_files(workspace);
    let mut files = Vec::new();
    let mut complete = true;
    for (relative, path) in current {
        if files.len() >= MAX_SNAPSHOT_FILES {
            complete = false;
            continue;
        }
        let Ok(metadata) = std::fs::metadata(&path) else {
            complete = false;
            continue;
        };
        if metadata.len() > MAX_SNAPSHOT_FILE_BYTES {
            complete = false;
            continue;
        }
        let destination = dest.join(&relative);
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent).map_err(|e| GitError::Operation(e.to_string()))?;
        }
        std::fs::copy(&path, &destination).map_err(|e| GitError::Operation(e.to_string()))?;
        files.push(relative);
    }
    // Symlinks and unreadable entries are skipped by collect_files. Detect
    // them separately so a snapshot containing one is never complete.
    if has_unsafe_entries(workspace) {
        complete = false;
    }
    files.sort();
    let manifest = SnapshotManifest { files, complete };
    write_manifest(dest, &manifest)?;
    Ok(manifest)
}

/// Capture the post-turn side of a checkpoint.
/// # Errors
///
/// Returns an error when the post-turn snapshot cannot be written.
pub fn finalize(workspace: &Path, checkpoint_dir: &Path) -> Result<()> {
    capture(workspace, &checkpoint_dir.join("post")).map(|_| ())
}

/// Return conflicts when the worktree no longer matches the post-turn
/// snapshot. No files are modified by this check.
/// # Errors
///
/// Returns an error when the snapshot is missing, incomplete, or unreadable.
pub fn conflicts(workspace: &Path, checkpoint_dir: &Path) -> Result<Vec<String>> {
    let post_dir = checkpoint_dir.join("post");
    let manifest = read_manifest(&post_dir)?;
    if !manifest.complete {
        return Err(GitError::Message(
            "checkpoint is incomplete; undo was refused to avoid data loss".to_string(),
        ));
    }
    if has_unsafe_entries(workspace) {
        return Ok(vec![
            "workspace contains symlinks or unreadable entries".to_string(),
        ]);
    }
    let current = collect_files(workspace);
    let expected: std::collections::BTreeSet<&str> =
        manifest.files.iter().map(String::as_str).collect();
    let mut conflicts = Vec::new();
    for (relative, path) in &current {
        if !expected.contains(relative.as_str()) {
            conflicts.push(format!("unexpected new file: {relative}"));
            continue;
        }
        let expected_path = post_dir.join(relative);
        let matches = match (std::fs::read(path), std::fs::read(expected_path)) {
            (Ok(current), Ok(expected)) => current == expected,
            _ => false,
        };
        if !matches {
            conflicts.push(format!("changed since turn: {relative}"));
        }
    }
    for relative in &manifest.files {
        if !current.contains_key(relative) {
            conflicts.push(format!("deleted since turn: {relative}"));
        }
    }
    Ok(conflicts)
}

/// Restore the pre-turn snapshot after `conflicts` has returned empty.
/// # Errors
///
/// Returns an error when the snapshot is incomplete or restoration fails.
pub fn restore(workspace: &Path, checkpoint_dir: &Path) -> Result<Vec<String>> {
    let pre_dir = checkpoint_dir.join("pre");
    let manifest = read_manifest(&pre_dir)?;
    if !manifest.complete {
        return Err(GitError::Message(
            "checkpoint is incomplete; undo was refused to avoid data loss".to_string(),
        ));
    }
    if has_unsafe_entries(workspace) {
        return Err(GitError::Message(
            "workspace contains symlinks or unreadable entries; undo was refused".to_string(),
        ));
    }
    let expected: std::collections::BTreeSet<&str> =
        manifest.files.iter().map(String::as_str).collect();
    let current = collect_files(workspace);
    let mut restored = Vec::new();
    for (relative, path) in &current {
        if !expected.contains(relative.as_str()) {
            std::fs::remove_file(path).map_err(|e| GitError::Operation(e.to_string()))?;
            restored.push(relative.clone());
        }
    }
    for relative in &manifest.files {
        let source = pre_dir.join(relative);
        let destination = workspace.join(relative);
        if let Some(parent) = destination.parent() {
            std::fs::create_dir_all(parent).map_err(|e| GitError::Operation(e.to_string()))?;
        }
        std::fs::copy(&source, &destination).map_err(|e| GitError::Operation(e.to_string()))?;
        restored.push(relative.clone());
    }
    restored.sort();
    restored.dedup();
    Ok(restored)
}
