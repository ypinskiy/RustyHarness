//! Tool loading at startup: seed built-ins from the bundled
//! `dist/` (Tauri resources, falling back to the source tree
//! in dev), discover folders, connect MCP servers, and apply
//! the persisted enabled/disabled set. The live set is built
//! fresh per run by [`ToolState::build_registry`], so toggling
//! a tool takes effect on the next run without a restart.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use mcp::McpClient;
use tools::{SideEffects, ToolRegistry};

use crate::state::ToolView;

/// One MCP server tool held for registry building.
pub struct McpToolSpec {
    pub server_id: String,
    pub definition: mcp::ToolDefinition,
    pub client: Arc<dyn McpClient>,
    pub version: String,
}

/// Loaded tools plus provenance metadata for the Settings UI.
#[derive(Default)]
pub struct ToolState {
    pub folder: tools::StartupReport,
    pub mcp_tools: Vec<McpToolSpec>,
    /// name -> builtin provenance (None for user tools).
    pub provenance: std::collections::HashMap<String, Option<bool>>,
    /// Discovery / MCP errors for the Settings warnings.
    pub errors: Vec<String>,
    pub disabled: HashSet<String>,
    /// Output truncation for tool results (Settings → General).
    pub truncation: tools::TruncationConfig,
    /// Bundled built-ins whose folders have been deleted.
    pub missing_builtins: Vec<ToolView>,
    /// Source used to rediscover deleted built-ins while Settings is open.
    pub builtin_source: Option<PathBuf>,
    /// Launch-time MCP health by server id.
    pub mcp_health: std::collections::HashMap<String, bool>,
}

impl ToolState {
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Build the registry for one run, honoring the global disabled set.
    #[must_use]
    pub fn build_registry(&self) -> ToolRegistry {
        self.build_registry_with_policies(&std::collections::BTreeMap::new())
    }

    /// Build a run registry with workspace overrides. An explicit
    /// workspace `enabled` value wins over the global setting.
    #[must_use]
    pub fn build_registry_with_policies(
        &self,
        policies: &std::collections::BTreeMap<String, store::WorkspaceToolPolicy>,
    ) -> ToolRegistry {
        let mut registry = ToolRegistry::new();
        for loaded in &self.folder.loaded {
            let name = &loaded.manifest.name;
            let enabled = policies
                .get(name)
                .and_then(|policy| policy.enabled)
                .unwrap_or(!self.disabled.contains(name));
            if enabled {
                registry.register(Arc::new(
                    tools::SubprocessTool::new(
                        loaded.manifest.clone(),
                        loaded.executable_path.clone(),
                    )
                    .with_truncation(self.truncation),
                ));
            }
        }
        for spec in &self.mcp_tools {
            let name = format!("mcp:{}:{}", spec.server_id, spec.definition.name);
            let enabled = policies
                .get(&name)
                .and_then(|policy| policy.enabled)
                .unwrap_or(!self.disabled.contains(&name));
            if enabled {
                registry.register(Arc::new(
                    mcp::McpTool::new(
                        &spec.server_id,
                        spec.client.clone(),
                        spec.definition.clone(),
                        spec.version.clone(),
                    )
                    .with_truncation(self.truncation),
                ));
            }
        }
        registry
    }

    /// Refresh the missing-built-in list after a folder is deleted or
    /// restored outside the running process.
    pub fn refresh_missing_builtins(&mut self, tools_dir: &Path) {
        if let Some(source) = self.builtin_source.as_deref() {
            self.missing_builtins = missing_builtins(source, tools_dir);
        }
    }

    #[must_use]
    pub fn list(&self) -> Vec<ToolView> {
        let mut views = Vec::new();
        for loaded in &self.folder.loaded {
            let name = &loaded.manifest.name;
            views.push(ToolView {
                name: name.clone(),
                description: loaded.manifest.description.clone(),
                args_schema: loaded.manifest.args_schema.clone(),
                side_effects: match loaded.manifest.side_effects {
                    SideEffects::ReadOnly => "read-only".to_string(),
                    SideEffects::Mutating => "mutating".to_string(),
                },
                version: loaded.manifest.version.clone(),
                builtin: Some(loaded.manifest.builtin),
                enabled: !self.disabled.contains(name),
                workspace_enabled: None,
                workspace_auto_approve: None,
                missing: false,
            });
        }
        for spec in &self.mcp_tools {
            let name = format!("mcp:{}:{}", spec.server_id, spec.definition.name);
            views.push(ToolView {
                name: name.clone(),
                description: spec.definition.description.clone(),
                args_schema: spec.definition.input_schema.clone(),
                side_effects: if spec.definition.annotations.read_only_hint {
                    "read-only".to_string()
                } else {
                    "mutating".to_string()
                },
                version: spec.version.clone(),
                builtin: None,
                enabled: !self.disabled.contains(&name),
                workspace_enabled: None,
                workspace_auto_approve: None,
                missing: false,
            });
        }
        views.extend(self.missing_builtins.iter().cloned());
        views
    }
}

fn disabled_path(global_dir: &Path) -> PathBuf {
    global_dir.join("tools-disabled.json")
}

fn load_disabled(global_dir: &Path) -> HashSet<String> {
    std::fs::read_to_string(disabled_path(global_dir))
        .ok()
        .and_then(|text| serde_json::from_str::<HashSet<String>>(&text).ok())
        .unwrap_or_default()
}

fn save_disabled(global_dir: &Path, disabled: &HashSet<String>) -> std::io::Result<()> {
    std::fs::write(
        disabled_path(global_dir),
        serde_json::to_string_pretty(disabled)?,
    )
}

/// Best-effort source for bundled built-in folders: Tauri
/// resource directory first, then the source tree (dev).
#[must_use]
pub fn builtin_source_dir(resource_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(resource_dir) = resource_dir {
        let candidate = resource_dir.join("builtin-tools").join("dist");
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    let dev = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("builtin-tools")
        .join("dist");
    if dev.is_dir() { Some(dev) } else { None }
}

fn missing_builtins(source: &Path, tools_dir: &Path) -> Vec<ToolView> {
    let mut missing = Vec::new();
    let Ok(entries) = std::fs::read_dir(source) else {
        return missing;
    };
    for entry in entries.flatten() {
        let folder = entry.path();
        let Ok(text) = std::fs::read_to_string(folder.join("tool.json")) else {
            continue;
        };
        let Ok(manifest) = tools::ToolManifest::parse(&text) else {
            continue;
        };
        if tools_dir.join(&manifest.id).exists() {
            continue;
        }
        missing.push(ToolView {
            name: manifest.name,
            description: manifest.description,
            args_schema: manifest.args_schema,
            side_effects: match manifest.side_effects {
                SideEffects::ReadOnly => "read-only".to_string(),
                SideEffects::Mutating => "mutating".to_string(),
            },
            version: manifest.version,
            builtin: Some(true),
            enabled: false,
            workspace_enabled: None,
            workspace_auto_approve: None,
            missing: true,
        });
    }
    missing.sort_by(|a, b| a.name.cmp(&b.name));
    missing
}

/// Build a truncation config from the General output cap (0 =
/// the crate default, currently 32 KiB).
#[must_use]
pub fn truncation_config_from_cap(cap: usize) -> tools::TruncationConfig {
    tools::TruncationConfig {
        max_bytes: if cap == 0 {
            tools::TruncationConfig::default().max_bytes
        } else {
            cap
        },
        ..tools::TruncationConfig::default()
    }
}

/// Load all tools. Never fails: seeding/discovery/MCP problems
/// are reported through `ToolState::errors` (ADR 0008/0009).
pub async fn load(
    global_dir: &Path,
    resource_dir: Option<&Path>,
    config_text: Option<&str>,
) -> ToolState {
    let mut state = ToolState {
        disabled: load_disabled(global_dir),
        ..ToolState::empty()
    };
    let source = builtin_source_dir(resource_dir);
    state.builtin_source = source.clone();
    if let Some(source) = source.as_deref()
        && let Err(err) =
            tools::seed_tools(source, &global_dir.join("tools"), env!("CARGO_PKG_VERSION"))
    {
        state.errors.push(format!("seeding built-in tools: {err}"));
    }
    if let Some(source) = source.as_deref() {
        state.missing_builtins = missing_builtins(source, &global_dir.join("tools"));
    }
    state.folder = tools::discover(&global_dir.join("tools"));
    for error in &state.folder.errors {
        state.errors.push(error.to_string());
    }
    for loaded in &state.folder.loaded {
        state
            .provenance
            .insert(loaded.manifest.name.clone(), Some(loaded.manifest.builtin));
    }

    if let Some(text) = config_text
        && let Ok(configs) = mcp::parse_config(text)
    {
        for (id, config) in &configs {
            state.mcp_health.insert(id.clone(), false);
            if !config.enabled {
                continue;
            }
            match mcp::connect(id, config).await {
                Err(err) => {
                    state.errors.push(format!("MCP server {id}: {err}"));
                }
                Ok(client) => match client.list_tools().await {
                    Err(err) => {
                        client.shutdown().await;
                        state.errors.push(format!("MCP server {id}: {err}"));
                    }
                    Ok(definitions) => {
                        state.mcp_health.insert(id.clone(), true);
                        let version = client.server_info().version.clone();
                        for definition in definitions {
                            state.mcp_tools.push(McpToolSpec {
                                server_id: id.clone(),
                                definition,
                                client: client.clone(),
                                version: version.clone(),
                            });
                        }
                    }
                },
            }
        }
    }
    state
}

/// Toggle a loaded tool's enabled state, persisted across
/// launches and applied by the next `build_registry`.
pub fn set_enabled(global_dir: &Path, state: &mut ToolState, name: &str, enabled: bool) {
    if enabled {
        state.disabled.remove(name);
    } else {
        state.disabled.insert(name.to_string());
    }
    let _ = save_disabled(global_dir, &state.disabled);
}

/// Restore one deleted built-in from the bundled source.
/// Returns an error string when the source is missing or the
/// folder already exists (restoring never overwrites edits).
pub fn restore_builtin(
    global_dir: &Path,
    resource_dir: Option<&Path>,
    id: &str,
) -> Result<(), String> {
    let Some(source) = builtin_source_dir(resource_dir) else {
        return Err("bundled built-in tools are not available".to_string());
    };
    tools::restore_builtin(&source, &global_dir.join("tools"), id).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disabled_persistence_round_trip() {
        let root = tempfile::tempdir().unwrap();
        let mut state = ToolState::empty();
        set_enabled(root.path(), &mut state, "shell", false);
        assert!(state.disabled.contains("shell"));
        set_enabled(root.path(), &mut state, "shell", true);
        assert!(!state.disabled.contains("shell"));
    }

    #[test]
    fn zero_output_cap_uses_default() {
        let config = truncation_config_from_cap(0);
        assert_eq!(
            config.max_bytes,
            tools::TruncationConfig::default().max_bytes
        );
    }

    #[tokio::test]
    async fn load_records_failed_mcp_health() {
        let root = tempfile::tempdir().unwrap();
        let config = r#"
            [mcp.servers.bad]
            transport = "stdio"
            command = "definitely-not-a-real-mcp-server-xyz"
            enabled = true
        "#;
        let state = load(root.path(), None, Some(config)).await;
        assert_eq!(state.mcp_health.get("bad"), Some(&false));
    }
}
