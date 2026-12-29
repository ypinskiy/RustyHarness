//! Path resolution for the global directory and workspaces.
//!
//! Global root: `directories::ProjectDirs::from("", "", "RustyHarness")`
//! `.data_dir()` — `%APPDATA%\RustyHarness\data\` on Windows,
//! `~/Library/Application Support/RustyHarness/` on macOS,
//! `~/.local/share/rustyharness/` on Linux (ADR 0013; the
//! `directories` crate lowercases the application name there).
//!
//! Directories are created **lazily** by [`ensure`]: resolving a
//! path never touches the disk. Callers create only what they need
//! (e.g. `sessions/<workspace_id>/` when saving the first session),
//! so a fresh install does not sprout empty folders.

use std::path::{Path, PathBuf};

use directories::ProjectDirs;
use harness_core::{HarnessError, Result};

pub const APP_NAME: &str = "RustyHarness";
pub const HARNESS_DIR_NAME: &str = ".rustyharness";

/// All paths under the single global data directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobalPaths {
    root: PathBuf,
}

impl GlobalPaths {
    /// Resolve from the OS data directory.
    ///
    /// # Errors
    ///
    /// Returns [`HarnessError::GlobalDirUnavailable`] when no data
    /// directory can be determined (headless/embedded environments).
    pub fn resolve() -> Result<Self> {
        ProjectDirs::from("", "", APP_NAME)
            .map(|dirs| Self {
                root: dirs.data_dir().to_path_buf(),
            })
            .ok_or_else(|| HarnessError::GlobalDirUnavailable {
                app_name: APP_NAME.to_string(),
            })
    }

    /// Construct from an explicit root (tests, `--global-dir` overrides).
    #[must_use]
    pub fn from_root(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    #[must_use]
    pub fn config_file(&self) -> PathBuf {
        self.root.join("config.toml")
    }

    #[must_use]
    pub fn logs_dir(&self) -> PathBuf {
        self.root.join("logs")
    }

    #[must_use]
    pub fn skills_dir(&self) -> PathBuf {
        self.root.join("skills")
    }

    #[must_use]
    pub fn context_dir(&self) -> PathBuf {
        self.root.join("context")
    }

    #[must_use]
    pub fn extensions_dir(&self) -> PathBuf {
        self.root.join("extensions")
    }

    #[must_use]
    pub fn tools_dir(&self) -> PathBuf {
        self.root.join("tools")
    }

    #[must_use]
    pub fn sessions_dir(&self) -> PathBuf {
        self.root.join("sessions")
    }

    /// `<global>/sessions/<workspace_id>/` — one folder per workspace.
    #[must_use]
    pub fn workspace_sessions_dir(&self, workspace_id: &str) -> PathBuf {
        self.sessions_dir().join(workspace_id)
    }

    #[must_use]
    pub fn checkpoints_dir(&self, session_id: &str) -> PathBuf {
        self.root.join("checkpoints").join(session_id)
    }

    /// Create a directory (and parents) if missing.
    ///
    /// # Errors
    ///
    /// Returns a [`HarnessError::Io`] naming the directory when
    /// creation fails (e.g. a parent path is a file).
    pub fn ensure(dir: &Path) -> Result<()> {
        std::fs::create_dir_all(dir).map_err(|source| {
            HarnessError::io(format!("creating directory {}", dir.display()), source)
        })
    }

    /// Lazily create this directory only. No parent/global dirs
    /// other than `dir`'s ancestors are created beyond what
    /// `create_dir_all` implies.
    ///
    /// # Errors
    ///
    /// See [`GlobalPaths::ensure`].
    pub fn ensure_dir(&self, dir: &Path) -> Result<()> {
        Self::ensure(dir)
    }
}

/// All paths inside one workspace's `.rustyharness/` directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspacePaths {
    harness_dir: PathBuf,
}

impl WorkspacePaths {
    #[must_use]
    pub fn new(workspace_root: impl AsRef<Path>) -> Self {
        Self {
            harness_dir: workspace_root.as_ref().join(HARNESS_DIR_NAME),
        }
    }

    #[must_use]
    pub fn harness_dir(&self) -> &Path {
        &self.harness_dir
    }

    #[must_use]
    pub fn skills_dir(&self) -> PathBuf {
        self.harness_dir.join("skills")
    }

    #[must_use]
    pub fn context_dir(&self) -> PathBuf {
        self.harness_dir.join("context")
    }

    #[must_use]
    pub fn todo_file(&self) -> PathBuf {
        self.harness_dir.join("TODO.md")
    }

    #[must_use]
    pub fn scratch_file(&self) -> PathBuf {
        self.harness_dir.join("SCRATCH.md")
    }

    #[must_use]
    pub fn project_file(&self) -> PathBuf {
        self.harness_dir.join("PROJECT.md")
    }

    /// Create `.rustyharness/` (and parents) if missing.
    ///
    /// # Errors
    ///
    /// See [`GlobalPaths::ensure`].
    pub fn ensure(&self) -> Result<()> {
        GlobalPaths::ensure(&self.harness_dir)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn global_paths_layout() {
        let g = GlobalPaths::from_root("/data/RustyHarness");
        assert_eq!(g.root(), Path::new("/data/RustyHarness"));
        assert_eq!(g.config_file(), Path::new("/data/RustyHarness/config.toml"));
        assert_eq!(g.logs_dir(), Path::new("/data/RustyHarness/logs"));
        assert_eq!(g.tools_dir(), Path::new("/data/RustyHarness/tools"));
        assert_eq!(
            g.workspace_sessions_dir("ws-1"),
            Path::new("/data/RustyHarness/sessions/ws-1")
        );
        assert_eq!(
            g.checkpoints_dir("sess-1"),
            Path::new("/data/RustyHarness/checkpoints/sess-1")
        );
    }

    #[test]
    fn resolving_does_not_touch_disk() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("not-yet-created");
        let g = GlobalPaths::from_root(&root);
        let _ = g.tools_dir();
        assert!(!root.exists(), "path resolution must be pure");
    }

    #[test]
    fn ensure_creates_dirs_and_is_idempotent() {
        let tmp = tempfile::TempDir::new().unwrap();
        let g = GlobalPaths::from_root(tmp.path().join("global"));
        g.ensure_dir(&g.tools_dir()).unwrap();
        assert!(g.tools_dir().is_dir());
        g.ensure_dir(&g.tools_dir()).unwrap(); // second call: no error
    }

    #[test]
    fn ensure_reports_blocked_parent_with_context() {
        let tmp = tempfile::TempDir::new().unwrap();
        let blocker = tmp.path().join("blocker");
        std::fs::write(&blocker, "file, not a directory").unwrap();
        let err = GlobalPaths::ensure(&blocker.join("child")).unwrap_err();
        assert!(err.to_string().contains("creating directory"), "{err}");
    }

    #[test]
    fn resolve_returns_os_data_dir_when_available() {
        // CI/desktop hosts always have a data dir; this test guards
        // against regressions in the ProjectDirs call shape (ADR 0013).
        let g = GlobalPaths::resolve().expect("data dir resolves");
        // The `directories` crate lowercases the app name on
        // Linux, so compare case-insensitively.
        assert!(
            g.root()
                .to_string_lossy()
                .to_lowercase()
                .contains(&APP_NAME.to_lowercase())
        );
    }

    #[test]
    fn workspace_paths_layout() {
        let w = WorkspacePaths::new("/proj");
        assert_eq!(w.harness_dir(), Path::new("/proj/.rustyharness"));
        assert_eq!(w.skills_dir(), Path::new("/proj/.rustyharness/skills"));
        assert_eq!(w.context_dir(), Path::new("/proj/.rustyharness/context"));
        assert_eq!(w.todo_file(), Path::new("/proj/.rustyharness/TODO.md"));
        assert_eq!(
            w.scratch_file(),
            Path::new("/proj/.rustyharness/SCRATCH.md")
        );
        assert_eq!(
            w.project_file(),
            Path::new("/proj/.rustyharness/PROJECT.md")
        );
    }

    #[test]
    fn workspace_ensure_creates_harness_dir() {
        let tmp = tempfile::TempDir::new().unwrap();
        let w = WorkspacePaths::new(tmp.path());
        w.ensure().unwrap();
        assert!(w.harness_dir().is_dir());
    }
}
