//! `load_skill` — the one harness-internal tool (PLAN §3.16),
//! because it reads the in-memory skills registry. Everything
//! else (trait, registry, subprocess executor) lives in the
//! `tools` crate and is re-exported here for convenience.

pub use tools::{Tool, ToolContext, ToolInfo, ToolOutput, ToolRegistry};

use std::sync::Arc;

use serde_json::Value;
use tools::SideEffects;

/// Source of skill bodies. Phase 4 implements this from the
/// skills discovery registry; tests use a fake.
pub trait SkillProvider: Send + Sync {
    fn load(&self, name: &str) -> Option<String>;
}

/// `SkillProvider` backed by a real [`skills::SkillRegistry`]
/// from discovery. Disabled skills are absent from the
/// registry, so they cannot be loaded either.
#[derive(Debug)]
pub struct SkillsProvider(pub std::sync::Arc<skills::SkillRegistry>);

impl SkillProvider for SkillsProvider {
    fn load(&self, name: &str) -> Option<String> {
        self.0.load_body(name)
    }
}

/// Harness-internal `load_skill` tool. Read-only, always available
/// once a `SkillProvider` is wired in.
pub struct LoadSkillTool {
    skills: Arc<dyn SkillProvider>,
}

impl LoadSkillTool {
    #[must_use]
    pub fn new(skills: Arc<dyn SkillProvider>) -> Self {
        Self { skills }
    }
}

#[async_trait::async_trait]
impl Tool for LoadSkillTool {
    fn name(&self) -> &'static str {
        "load_skill"
    }

    fn description(&self) -> &'static str {
        "Load a skill's full instructions by name. Skills are listed by name and description in the system prompt."
    }

    fn args_schema(&self) -> Value {
        serde_json::json!({
            "type": "object",
            "additionalProperties": false,
            "properties": { "name": { "type": "string" } },
            "required": ["name"]
        })
    }

    fn side_effects(&self) -> SideEffects {
        SideEffects::ReadOnly
    }

    fn version(&self) -> &'static str {
        "harness"
    }

    async fn execute(&self, args: Value, _ctx: &ToolContext) -> tools::Result<ToolOutput> {
        let Some(name) = args.get("name").and_then(Value::as_str) else {
            return Ok(ToolOutput::error(
                "load_skill requires a string `name` argument",
            ));
        };
        match self.skills.load(name) {
            Some(body) => Ok(ToolOutput::ok(body)),
            None => Ok(ToolOutput::error(format!("Unknown skill: {name}"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    struct FakeSkills(Mutex<std::collections::HashMap<String, String>>);

    impl SkillProvider for FakeSkills {
        fn load(&self, name: &str) -> Option<String> {
            self.0.lock().unwrap().get(name).cloned()
        }
    }

    #[tokio::test]
    async fn load_skill_returns_body_or_error() {
        let mut skills = std::collections::HashMap::new();
        skills.insert("rust-tests".to_string(), "write good tests".to_string());
        let tool = LoadSkillTool::new(Arc::new(FakeSkills(Mutex::new(skills))));
        let ctx = ToolContext {
            workspace_root: std::path::PathBuf::from("/ws"),
        };
        let out = tool
            .execute(serde_json::json!({ "name": "rust-tests" }), &ctx)
            .await
            .unwrap();
        assert_eq!(out.content, "write good tests");

        let out = tool
            .execute(serde_json::json!({ "name": "missing" }), &ctx)
            .await
            .unwrap();
        assert!(out.is_error);
    }
}
