//! Git abstraction seam (Phase 8 implementation).

use std::path::Path;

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

/// Snapshot of a repository's state for the sidebar (PLAN §3.10).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RepoStatus {
    pub branch: Option<String>,
    pub ahead: usize,
    pub behind: usize,
    /// Number of changed paths (staged + unstaged + untracked).
    pub changed_count: usize,
}

/// Read-only git surface used by the UI and diagnostics.
/// Writes (commit/stash/checkout) are non-goals in v1 (PLAN §3.10).
pub trait GitRepo {
    fn is_repo(&self, path: &Path) -> bool;
    /// Current status of the repository at `path`.
    ///
    /// # Errors
    ///
    /// Returns [`GitError::NotARepository`] when `path` is not a
    /// repository, or [`GitError::Operation`] on other failures.
    fn status(&self, path: &Path) -> Result<RepoStatus>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn not_a_repo_error_names_path() {
        let err = GitError::NotARepository("/proj".to_string());
        assert!(err.to_string().contains("/proj"));
    }
}
