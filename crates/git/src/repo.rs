//! Git abstraction seam: status and diff behind a trait,
//! implemented by `git2` (ADR 0003 — vendored libgit2, no
//! runtime `git` dependency). Writes (commit/stash/checkout)
//! are non-goals in v1 (PLAN §3.10).

use std::path::Path;

use serde::Serialize;

/// Errors from git operations. `Git2` wraps the `git2` error;
/// `Message` covers non-repo / not-found conditions surfaced by
/// callers that should not be fatal.
#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error("git operation failed: {0}")]
    Operation(String),

    #[error("not a git repository: {0}")]
    NotARepository(String),

    #[error("{0}")]
    Message(String),
}

pub type Result<T> = std::result::Result<T, GitError>;

impl From<git2::Error> for GitError {
    fn from(source: git2::Error) -> Self {
        Self::Operation(source.message().to_string())
    }
}

/// One changed path, grouped by state for the sidebar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PathStatus {
    pub path: String,
    pub staged: bool,
}

/// Snapshot of a repository's state for the sidebar (PLAN §3.10).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize)]
pub struct RepoStatus {
    pub branch: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    pub staged: Vec<PathStatus>,
    pub unstaged: Vec<PathStatus>,
    pub untracked: Vec<PathStatus>,
    /// Total changed paths (staged + unstaged + untracked).
    #[serde(default)]
    pub changed_count: usize,
}

impl RepoStatus {
    #[must_use]
    pub fn is_dirty(&self) -> bool {
        self.changed_count > 0
    }
}

/// Read-only git surface used by the UI and diagnostics.
pub trait GitRepo {
    fn is_repo(&self, path: &Path) -> bool;

    /// Current status of the repository at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`GitError::NotARepository`] when `path` is not a
    /// repository, or [`GitError::Operation`] on other failures.
    fn status(&self, path: &Path) -> Result<RepoStatus>;

    /// Unified diff for one path. `staged` diffs index vs HEAD;
    /// unstaged diffs worktree vs index.
    ///
    /// # Errors
    ///
    /// Returns [`GitError::NotARepository`] when `path` is not a
    /// repository, [`GitError::Message`] when the path is unknown.
    fn diff(&self, path: &Path, file: &str, staged: bool) -> Result<String>;
}

fn untracked_patch(repo: &git2::Repository, file: &str) -> Option<String> {
    let status = repo.status_file(Path::new(file)).ok()?;
    if !status.contains(git2::Status::WT_NEW)
        || status.intersects(
            git2::Status::INDEX_NEW
                | git2::Status::INDEX_MODIFIED
                | git2::Status::INDEX_DELETED
                | git2::Status::INDEX_RENAMED
                | git2::Status::INDEX_TYPECHANGE,
        )
    {
        return None;
    }
    let relative = Path::new(file);
    if relative.is_absolute()
        || relative.components().any(|component| {
            matches!(
                component,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        })
    {
        return None;
    }
    let root = repo.workdir()?.canonicalize().ok()?;
    let path = root.join(relative).canonicalize().ok()?;
    if !path.starts_with(&root) || !path.is_file() {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let content = String::from_utf8_lossy(&bytes);
    let line_count = content.split_inclusive('\n').count();
    let mut out = format!(
        "diff --git a/{file} b/{file}\nnew file mode 100644\n--- /dev/null\n+++ b/{file}\n@@ -0,0 +1,{line_count} @@\n"
    );
    for line in content.split_inclusive('\n') {
        out.push('+');
        out.push_str(line);
        if !line.ends_with('\n') {
            out.push('\n');
        }
    }
    Some(out)
}

/// `git2`-backed repository access (ADR 0003).
#[derive(Debug, Default)]
pub struct Git2Repo;

impl Git2Repo {
    #[must_use]
    pub fn new() -> Self {
        Self
    }

    pub(crate) fn open(path: &Path) -> Result<git2::Repository> {
        git2::Repository::open_ext(
            path,
            git2::RepositoryOpenFlags::NO_SEARCH,
            [] as [&std::ffi::OsStr; 0],
        )
        .map_err(|_| GitError::NotARepository(path.display().to_string()))
    }
}

impl GitRepo for Git2Repo {
    fn is_repo(&self, path: &Path) -> bool {
        Self::open(path).is_ok()
    }

    fn status(&self, path: &Path) -> Result<RepoStatus> {
        let repo = Self::open(path)?;
        let head = repo.head().ok();
        let branch = head
            .as_ref()
            .and_then(|h| h.shorthand().ok().map(str::to_string));
        let upstream = head
            .as_ref()
            .and_then(|head| {
                let name = head.shorthand().ok()?;
                repo.branch_upstream_name(&format!("refs/heads/{name}"))
                    .ok()
            })
            .and_then(|buf| buf.as_str().map(str::to_string).ok());
        let (ahead, behind) = match upstream {
            Some(upstream) => {
                let (Ok(local), Ok(remote)) = (
                    repo.revparse_single("HEAD"),
                    repo.revparse_single(&upstream),
                ) else {
                    return Err(GitError::Operation("resolving HEAD/upstream".into()));
                };
                repo.graph_ahead_behind(local.id(), remote.id())
                    .unwrap_or((0, 0))
            }
            None => (0, 0),
        };
        let mut opts = git2::StatusOptions::new();
        opts.include_untracked(true)
            .recurse_untracked_dirs(true)
            .include_ignored(false);
        let statuses = repo.statuses(Some(&mut opts))?;
        let mut status = RepoStatus {
            branch,
            ahead,
            behind,
            ..RepoStatus::default()
        };
        for entry in statuses.iter() {
            let Ok(file) = entry.path() else { continue };
            let flags = entry.status();
            let staged = flags.contains(git2::Status::INDEX_NEW)
                || flags.contains(git2::Status::INDEX_MODIFIED)
                || flags.contains(git2::Status::INDEX_DELETED)
                || flags.contains(git2::Status::INDEX_RENAMED)
                || flags.contains(git2::Status::INDEX_TYPECHANGE);
            let unstaged = flags.contains(git2::Status::WT_NEW)
                || flags.contains(git2::Status::WT_MODIFIED)
                || flags.contains(git2::Status::WT_DELETED)
                || flags.contains(git2::Status::WT_RENAMED)
                || flags.contains(git2::Status::WT_TYPECHANGE);
            if flags.contains(git2::Status::WT_NEW) {
                status.untracked.push(PathStatus {
                    path: file.to_string(),
                    staged: false,
                });
            } else if staged {
                status.staged.push(PathStatus {
                    path: file.to_string(),
                    staged: true,
                });
            }
            if unstaged && !flags.contains(git2::Status::WT_NEW) {
                status.unstaged.push(PathStatus {
                    path: file.to_string(),
                    staged: false,
                });
            }
        }
        status.changed_count = status.staged.len() + status.unstaged.len() + status.untracked.len();
        Ok(status)
    }

    fn diff(&self, path: &Path, file: &str, staged: bool) -> Result<String> {
        let repo = Self::open(path)?;
        let mut opts = git2::DiffOptions::new();
        opts.pathspec(file)?;
        let diff = if staged {
            let head = repo.head().ok().and_then(|h| h.peel_to_tree().ok());
            if let Some(tree) = head {
                repo.diff_tree_to_index(Some(&tree), None, Some(&mut opts))?
            } else {
                let empty_tree_id = repo.treebuilder(None)?.write()?;
                let empty_tree = repo.find_tree(empty_tree_id)?;
                repo.diff_tree_to_index(Some(&empty_tree), None, Some(&mut opts))?
            }
        } else {
            opts.include_untracked(true).recurse_untracked_dirs(true);
            repo.diff_index_to_workdir(None, Some(&mut opts))?
        };
        if diff.deltas().count() == 0 {
            if !staged && let Some(patch) = untracked_patch(&repo, file) {
                return Ok(patch);
            }
            return Err(GitError::Message(format!("no diff for {file}")));
        }
        let mut out = String::new();
        diff.print(git2::DiffFormat::Patch, |_, _, line| {
            let prefix = match line.origin() {
                '+' => '+',
                '-' => '-',
                '>' => '>',
                _ => ' ',
            };
            let content = String::from_utf8_lossy(line.content());
            let _ = std::fmt::Write::write_fmt(&mut out, format_args!("{prefix}{content}"));
            if !content.ends_with('\n') {
                out.push('\n');
            }
            true
        })?;
        if out.is_empty()
            && !staged
            && let Some(patch) = untracked_patch(&repo, file)
        {
            return Ok(patch);
        }
        if out.is_empty() {
            return Err(GitError::Message(format!("no diff for {file}")));
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;
    use std::path::PathBuf;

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

    fn commit_all(repo: &git2::Repository, _path: &Path, message: &str) {
        let mut index = repo.index().unwrap();
        index
            .add_all(["."].iter(), git2::IndexAddOption::DEFAULT, None)
            .unwrap();
        index.write().unwrap();
        let tree_id = index.write_tree().unwrap();
        let tree = repo.find_tree(tree_id).unwrap();
        let sig = repo.signature().unwrap();
        let parent = repo.head().ok().and_then(|h| h.peel_to_commit().ok());
        let parent_refs: Vec<&git2::Commit> = parent.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parent_refs)
            .unwrap();
    }

    #[test]
    fn not_a_repo_error_names_path() {
        let err = GitError::NotARepository("/proj".to_string());
        assert!(err.to_string().contains("/proj"));
        let git = Git2Repo::new();
        let root = tempfile::tempdir().unwrap();
        assert!(!git.is_repo(root.path()));
        assert!(matches!(
            git.status(root.path()),
            Err(GitError::NotARepository(_))
        ));
    }

    #[test]
    fn status_reports_staged_unstaged_untracked() {
        let (_dir, path) = init_repo();
        let repo = git2::Repository::open(&path).unwrap();
        write(&path, "tracked.txt", "one\n");
        commit_all(&repo, &path, "initial");
        let git = Git2Repo::new();
        assert!(git.is_repo(&path));

        write(&path, "tracked.txt", "two\n");
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("tracked.txt")).unwrap();
        index.write().unwrap();
        write(&path, "tracked.txt", "three\n");
        write(&path, "new.txt", "untracked\n");

        let status = git.status(&path).unwrap();
        assert!(status.branch.is_some(), "default branch detected");
        assert_eq!(status.staged.len(), 1);
        assert_eq!(status.unstaged.len(), 1);
        assert_eq!(status.untracked.len(), 1);
        assert_eq!(status.untracked[0].path, "new.txt");
    }

    #[test]
    fn diff_shows_unified_changes() {
        let (_dir, path) = init_repo();
        let repo = git2::Repository::open(&path).unwrap();
        write(&path, "a.txt", "line1\nline2\n");
        commit_all(&repo, &path, "initial");
        write(&path, "a.txt", "line1\nchanged\n");
        let git = Git2Repo::new();
        let diff = git.diff(&path, "a.txt", false).unwrap();
        assert!(diff.contains("-line2"), "{diff}");
        assert!(diff.contains("+changed"), "{diff}");
        assert!(git.diff(&path, "missing.txt", false).is_err());
    }

    #[test]
    fn nested_workspace_does_not_use_parent_repository() {
        let (_dir, path) = init_repo();
        let nested = path.join("nested-workspace");
        std::fs::create_dir(&nested).unwrap();
        let git = Git2Repo::new();
        assert!(!git.is_repo(&nested));
        assert!(matches!(
            git.status(&nested),
            Err(GitError::NotARepository(_))
        ));
    }

    #[test]
    fn unstaged_diff_includes_untracked_file() {
        let (_dir, path) = init_repo();
        write(&path, "new.txt", "new content\n");
        let diff = Git2Repo::new().diff(&path, "new.txt", false).unwrap();
        assert!(diff.contains("+new content"), "{diff}");
    }

    #[test]
    fn staged_diff_without_head_includes_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let repo = git2::Repository::init(dir.path()).unwrap();
        let path = dir.path().join("new.txt");
        std::fs::write(&path, "new content\n").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("new.txt")).unwrap();
        index.write().unwrap();

        let diff = Git2Repo::new().diff(dir.path(), "new.txt", true).unwrap();
        assert!(diff.contains("+new content"), "{diff}");
    }

    #[test]
    fn ahead_behind_against_upstream() {
        let (_dir, path) = init_repo();
        let repo = git2::Repository::open(&path).unwrap();
        write(&path, "a.txt", "one\n");
        commit_all(&repo, &path, "initial");
        // Create a local upstream ref pointing at HEAD, then move
        // HEAD one commit ahead of it.
        let head = repo.head().unwrap().peel_to_commit().unwrap();

        repo.remote("origin", "https://example.invalid/repo.git")
            .unwrap();
        let branch_name = repo.head().unwrap().shorthand().unwrap().to_string();
        let mut config = repo.config().unwrap();
        config
            .set_str(&format!("branch.{branch_name}.remote"), "origin")
            .unwrap();
        config
            .set_str(
                &format!("branch.{branch_name}.merge"),
                &format!("refs/heads/{branch_name}"),
            )
            .unwrap();
        repo.reference(
            &format!("refs/remotes/origin/{branch_name}"),
            head.id(),
            false,
            "test upstream",
        )
        .unwrap();
        write(&path, "a.txt", "two\n");
        commit_all(&repo, &path, "second");
        let status = Git2Repo::new().status(&path).unwrap();
        assert_eq!(status.ahead, 1);
        assert_eq!(status.behind, 0);
    }
}
