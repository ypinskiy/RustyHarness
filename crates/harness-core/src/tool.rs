//! Tool trait and registry. The harness has **no hard-coded tool
//! list**: the registry starts empty and holds whatever the
//! launch-time folder scan found (Phase 3.5). The only exception
//! is [`LoadSkillTool`], which reads the in-memory skills
//! registry (PLAN §3.16).
//!
//! Path safety is each tool's responsibility: the harness passes
//! the workspace via [`ToolContext::workspace_root`] (cwd +
//! `RUSTYHARNESS_WORKSPACE` for subprocess tools) and never
//! inspects paths itself.

use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use serde_json::Value;
use tools::SideEffects;

use crate::Result;

#[derive(Debug, Clone)]
pub struct ToolContext {
    /// Workspace root tools must confine themselves to.
    pub workspace_root: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    pub content: String,
    pub is_error: bool,
}

impl ToolOutput {
    #[must_use]
    pub fn ok(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: false,
        }
    }

    #[must_use]
    pub fn error(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: true,
        }
    }
}

#[async_trait::async_trait]
pub trait Tool: Send + Sync {
    fn name(&self) -> &str;
    fn description(&self) -> &str;
    /// JSON Schema for the tool's arguments.
    fn args_schema(&self) -> Value;
    fn side_effects(&self) -> SideEffects;
    fn version(&self) -> &str;

    /// Validate call arguments before execution. The folder-tool
    /// executor overrides this with JSON Schema validation
    /// (Phase 3.5); the default accepts anything.
    ///
    /// # Errors
    ///
    /// Returns a message naming the failing field when the
    /// arguments are invalid; the tool is not executed.
    fn validate_args(&self, _args: &Value) -> std::result::Result<(), String> {
        Ok(())
    }

    /// Execute with validated arguments. Tools enforce workspace
    /// confinement themselves (PLAN §4.5).
    async fn execute(&self, args: Value, ctx: &ToolContext) -> Result<ToolOutput>;
}

/// Metadata the model/UI sees for a registered tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolInfo {
    pub name: String,
    pub description: String,
    pub args_schema: Value,
    pub side_effects: SideEffects,
    pub version: String,
}

/// In-memory snapshot of the launch-time scan. First registration
/// of a name wins; duplicates are rejected (Phase 3.5 merge rule).
#[derive(Default)]
pub struct ToolRegistry {
    tools: BTreeMap<String, Arc<dyn Tool>>,
}

impl ToolRegistry {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a tool. Returns `false` (keeping the existing
    /// tool) when the name is already taken.
    pub fn register(&mut self, tool: Arc<dyn Tool>) -> bool {
        if self.tools.contains_key(tool.name()) {
            return false;
        }
        self.tools.insert(tool.name().to_string(), tool);
        true
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Arc<dyn Tool>> {
        self.tools.get(name)
    }

    #[must_use]
    pub fn list(&self) -> Vec<ToolInfo> {
        self.tools
            .values()
            .map(|t| ToolInfo {
                name: t.name().to_string(),
                description: t.description().to_string(),
                args_schema: t.args_schema(),
                side_effects: t.side_effects(),
                version: t.version().to_string(),
            })
            .collect()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tools.is_empty()
    }
}

// ---------------------------------------------------------------------------
// load_skill — the one harness-internal tool (PLAN §3.16).
// ---------------------------------------------------------------------------

/// Source of skill bodies. Phase 4 implements this from the
/// skills discovery registry; tests use a fake.
pub trait SkillProvider: Send + Sync {
    fn load(&self, name: &str) -> Option<String>;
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

    async fn execute(&self, args: Value, _ctx: &ToolContext) -> Result<ToolOutput> {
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
    use async_trait::async_trait;
    use std::sync::Mutex;

    struct FakeTool {
        name: &'static str,
    }

    #[async_trait]
    impl Tool for FakeTool {
        fn name(&self) -> &str {
            self.name
        }
        fn description(&self) -> &'static str {
            "fake"
        }
        fn args_schema(&self) -> Value {
            serde_json::json!({"type": "object"})
        }
        fn side_effects(&self) -> SideEffects {
            SideEffects::ReadOnly
        }
        fn version(&self) -> &'static str {
            "0.0.1"
        }
        async fn execute(&self, _args: Value, _ctx: &ToolContext) -> Result<ToolOutput> {
            Ok(ToolOutput::ok("fake result"))
        }
    }

    struct FakeSkills(Mutex<std::collections::HashMap<String, String>>);

    impl SkillProvider for FakeSkills {
        fn load(&self, name: &str) -> Option<String> {
            self.0.lock().unwrap().get(name).cloned()
        }
    }

    #[tokio::test]
    async fn registry_starts_empty_and_first_registration_wins() {
        let mut registry = ToolRegistry::new();
        assert!(registry.is_empty(), "no hard-coded tools");
        assert!(registry.register(Arc::new(FakeTool { name: "echo" })));
        assert!(!registry.register(Arc::new(FakeTool { name: "echo" })));
        assert_eq!(registry.list().len(), 1);
    }

    #[tokio::test]
    async fn load_skill_returns_body_or_error() {
        let mut skills = std::collections::HashMap::new();
        skills.insert("rust-tests".to_string(), "write good tests".to_string());
        let tool = LoadSkillTool::new(Arc::new(FakeSkills(Mutex::new(skills))));
        let ctx = ToolContext {
            workspace_root: PathBuf::from("/ws"),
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
