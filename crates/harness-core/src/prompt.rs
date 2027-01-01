//! System-prompt builder: base instructions + context files +
//! always-on skills + PROJECT.md/SCRATCH.md + harness-file duties
//! (PLAN §3.17, §4.2). Phase 4 fills the sources (skills/context
//! discovery); Phase 3 establishes the assembly and caps.
//!
//! Scratch/project files are size-capped so a runaway file cannot
//! blow the context window; overflow is marked, not silent.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use skills::Activation;

pub const DEFAULT_FILE_CAP_CHARS: usize = 8_000;

#[derive(Debug, Clone)]
pub struct PromptSources {
    /// Hand-authored context files, in injection order
    /// (global first, then project; Phase 4 discovery).
    pub context_files: Vec<(String, String)>,
    /// Context files omitted because the configured byte budget was exceeded.
    pub context_overflow: Vec<String>,
    /// `activation: always` skills: (name, body).
    pub always_on_skills: Vec<(String, String)>,
    /// Skill catalog for on-demand loading: (name, description).
    pub available_skills: Vec<(String, String)>,
    /// Contents of `.rustyharness/PROJECT.md`, if seeded.
    pub project_file: Option<String>,
    /// Contents of `.rustyharness/SCRATCH.md`, if seeded.
    pub scratch_file: Option<String>,
    pub file_cap_chars: usize,
    /// Registry used by the internal `load_skill` tool. Keeping the
    /// registry with the prompt sources ensures the tool and prompt see
    /// exactly the same discovery snapshot.
    pub skill_registry: Option<Arc<skills::SkillRegistry>>,
}

impl Default for PromptSources {
    fn default() -> Self {
        Self {
            context_files: Vec::new(),
            context_overflow: Vec::new(),
            always_on_skills: Vec::new(),
            available_skills: Vec::new(),
            project_file: None,
            scratch_file: None,
            file_cap_chars: DEFAULT_FILE_CAP_CHARS,
            skill_registry: None,
        }
    }
}

impl PromptSources {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

/// Base instructions, including the harness-file duties (§3.17).
pub const BASE_INSTRUCTIONS: &str = "\
You are RustyHarness, a coding agent working in a local project. \
Use the available tools to read, edit, and run commands. \
Work incrementally: read before editing, verify with tests or \
builds when you change code, and ask the user with ask_user \
rather than guessing when ambiguity would change the outcome.\n\n\
Harness-managed project files (in .rustyharness/): keep TODO.md \
up to date with your plan (check steps off as you finish them), \
maintain SCRATCH.md with findings worth keeping in context, and \
update PROJECT.md when scope or features change. Edits to these \
three files do not need approval.\n\n\
Tools listed as read-only run freely; other tools need approval. \
When you finish a task, summarize what changed.";

#[allow(clippy::format_push_string)]
fn capped(label: &str, content: &str, cap: usize, out: &mut String) {
    if content.len() > cap {
        let cut = content
            .char_indices()
            .nth(cap)
            .map_or(content.len(), |(i, _)| i);
        out.push_str(&format!(
            "## {label}\n\n{}\n\n… [truncated at {cap} chars]\n\n",
            &content[..cut]
        ));
    } else {
        out.push_str(&format!("## {label}\n\n{content}\n\n"));
    }
}

#[allow(clippy::format_push_string)]
/// Assemble the system prompt from `sources`.
#[must_use]
pub fn build_system_prompt(sources: &PromptSources) -> String {
    let mut out = String::from(BASE_INSTRUCTIONS);
    out.push_str("\n\n");

    if !sources.available_skills.is_empty() {
        out.push_str("## Available skills\n\n");
        out.push_str(
            "Load a skill's full instructions with the load_skill tool when it looks relevant:\n\n",
        );
        for (name, description) in &sources.available_skills {
            out.push_str(&format!("- `{name}` — {description}\n"));
        }
        out.push('\n');
    }

    for (name, body) in &sources.always_on_skills {
        out.push_str(&format!("## Skill: {name}\n\n{body}\n\n"));
    }

    for (name, content) in &sources.context_files {
        capped(
            &format!("Context: {name}"),
            content,
            sources.file_cap_chars,
            &mut out,
        );
    }
    if !sources.context_overflow.is_empty() {
        out.push_str("## Context overflow\n\nThe following context files were omitted because the context budget was exceeded:\n");
        for name in &sources.context_overflow {
            out.push_str(&format!("- {name}\n"));
        }
        out.push('\n');
    }

    if let Some(project) = &sources.project_file {
        capped(
            "Project summary (PROJECT.md)",
            project,
            sources.file_cap_chars,
            &mut out,
        );
    }
    if let Some(scratch) = &sources.scratch_file {
        capped(
            "Working memory (SCRATCH.md)",
            scratch,
            sources.file_cap_chars,
            &mut out,
        );
    }
    out
}

/// Load prompt sources from disk for one workspace: skills
/// discovery (global + project, disabled excluded), context
/// files, and the harness-managed PROJECT.md / SCRATCH.md.
/// Always-on skills go up front; on-demand skills enter the
/// catalog only (PLAN §3.2, §3.3, §3.17).
#[must_use]
pub fn load_prompt_sources(global_dir: &Path, workspace_root: &Path) -> PromptSources {
    load_prompt_sources_with_limits(
        global_dir,
        workspace_root,
        skills::DEFAULT_CONTEXT_BUDGET_BYTES,
        DEFAULT_FILE_CAP_CHARS,
    )
}

/// Load prompt sources with explicit context/file budgets. A zero
/// context budget means the crate default; individual files are always
/// capped so a single large file cannot exhaust the prompt.
#[must_use]
pub fn load_prompt_sources_with_limits(
    global_dir: &Path,
    workspace_root: &Path,
    context_budget_bytes: usize,
    file_cap_chars: usize,
) -> PromptSources {
    let context_budget_bytes = if context_budget_bytes == 0 {
        skills::DEFAULT_CONTEXT_BUDGET_BYTES
    } else {
        context_budget_bytes
    };
    let file_cap_chars = if file_cap_chars == 0 {
        DEFAULT_FILE_CAP_CHARS
    } else {
        file_cap_chars
    };
    let disabled = skills::load_disabled(global_dir);
    let extension_report = extensions::discover(global_dir);
    let skill_roots: Vec<(String, PathBuf)> = extension_report
        .extensions
        .iter()
        .filter(|extension| extension.enabled)
        .flat_map(|extension| {
            extension
                .skill_roots()
                .into_iter()
                .map(move |dir| (extension.id.clone(), dir))
        })
        .collect();
    let context_roots: Vec<(String, PathBuf)> = extension_report
        .extensions
        .iter()
        .filter(|extension| extension.enabled)
        .flat_map(|extension| {
            extension
                .context_roots()
                .into_iter()
                .map(move |dir| (extension.id.clone(), dir))
        })
        .collect();
    let report =
        skills::discover_with_extensions(global_dir, workspace_root, &disabled, &skill_roots);
    let registry = Arc::new(skills::SkillRegistry::from_report(&report));
    let context = skills::load_context_with_extensions(
        global_dir,
        workspace_root,
        context_budget_bytes,
        &context_roots,
    );
    let (project_file, scratch_file) = skills::read_project_files(workspace_root);
    PromptSources {
        context_files: context
            .files
            .iter()
            .map(|file| (file.name.clone(), file.content.clone()))
            .collect(),
        context_overflow: context.overflow,
        always_on_skills: registry.always_on(),
        available_skills: registry
            .catalog()
            .into_iter()
            .filter(|(name, _)| {
                registry
                    .get(name)
                    .is_some_and(|skill| skill.activation == Activation::OnDemand)
            })
            .collect(),
        project_file,
        scratch_file,
        file_cap_chars,
        skill_registry: Some(registry),
    }
}

/// Estimate tokens as `chars / 4` over serialized messages.
/// Compaction uses provider `usage` when available; this estimate
/// (labelled "(est.)") is the fallback (ADR 0006).
#[must_use]
pub fn estimate_tokens(messages: &[crate::model::Message]) -> usize {
    let chars: usize = messages
        .iter()
        .flat_map(|m| m.blocks.iter())
        .map(|b| match b {
            crate::model::Block::Text { text, .. } | crate::model::Block::Thinking { text, .. } => {
                text.len()
            }
            crate::model::Block::ToolCall { args, .. } => args.to_string().len(),
            crate::model::Block::ToolResult { content, .. } => content.len(),
            crate::model::Block::Compaction { text, .. } => text.len(),
        })
        .sum();
    chars.div_ceil(4)
}

/// Estimate tokens with the selected BPE tokenizer. The legacy
/// character estimator remains available for models without a known
/// BPE mapping and for deterministic headless tests.
#[must_use]
pub fn estimate_tokens_with(
    messages: &[crate::model::Message],
    kind: crate::tokenizer::TokenizerKind,
) -> usize {
    if kind == crate::tokenizer::TokenizerKind::Char {
        return estimate_tokens(messages);
    }
    let mut text = String::new();
    for block in messages.iter().flat_map(|message| &message.blocks) {
        let fragment = match block {
            crate::model::Block::Text { text, .. }
            | crate::model::Block::Thinking { text, .. }
            | crate::model::Block::Compaction { text, .. } => text.clone(),
            crate::model::Block::ToolCall { args, .. } => args.to_string(),
            crate::model::Block::ToolResult { content, .. } => content.clone(),
        };
        if !text.is_empty() {
            text.push('\n');
        }
        text.push_str(&fragment);
    }
    crate::tokenizer::estimate_text_tokens(&text, kind)
}

/// Estimate the complete request context, including the system prompt.
/// Keeping this in one helper prevents compaction from measuring only
/// the transcript while the provider receives a larger prompt.
#[must_use]
pub fn estimate_tokens_with_system(
    system_prompt: &str,
    messages: &[crate::model::Message],
    kind: crate::tokenizer::TokenizerKind,
) -> usize {
    crate::tokenizer::estimate_text_tokens(system_prompt, kind)
        .saturating_add(estimate_tokens_with(messages, kind))
}

/// Render an attachment into a text block for the user message.
#[must_use]
pub fn attachment_block_text(name: &str, content: &str) -> String {
    format!("--- Attachment: {name} ---\n{content}")
}

/// Deduplicate (name, content) context entries, keeping the last
/// occurrence — used by Phase 4 discovery when a project file
/// replaces a global one with the same filename.
#[must_use]
pub fn dedupe_by_name(entries: Vec<(String, String)>) -> Vec<(String, String)> {
    let mut by_name: BTreeMap<String, String> = BTreeMap::new();
    for (name, content) in entries {
        by_name.insert(name, content);
    }
    by_name.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prompt_includes_base_duties_and_sources() {
        let sources = PromptSources {
            context_files: vec![("global.md".into(), "global context".into())],
            context_overflow: Vec::new(),
            always_on_skills: vec![("rust-style".into(), "use rustfmt".into())],
            available_skills: vec![("testing".into(), "write tests".into())],
            project_file: Some("Project overview".into()),
            scratch_file: Some("found X".into()),
            file_cap_chars: 8000,
            skill_registry: None,
        };
        let prompt = build_system_prompt(&sources);
        assert!(prompt.contains("Harness-managed project files"));
        assert!(prompt.contains("`testing` — write tests"));
        assert!(prompt.contains("## Skill: rust-style"));
        assert!(prompt.contains("global context"));
        assert!(prompt.contains("Project summary (PROJECT.md)"));
        assert!(prompt.contains("found X"));
    }

    #[test]
    fn oversized_file_is_capped_with_marker() {
        let sources = PromptSources {
            scratch_file: Some("x".repeat(100)),
            file_cap_chars: 10,
            ..Default::default()
        };
        let prompt = build_system_prompt(&sources);
        assert!(prompt.contains("… [truncated at 10 chars]"));
        assert!(
            prompt.contains(&format!("{}x", "")),
            "scratch section present"
        );
        assert!(prompt.contains("xxxxxxxxxx\n"), "exactly 10 chars kept");
        assert!(!prompt.contains("xxxxxxxxxxx"), "11th char must be cut");
    }

    #[test]
    fn context_overflow_is_retained_and_reported() {
        let global = tempfile::tempdir().unwrap();
        let workspace = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(global.path().join("context")).unwrap();
        std::fs::write(global.path().join("context/large.md"), "x".repeat(20)).unwrap();
        let sources = load_prompt_sources_with_limits(global.path(), workspace.path(), 5, 100);
        assert_eq!(sources.context_overflow, vec!["large.md"]);
        let prompt = build_system_prompt(&sources);
        assert!(prompt.contains("## Context overflow"));
        assert!(prompt.contains("large.md"));
    }

    #[test]
    fn extension_skills_merge_with_user_precedence() {
        let global = tempfile::tempdir().unwrap();
        let workspace = tempfile::tempdir().unwrap();
        let ext_dir = global.path().join("extensions").join("demo");
        std::fs::create_dir_all(ext_dir.join("skills")).unwrap();
        std::fs::write(
            ext_dir.join("extension.json"),
            r#"{"id": "demo", "name": "Demo", "version": "1.0.0"}"#,
        )
        .unwrap();
        std::fs::write(
            ext_dir.join("skills").join("shared.md"),
            "---\nname: shared\ndescription: extension copy\nactivation: always\n---\n# Shared",
        )
        .unwrap();
        std::fs::write(
            ext_dir.join("skills").join("ext-only.md"),
            "---\nname: ext-only\ndescription: only in extension\nactivation: always\n---\n# Ext",
        )
        .unwrap();
        std::fs::create_dir_all(global.path().join("skills")).unwrap();
        std::fs::write(
            global.path().join("skills").join("shared.md"),
            "---\nname: shared\ndescription: user copy\nactivation: always\n---\n# Shared user",
        )
        .unwrap();
        let sources = load_prompt_sources(global.path(), workspace.path());
        assert!(
            sources
                .always_on_skills
                .iter()
                .any(|(name, _)| name == "ext-only")
        );
        // User skill wins: the prompt carries the user body, not
        // the extension copy.
        assert!(
            sources
                .always_on_skills
                .iter()
                .any(|(name, body)| name == "shared" && body.contains("# Shared user"))
        );
        assert!(
            !sources
                .always_on_skills
                .iter()
                .any(|(_, body)| body == "# Shared")
        );
    }

    #[test]
    fn estimate_tokens_is_chars_over_four_rounded_up() {
        let messages = vec![crate::model::Message::user_text("12345678")];
        assert_eq!(estimate_tokens(&messages), 2);
    }

    #[test]
    fn dedupe_by_name_keeps_last() {
        let out = dedupe_by_name(vec![
            ("a.md".into(), "global".into()),
            ("a.md".into(), "project".into()),
        ]);
        assert_eq!(out, vec![("a.md".to_string(), "project".to_string())]);
    }
}
