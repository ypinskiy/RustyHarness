//! Git status/diff behind a trait (Phase 8). Backend decided in
//! ADR 0003: `git2` with vendored libgit2, no runtime `git`
//! dependency.
//!
//! Phase 1 establishes the trait seam and error type only; the
//! `git2` implementation lands in Phase 8.

pub mod repo;

pub use repo::{GitError, GitRepo, RepoStatus};
