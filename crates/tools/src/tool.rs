//! Tool trait and registry. The harness has **no hard-coded tool
//! list**: the registry starts empty and holds whatever the
//! launch-time folder scan found (Phase 3.5). `load_skill` is implemented
//! in `harness-core` because it reads the in-memory skills registry;
//! `ask_user` and `todo` are loop-internal pseudo-tools (PLAN §3.16).
//!
//! Path safety is each tool's responsibility: the harness passes
//! the workspace via [`ToolContext::workspace_root`] (cwd +
//! `RUSTYHARNESS_WORKSPACE` for subprocess tools) and never
//! inspects paths itself.

use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use serde_json::Value;

use crate::{SideEffects, ToolError};

pub type Result<T> = std::result::Result<T, ToolError>;

#[derive(Debug, Clone)]
pub struct ToolContext {
    /// Workspace root tools must confine themselves to.
    pub workspace_root: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutput {
    pub content: String,
    pub is_error: bool,
    /// Optional structured state persisted with the tool result. This is
    /// used by stateful harness tools such as `todo`; ordinary tools leave
    /// it as `None`.
    pub details: Option<Value>,
}

impl ToolOutput {
    #[must_use]
    pub fn ok(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: false,
            details: None,
        }
    }

    #[must_use]
    pub fn error(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            is_error: true,
            details: None,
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

    /// Whether this tool explicitly opts into the harness-owned
    /// project-file approval bypass. The default is false; subprocess
    /// tools only return true when their manifest declares it.
    fn allows_harness_file_bypass(&self) -> bool {
        false
    }

    /// Validate call arguments before execution. The subprocess
    /// executor validates against the manifest's `args_schema`
    /// (PLAN §3.25); other implementations may accept anything.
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

    /// Add tools without replacing existing registrations. This is useful
    /// for installing harness-internal tools before user/MCP tools so the
    /// internal names remain reserved.
    pub fn extend(&mut self, other: ToolRegistry) {
        for (name, tool) in other.tools {
            self.tools.entry(name).or_insert(tool);
        }
    }

    /// Remove a tool from this run's registry. Global and
    /// workspace policies are applied before execution.
    pub fn remove(&mut self, name: &str) -> Option<Arc<dyn Tool>> {
        self.tools.remove(name)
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

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;

    struct FakeTool {
        name: &'static str,
    }

    #[async_trait]
    impl Tool for FakeTool {
        fn name(&self) -> &'static str {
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

    #[tokio::test]
    async fn registry_starts_empty_and_first_registration_wins() {
        let mut registry = ToolRegistry::new();
        assert!(registry.is_empty(), "no hard-coded tools");
        assert!(registry.register(Arc::new(FakeTool { name: "echo" })));
        assert!(!registry.register(Arc::new(FakeTool { name: "echo" })));
        assert_eq!(registry.list().len(), 1);
    }
}
