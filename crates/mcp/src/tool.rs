//! MCP tools merged into the [`ToolRegistry`] as
//! `mcp:<server>:<tool>` (PLAN §3.31), going through the same
//! validation, approval, truncation, elapsed-time, and
//! version-recording pipeline as folder tools.

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;
use tools::{Result, SideEffects, Tool, ToolContext, ToolOutput, ToolRegistry, truncate_output};

use crate::{client::McpClient, error::McpError, transport::ServerConfig, types::ToolDefinition};

/// Outcome of one server's launch-time connection attempt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerStatus {
    /// Connected and its tools registered (possibly zero).
    Connected { version: String, tools: Vec<String> },
    /// Configured but `enabled = false`.
    Disabled,
    /// Connection or discovery failed; only this server is
    /// affected and the app still launches.
    Failed { error: String },
}

/// Report from [`connect_all`]: per-server status, in the
/// sorted order of the input configs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct McpStartupReport {
    pub servers: Vec<(String, ServerStatus)>,
}

/// Initialize every enabled server in `configs` and merge its
/// tools into `registry`. A failure for one server is recorded
/// in the report and never aborts the remaining servers.
pub async fn connect_all(
    configs: &[(String, ServerConfig)],
    registry: &mut ToolRegistry,
) -> McpStartupReport {
    let mut report = McpStartupReport::default();
    for (id, config) in configs {
        if !config.enabled {
            report.servers.push((id.clone(), ServerStatus::Disabled));
            continue;
        }
        match crate::client::connect(id, config).await {
            Err(e) => report.servers.push((
                id.clone(),
                ServerStatus::Failed {
                    error: e.to_string(),
                },
            )),
            Ok(client) => match client.list_tools().await {
                Err(e) => {
                    client.shutdown().await;
                    report.servers.push((
                        id.clone(),
                        ServerStatus::Failed {
                            error: e.to_string(),
                        },
                    ));
                }
                Ok(definitions) => {
                    let version = client.server_info().version.clone();
                    let mut registered = Vec::new();
                    for definition in definitions {
                        let tool = McpTool::new(id, client.clone(), definition, version.clone());
                        let name = tool.name().to_string();
                        if registry.register(Arc::new(tool)) {
                            registered.push(name);
                        }
                    }
                    report.servers.push((
                        id.clone(),
                        ServerStatus::Connected {
                            version,
                            tools: registered,
                        },
                    ));
                }
            },
        }
    }
    report
}

/// One MCP server tool, adapted to the [`Tool`] trait.
pub struct McpTool {
    name: String,
    definition: ToolDefinition,
    client: Arc<dyn McpClient>,
    server_version: String,
    validator: Option<jsonschema::Validator>,
    schema_error: Option<String>,
    truncation: tools::TruncationConfig,
}

impl McpTool {
    #[must_use]
    pub fn new(
        server_id: &str,
        client: Arc<dyn McpClient>,
        definition: ToolDefinition,
        server_version: String,
    ) -> Self {
        let (validator, schema_error) = match jsonschema::validator_for(&definition.input_schema) {
            Ok(validator) => (Some(validator), None),
            Err(error) => (None, Some(error.to_string())),
        };
        let name = format!("mcp:{server_id}:{}", definition.name);
        Self {
            name,
            definition,
            client,
            server_version,
            validator,
            schema_error,
            truncation: tools::TruncationConfig::default(),
        }
    }

    #[must_use]
    pub fn with_truncation(mut self, truncation: tools::TruncationConfig) -> Self {
        self.truncation = truncation;
        self
    }
}

#[async_trait]
impl Tool for McpTool {
    fn name(&self) -> &str {
        &self.name
    }

    fn description(&self) -> &str {
        &self.definition.description
    }

    fn args_schema(&self) -> Value {
        self.definition.input_schema.clone()
    }

    fn side_effects(&self) -> SideEffects {
        // MCP tools default to mutating; only an explicit
        // `readOnlyHint` annotation makes them read-only (§3.31).
        if self.definition.annotations.read_only_hint {
            SideEffects::ReadOnly
        } else {
            SideEffects::Mutating
        }
    }

    fn version(&self) -> &str {
        &self.server_version
    }

    fn validate_args(&self, args: &Value) -> std::result::Result<(), String> {
        if let Some(error) = &self.schema_error {
            return Err(format!("invalid MCP input schema: {error}"));
        }
        let Some(validator) = &self.validator else {
            return Ok(());
        };
        if let Some(error) = validator.iter_errors(args).next() {
            return Err(format!("{}: {}", error.instance_path, error));
        }
        Ok(())
    }

    async fn execute(&self, args: Value, ctx: &ToolContext) -> Result<ToolOutput> {
        let result = self
            .client
            .call_tool_with_context(&self.definition.name, args, ctx)
            .await
            .map_err(|e: McpError| tools::ToolError::message(format!("{}: {e}", self.name)))?;
        let mut parts = Vec::new();
        for block in &result.content {
            match block.kind.as_str() {
                "text" => parts.push(block.text.clone().unwrap_or_default()),
                "image" => parts.push(format!(
                    "[image: {}]",
                    block.mime_type.as_deref().unwrap_or("")
                )),
                "resource" => {
                    if let Some(resource) = &block.resource {
                        if let Some(text) = &resource.text {
                            parts.push(text.clone());
                        } else {
                            parts.push(format!("[resource: {}]", resource.uri));
                        }
                    }
                }
                other => parts.push(format!("[unsupported content: {other}]")),
            }
        }
        let content = truncate_output(&parts.join("\n"), self.truncation);
        Ok(if result.is_error {
            ToolOutput::error(content)
        } else {
            ToolOutput::ok(content)
        })
    }
}
