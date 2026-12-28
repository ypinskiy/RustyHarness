//! Wire types for the initialize / tools surface (PLAN §3.31).
//! (PLAN §3.31): `initialize`, `tools/list`, `tools/call`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Protocol version offered during `initialize`. The server may
/// negotiate a different one; any returned value is accepted.
pub const PROTOCOL_VERSION: &str = "2024-11-05";

/// Identity reported by a server during `initialize`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerInfo {
    pub name: String,
    #[serde(default)]
    pub version: String,
}

impl ServerInfo {
    #[must_use]
    pub fn fallback(id: &str) -> Self {
        Self {
            name: id.to_string(),
            version: "0.0.0".to_string(),
        }
    }
}

/// Raw `initialize` result; only `serverInfo` is consumed.
#[derive(Debug, Deserialize)]
pub struct InitializeResult {
    #[serde(rename = "serverInfo", default)]
    pub server_info: Option<ServerInfo>,
}

/// Tool hints from the MCP `annotations` object.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolAnnotations {
    #[serde(default, rename = "readOnlyHint")]
    pub read_only_hint: bool,
    #[serde(default, rename = "destructiveHint")]
    pub destructive_hint: bool,
}

/// One entry from `tools/list`.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolDefinition {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
    pub annotations: ToolAnnotations,
}

impl<'de> Deserialize<'de> for ToolDefinition {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        struct Raw {
            name: String,
            #[serde(default)]
            description: String,
            #[serde(default = "default_input_schema", rename = "inputSchema")]
            input_schema: Value,
            #[serde(default)]
            annotations: ToolAnnotations,
        }
        let raw = Raw::deserialize(deserializer)?;
        Ok(Self {
            name: raw.name,
            description: raw.description,
            input_schema: raw.input_schema,
            annotations: raw.annotations,
        })
    }
}

fn default_input_schema() -> Value {
    serde_json::json!({ "type": "object" })
}

/// One content block from a `tools/call` result. Parsed loosely
/// by `type` so unknown block kinds degrade to a placeholder
/// instead of failing the whole call.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ContentBlock {
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub mime_type: Option<String>,
    #[serde(default)]
    pub resource: Option<ResourceContent>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ResourceContent {
    #[serde(default)]
    pub uri: String,
    #[serde(default)]
    pub text: Option<String>,
    #[serde(default)]
    pub mime_type: Option<String>,
}

/// Result of `tools/call`. `is_error` is set by the server when
/// the tool itself failed; the JSON-RPC layer still succeeded.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct CallToolResult {
    #[serde(default)]
    pub content: Vec<ContentBlock>,
    #[serde(default, rename = "isError")]
    pub is_error: bool,
}
