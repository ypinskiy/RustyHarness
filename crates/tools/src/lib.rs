//! Folder-based tool discovery, registry, and subprocess execution
//! (Phase 3.5). Design locked in ADR 0008.
//!
//! Phase 1 establishes only [`SideEffects`], the manifest field
//! that decides approval (PLAN §4.5): `read-only` tools run freely,
//! `mutating` (the default) tools require approval.

pub mod manifest;

pub use manifest::SideEffects;
