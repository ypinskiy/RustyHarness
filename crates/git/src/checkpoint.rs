//! Checkpoints & undo (PLAN §3.34, ADR 0010): capture before
//! the first mutating call of a turn, restore on "Undo last
//! turn". Git workspaces capture a patch against HEAD plus
//! untracked/deleted file copies; non-git workspaces capture
//! pre-image copies of the tree. Restore verifies first and
//! refuses on conflict. Retention: last 5 per session, under
//! `<global-dir>/checkpoints/<session-id>/`.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use crate::{GitError, GitRepo, Result};

/// Retention: keep the newest N checkpoints per session.
pub const MAX_CHECKPOINTS: usize = 5;

const MAX_PREIMAGE_BYTES: u64 = 1024 * 1024;
const MAX_PREIMAGE_FILES: usize = 2000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileFingerprint {
    pub path: String,
    /// Modified time (seconds since epoch, nanoseconds).
    pub mtime: (i64, u32),
    pub len: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckpointKind {
    /// Git patch against HEAD + pre-images for every file the
    /// patch touches (restore writes pre-images back; the patch
    /// is kept for audit).
    Git {
        patch_file: String,
        untracked: Vec<String>,
        deleted: Vec<String>,
        preimages: Vec<String>,
        created: Vec<String>,
        covered: Vec<FileFingerprint>,
    },
    /// Non-git snapshot of pre-images under `files/`.
    PreImages {
        files: Vec<String>,
        skipped_large: Vec<String>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub id: String,
    pub session_id: String,
    pub turn: usize,
    pub captured_at: DateTime<Utc>,
    pub kind: CheckpointKind,
}

/// Outcome of an undo attempt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UndoReport {
    /// Paths restored.
    pub restored: Vec<String>,
    /// Paths that could not be restored (e.g. shell-created in
    /// a non-git workspace).
    pub unrestored: Vec<String>,
    /// Non-empty when restore was refused; nothing was applied.
    pub conflicts: Vec<String>,
}

impl UndoReport {
    #[must_use]
    pub fn refused(&self) -> bool {
        !self.conflicts.is_empty()
    }
}

fn fingerprint(path: &Path, rel: &str) -> Option<FileFingerprint> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let modified = meta.modified().ok()?;
    let since = modified.duration_since(std::time::UNIX_EPOCH).ok()?;
    Some(FileFingerprint {
        path: rel.to_string(),
        mtime: (
            i64::try_from(since.as_secs()).unwrap_or(i64::MAX),
            since.subsec_nanos(),
        ),
        len: meta.len(),
    })
}

fn write_copy(src: &Path, dest: &Path) -> Result<()> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| GitError::Operation(e.to_string()))?;
    }
    std::fs::copy(src, dest).map_err(|e| GitError::Operation(e.to_string()))?;
    Ok(())
}

fn rel_path(workspace: &Path, path: &Path) -> String {
    path.strip_prefix(workspace)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Capture a checkpoint for `turn` of `session_id` under
/// `checkpoints_root/<session_id>/`. Prunes to the newest
/// [`MAX_CHECKPOINTS`] afterwards.
///
/// # Errors
///
/// Returns [`GitError`] on I/O failure.
pub fn capture(
    workspace: &Path,
    checkpoints_root: &Path,
    session_id: &str,
    turn: usize,
) -> Result<Checkpoint> {
    capture_with_retention(
        workspace,
        checkpoints_root,
        session_id,
        turn,
        MAX_CHECKPOINTS,
    )
}

/// Capture with an explicit retention count (0 uses
/// [`MAX_CHECKPOINTS`]).
///
/// # Errors
///
/// Returns [`GitError`] on I/O failure.
pub fn capture_with_retention(
    workspace: &Path,
    checkpoints_root: &Path,
    session_id: &str,
    turn: usize,
    retention: usize,
) -> Result<Checkpoint> {
    let retention = if retention == 0 {
        MAX_CHECKPOINTS
    } else {
        retention
    };
    let captured_at = Utc::now();
    let id = format!("{turn:04}-{}", captured_at.format("%Y%m%d%H%M%S%3f"));
    let dir = checkpoints_root.join(session_id).join(&id);
    std::fs::create_dir_all(&dir).map_err(|e| GitError::Operation(e.to_string()))?;
    let kind = if crate::Git2Repo::new().is_repo(workspace) {
        capture_git(workspace, &dir)?
    } else {
        capture_preimages(workspace, &dir)?
    };
    // Keep a complete pre-turn snapshot for verified undo. The older
    // patch/pre-image fields remain for audit and legacy checkpoints.
    crate::snapshot::capture(workspace, &dir.join("pre"))?;
    let checkpoint = Checkpoint {
        id,
        session_id: session_id.to_string(),
        turn,
        captured_at,
        kind,
    };
    std::fs::write(
        dir.join("checkpoint.json"),
        serde_json::to_string_pretty(&checkpoint)
            .map_err(|e| GitError::Operation(e.to_string()))?,
    )
    .map_err(|e| GitError::Operation(e.to_string()))?;
    prune(checkpoints_root, session_id, retention);
    Ok(checkpoint)
}

fn capture_git(workspace: &Path, dir: &Path) -> Result<CheckpointKind> {
    let repo = crate::Git2Repo::open(workspace)?;
    // Patch vs HEAD, kept for audit.
    let mut diff_opts = git2::DiffOptions::new();
    diff_opts.context_lines(3);
    let diff = match repo.head().ok().and_then(|h| h.peel_to_tree().ok()) {
        Some(tree) => repo.diff_tree_to_workdir(Some(&tree), Some(&mut diff_opts))?,
        None => repo.diff_index_to_workdir(None, Some(&mut diff_opts))?,
    };
    let mut patch = String::new();
    diff.print(git2::DiffFormat::Patch, |_, _, line| {
        let prefix = match line.origin() {
            '+' => '+',
            '-' => '-',
            '>' => '>',
            _ => ' ',
        };
        let content = String::from_utf8_lossy(line.content());
        let _ = std::fmt::Write::write_fmt(&mut patch, format_args!("{prefix}{content}"));
        if !content.ends_with('\n') {
            patch.push('\n');
        }
        true
    })?;
    std::fs::write(dir.join("patch.diff"), &patch)
        .map_err(|e| GitError::Operation(e.to_string()))?;

    // Pre-images for every tracked file (workdir content, or the
    // HEAD blob for files deleted before capture) plus untracked
    // copies. Restore writes these back and deletes files that
    // did not exist at capture.
    let head_tree = repo.head().ok().and_then(|h| h.peel_to_tree().ok());
    let index = repo.index()?;
    let mut preimages = Vec::new();
    let mut covered = Vec::new();
    for entry in index.iter() {
        let rel = PathBuf::from(String::from_utf8_lossy(&entry.path).into_owned());
        let rel_str = rel.to_string_lossy().into_owned();
        let absolute = workspace.join(&rel);
        if std::fs::symlink_metadata(&absolute)
            .is_ok_and(|m| m.is_file() && m.len() <= MAX_PREIMAGE_BYTES)
        {
            write_copy(&absolute, &dir.join("files").join("preimages").join(&rel))?;
            preimages.push(rel_str.clone());
        } else if std::fs::symlink_metadata(&absolute).is_ok_and(|m| m.is_symlink()) {
            // Do not copy a symlink target outside the workspace. The
            // verified snapshot marks this checkpoint incomplete.
            continue;
        } else if let Some(tree) = &head_tree
            && let Ok(tree_entry) = tree.get_path(&rel)
            && let Ok(blob) = tree_entry.to_object(&repo)?.peel_to_blob()
        {
            let dest = dir.join("files").join("preimages").join(&rel);
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).map_err(|e| GitError::Operation(e.to_string()))?;
            }
            std::fs::write(&dest, blob.content())
                .map_err(|e| GitError::Operation(e.to_string()))?;
            preimages.push(rel_str.clone());
        }
        if let Some(fp) = fingerprint(&absolute, &rel_str) {
            covered.push(fp);
        }
    }
    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(true).recurse_untracked_dirs(true);
    let statuses = repo.statuses(Some(&mut opts))?;
    let mut untracked = Vec::new();
    for entry in statuses.iter() {
        let Ok(rel) = entry.path() else { continue };
        if entry.status().contains(git2::Status::WT_NEW) {
            let absolute = workspace.join(rel);
            if std::fs::symlink_metadata(&absolute)
                .is_ok_and(|m| m.is_file() && m.len() <= MAX_PREIMAGE_BYTES)
            {
                write_copy(&absolute, &dir.join("files").join("untracked").join(rel))?;
                untracked.push(rel.to_string());
            }
        }
    }
    Ok(CheckpointKind::Git {
        patch_file: "patch.diff".into(),
        untracked,
        deleted: Vec::new(),
        preimages,
        created: Vec::new(),
        covered,
    })
}

fn capture_preimages(workspace: &Path, dir: &Path) -> Result<CheckpointKind> {
    let mut files = Vec::new();
    let mut skipped_large = Vec::new();
    let mut stack = vec![workspace.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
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
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                skipped_large.push(rel_path(workspace, &path));
            } else if kind.is_dir() {
                if !name.starts_with('.') || name == ".rustyharness" {
                    stack.push(path);
                }
            } else if kind.is_file() && files.len() < MAX_PREIMAGE_FILES {
                let rel = rel_path(workspace, &path);
                match std::fs::metadata(&path) {
                    Ok(meta) if meta.len() <= MAX_PREIMAGE_BYTES => {
                        write_copy(&path, &dir.join("files").join(&rel))?;
                        files.push(rel);
                    }
                    Ok(_) => skipped_large.push(rel),
                    Err(_) => {}
                }
            }
        }
    }
    files.sort();
    Ok(CheckpointKind::PreImages {
        files,
        skipped_large,
    })
}

fn prune(checkpoints_root: &Path, session_id: &str, retention: usize) {
    let Ok(entries) = std::fs::read_dir(checkpoints_root.join(session_id)) else {
        return;
    };
    let mut dirs: Vec<(String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            entry.path().is_dir().then_some((name, entry.path()))
        })
        .collect();
    dirs.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path) in dirs.into_iter().skip(retention.max(1)) {
        let _ = std::fs::remove_dir_all(path);
    }
}

/// Load the newest checkpoint for a session, if any.
///
/// # Panics
///
/// Panics if a checkpoint directory path has no parent.
#[must_use]
pub fn latest(checkpoints_root: &Path, session_id: &str) -> Option<(Checkpoint, PathBuf)> {
    let dir = checkpoints_root.join(session_id);
    let mut candidates: Vec<PathBuf> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.path().join("checkpoint.json"))
        .filter(|path| path.is_file())
        .collect();
    candidates.sort();
    let newest = candidates.pop()?;
    let checkpoint: Checkpoint =
        serde_json::from_str(&std::fs::read_to_string(&newest).ok()?).ok()?;
    Some((checkpoint, newest.parent().unwrap().to_path_buf()))
}

/// Restore the newest checkpoint for a session. Verification
/// runs first; on conflict nothing is applied.
///
/// # Errors
///
/// Returns [`GitError::Message`] when no checkpoint exists.
pub fn restore_latest(
    workspace: &Path,
    checkpoints_root: &Path,
    session_id: &str,
) -> Result<UndoReport> {
    let Some((checkpoint, dir)) = latest(checkpoints_root, session_id) else {
        return Err(GitError::Message(format!(
            "no checkpoint for session {session_id}"
        )));
    };
    if dir.join("post/manifest.json").is_file() {
        let conflicts = crate::snapshot::conflicts(workspace, &dir)?;
        if !conflicts.is_empty() {
            return Ok(UndoReport {
                conflicts,
                ..UndoReport::default()
            });
        }
        let restored = crate::snapshot::restore(workspace, &dir)?;
        return Ok(UndoReport {
            restored,
            ..UndoReport::default()
        });
    }
    match checkpoint.kind {
        CheckpointKind::Git { .. } => restore_git(workspace, &dir, &checkpoint),
        CheckpointKind::PreImages { .. } => restore_preimages(workspace, &dir, &checkpoint),
    }
}

fn restore_git(workspace: &Path, dir: &Path, checkpoint: &Checkpoint) -> Result<UndoReport> {
    // Legacy checkpoints did not have post-turn snapshots. Retain their
    // best-effort pre-image restore behavior for backwards compatibility.
    let CheckpointKind::Git {
        untracked,
        preimages,
        ..
    } = &checkpoint.kind
    else {
        return Ok(UndoReport::default());
    };
    let mut restored = Vec::new();
    for rel in preimages {
        write_copy(
            &dir.join("files").join("preimages").join(rel),
            &workspace.join(rel),
        )?;
        restored.push(rel.clone());
    }
    for rel in untracked {
        write_copy(
            &dir.join("files").join("untracked").join(rel),
            &workspace.join(rel),
        )?;
        restored.push(rel.clone());
    }
    Ok(UndoReport {
        restored,
        ..UndoReport::default()
    })
}

fn restore_preimages(workspace: &Path, dir: &Path, checkpoint: &Checkpoint) -> Result<UndoReport> {
    let CheckpointKind::PreImages { files, .. } = &checkpoint.kind else {
        return Ok(UndoReport::default());
    };
    let snapshot: HashSet<&str> = files.iter().map(String::as_str).collect();
    let mut restored = Vec::new();
    for rel in files {
        write_copy(&dir.join("files").join(rel), &workspace.join(rel))?;
        restored.push(rel.clone());
    }
    // Delete files created after capture (not in the snapshot).
    let mut stack = vec![workspace.to_path_buf()];
    let mut unrestored = Vec::new();
    while let Some(current) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&current) else {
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
                if !name.starts_with('.') || name == ".rustyharness" {
                    stack.push(path);
                }
            } else if path.is_file() {
                let rel = rel_path(workspace, &path);
                if !snapshot.contains(rel.as_str()) && std::fs::remove_file(&path).is_ok() {
                    unrestored.push(rel);
                }
            }
        }
    }
    Ok(UndoReport {
        restored,
        unrestored,
        ..UndoReport::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;

    fn init_repo() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().to_path_buf();
        let repo = git2::Repository::init(&path).unwrap();
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Test").unwrap();
        config
            .set_str("user.email", "test@example.invalid")
            .unwrap();
        (dir, path)
    }

    fn write(path: &Path, name: &str, content: &str) {
        let mut file = fs::File::create(path.join(name)).unwrap();
        file.write_all(content.as_bytes()).unwrap();
    }

    fn commit_all(repo: &git2::Repository, message: &str) {
        let mut index = repo.index().unwrap();
        index
            .add_all(["."].iter(), git2::IndexAddOption::DEFAULT, None)
            .unwrap();
        index.write().unwrap();
        let tree_id = index.write_tree().unwrap();
        let tree = repo.find_tree(tree_id).unwrap();
        let sig = repo.signature().unwrap();
        let parent = repo.head().ok().and_then(|h| h.peel_to_commit().ok());
        let parents: Vec<&git2::Commit> = parent.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parents)
            .unwrap();
    }

    #[test]
    fn git_checkpoint_restores_edited_file() {
        let (_dir, path) = init_repo();
        let repo = git2::Repository::open(&path).unwrap();
        write(&path, "a.txt", "one\n");
        commit_all(&repo, "initial");
        let root = tempfile::tempdir().unwrap();
        capture(&path, root.path(), "sess", 1).unwrap();
        write(&path, "a.txt", "two\n");
        let report = restore_latest(&path, root.path(), "sess").unwrap();
        assert!(!report.refused());
        assert_eq!(fs::read_to_string(path.join("a.txt")).unwrap(), "one\n");
    }

    #[test]
    fn git_checkpoint_restores_dirty_state_not_head() {
        // A file dirty before capture restores to its capture-time
        // (dirty) content, not to HEAD.
        let (_dir, path) = init_repo();
        let repo = git2::Repository::open(&path).unwrap();
        write(&path, "a.txt", "one\n");
        commit_all(&repo, "initial");
        write(&path, "a.txt", "dirty before turn\n");
        let root = tempfile::tempdir().unwrap();
        capture(&path, root.path(), "sess", 1).unwrap();
        write(&path, "a.txt", "turn edit\n");
        let report = restore_latest(&path, root.path(), "sess").unwrap();
        assert!(!report.refused());
        assert_eq!(
            fs::read_to_string(path.join("a.txt")).unwrap(),
            "dirty before turn\n"
        );
    }

    #[test]
    fn non_git_checkpoint_restores_preimages_and_deletes_new_files() {
        let root = tempfile::tempdir().unwrap();
        let ws = root.path().join("ws");
        fs::create_dir_all(&ws).unwrap();
        write(&ws, "keep.txt", "original\n");
        let checkpoints = root.path().join("checkpoints");
        capture(&ws, &checkpoints, "sess", 1).unwrap();
        write(&ws, "keep.txt", "edited\n");
        write(&ws, "created.txt", "new\n");
        let report = restore_latest(&ws, &checkpoints, "sess").unwrap();
        assert_eq!(
            fs::read_to_string(ws.join("keep.txt")).unwrap(),
            "original\n"
        );
        assert!(!ws.join("created.txt").exists());
        assert_eq!(report.restored, vec!["keep.txt".to_string()]);
    }

    #[test]
    fn finalized_non_git_checkpoint_uses_verified_snapshot() {
        let root = tempfile::tempdir().unwrap();
        let ws = root.path().join("ws");
        fs::create_dir_all(&ws).unwrap();
        write(&ws, "keep.txt", "original\n");
        let checkpoints = root.path().join("checkpoints");
        capture(&ws, &checkpoints, "sess", 1).unwrap();
        let checkpoint_dir = latest(&checkpoints, "sess").unwrap().1;
        write(&ws, "keep.txt", "edited\n");
        write(&ws, "created.txt", "new\n");
        crate::snapshot::finalize(&ws, &checkpoint_dir).unwrap();
        let report = restore_latest(&ws, &checkpoints, "sess").unwrap();
        assert!(!report.refused(), "{:?}", report.conflicts);
        assert_eq!(
            fs::read_to_string(ws.join("keep.txt")).unwrap(),
            "original\n"
        );
        assert!(!ws.join("created.txt").exists());
    }

    #[test]
    fn retention_keeps_last_five() {
        let root = tempfile::tempdir().unwrap();
        let ws = root.path().join("ws");
        fs::create_dir_all(&ws).unwrap();
        write(&ws, "a.txt", "x\n");
        let checkpoints = root.path().join("checkpoints");
        for turn in 1..=7 {
            capture_with_retention(&ws, &checkpoints, "sess", turn, 0).unwrap();
        }
        let count = fs::read_dir(checkpoints.join("sess")).unwrap().count();
        assert_eq!(count, MAX_CHECKPOINTS);
    }

    #[test]
    fn restore_without_checkpoint_is_an_error() {
        let root = tempfile::tempdir().unwrap();
        assert!(restore_latest(root.path(), root.path(), "none").is_err());
    }

    #[test]
    fn finalized_git_checkpoint_restores_create_edit_and_delete() {
        let (_dir, path) = init_repo();
        let repo = git2::Repository::open(&path).unwrap();
        write(&path, "a.txt", "one\n");
        write(&path, "deleted.txt", "keep me\n");
        commit_all(&repo, "initial");
        let checkpoints = tempfile::tempdir().unwrap();
        capture(&path, checkpoints.path(), "sess", 1).unwrap();
        let checkpoint_dir = latest(checkpoints.path(), "sess").unwrap().1;
        write(&path, "a.txt", "two\n");
        fs::remove_file(path.join("deleted.txt")).unwrap();
        write(&path, "created.txt", "new\n");
        crate::snapshot::finalize(&path, &checkpoint_dir).unwrap();
        let report = restore_latest(&path, checkpoints.path(), "sess").unwrap();
        assert!(!report.refused(), "{:?}", report.conflicts);
        assert_eq!(fs::read_to_string(path.join("a.txt")).unwrap(), "one\n");
        assert_eq!(
            fs::read_to_string(path.join("deleted.txt")).unwrap(),
            "keep me\n"
        );
        assert!(!path.join("created.txt").exists());
    }

    #[test]
    fn finalized_git_checkpoint_refuses_unrelated_changes() {
        let (_dir, path) = init_repo();
        let repo = git2::Repository::open(&path).unwrap();
        write(&path, "a.txt", "one\n");
        commit_all(&repo, "initial");
        let checkpoints = tempfile::tempdir().unwrap();
        capture(&path, checkpoints.path(), "sess", 1).unwrap();
        let checkpoint_dir = latest(checkpoints.path(), "sess").unwrap().1;
        write(&path, "a.txt", "turn edit\n");
        crate::snapshot::finalize(&path, &checkpoint_dir).unwrap();
        write(&path, "a.txt", "unrelated edit\n");
        let report = restore_latest(&path, checkpoints.path(), "sess").unwrap();
        assert!(report.refused());
        assert_eq!(
            fs::read_to_string(path.join("a.txt")).unwrap(),
            "unrelated edit\n"
        );
    }
}
