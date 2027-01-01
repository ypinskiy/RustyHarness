//! Folder-based tools: `tool.json` manifests, launch-time
//! discovery, built-in seeding, and subprocess execution.
//! Design locked in ADR 0008; execution correctness in PLAN §3.25.

pub mod capture;
pub mod discovery;
pub mod error;
pub mod execute;
pub mod manifest;
pub mod process;
pub mod seed;
pub mod tool;
pub mod truncate;

pub use capture::{CapturedOutput, read_capped};
pub use discovery::{DiscoveryError, DiscoveryErrorKind, LoadedTool, StartupReport, discover};
pub use error::ToolError;
pub use execute::SubprocessTool;
pub use manifest::{SideEffects, ToolManifest};
pub use seed::{SeedReport, SeededRecord, restore_builtin, seed_tools};
pub use tool::{Result, Tool, ToolContext, ToolInfo, ToolOutput, ToolRegistry};
pub use truncate::{TruncationConfig, truncate_output};
