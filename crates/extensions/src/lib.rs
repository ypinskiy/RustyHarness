//! Global extension discovery (Phase 10). v1 is declarative
//! manifests only — see ADR 0005 and the locked `extension.json`
//! schema there.
//!
//! Phase 1 establishes only the [`ExtensionManifest`] type.

pub mod manifest;

pub use manifest::{Contributions, ExtensionManifest};
