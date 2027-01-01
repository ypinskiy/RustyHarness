//! Git status/diff behind a trait (Phase 8). Backend decided in
//! ADR 0003: `git2` with vendored libgit2, no runtime `git`
//! dependency.
//!
//! Phase 1 establishes the trait seam and error type only; the
//! `git2` implementation lands in Phase 8.

pub mod checkpoint;
pub mod diagnostics;
pub mod repo;
pub mod snapshot;

pub use checkpoint::{
    Checkpoint, CheckpointKind, FileFingerprint, MAX_CHECKPOINTS, UndoReport, capture,
    capture_with_retention, latest, restore_latest,
};
pub use diagnostics::{CheckCommand, DEFAULT_TIMEOUT_SECONDS, DiagnosticsResult, detect, run};
pub use repo::{Git2Repo, GitError, GitRepo, PathStatus, RepoStatus, Result};
pub use snapshot::finalize as finalize_checkpoint;
