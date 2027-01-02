//! Skills + context discovery (Phase 4).
//!
//! Activation policy decided in `docs/adr/skill-activation.md`:
//! on-demand via the harness-internal `load_skill` tool by
//! default; `always` skills enter the system prompt up front.
//! Keyword auto-injection is rejected for v1.
//!
//! Discovery folders: `<global-dir>/skills` and
//! `<workspace>/.rustyharness/skills` (project overrides
//! global by `name`); context from the matching `context/`
//! folders. Harness-owned project files live in
//! [`project`].

pub mod config;
pub mod context;
pub mod frontmatter;
pub mod paths;
pub mod project;
pub mod skill;
pub mod watch;

pub use config::{load_disabled, save_disabled, set_enabled};
pub use context::{
    ContextFile, ContextReport, ContextSource, DEFAULT_CONTEXT_BUDGET_BYTES, load_context,
    load_context_with_extensions,
};
pub use frontmatter::{Activation, ParsedSkill, SkillFrontmatter, parse_skill};
pub use paths::confined_path;
pub use project::{
    HARNESS_FILES, PROJECT_TEMPLATE, ProjectSeedReport, SCRATCH_TEMPLATE, TODO_TEMPLATE, TodoItem,
    is_harness_file, normalize_lexical, parse_todos, read_project_files, seed_project_files,
};
pub use skill::{
    Skill, SkillRegistry, SkillReport, SkillSource, discover, discover_with_extensions,
};
pub use watch::{LoadedChange, watch, watch_with_runtime};
