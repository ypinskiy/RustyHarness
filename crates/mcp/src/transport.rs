//! MCP server transports and `config.toml` parsing (PLAN §5.6).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::McpError;

/// How the harness reaches an MCP server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Transport {
    /// Local subprocess over stdin/stdout JSON-RPC (priority 1).
    Stdio,
    /// Streamable HTTP endpoint (priority 2).
    Http,
}

/// One `[mcp.servers.<id>]` entry from `config.toml`.
///
/// Stdio servers use `command`/`args`/`env`; HTTP servers use
/// `url`/`headers`. `enabled` defaults to true so an entry that
/// omits it still connects (Settings → MCP toggles it off).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerConfig {
    pub transport: Transport,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_enabled() -> bool {
    true
}

impl ServerConfig {
    /// Human-readable target for diagnostics (command or URL).
    #[must_use]
    pub fn target(&self) -> &str {
        match self.transport {
            Transport::Stdio => self.command.as_deref().unwrap_or("(no command)"),
            Transport::Http => self.url.as_deref().unwrap_or("(no url)"),
        }
    }
}

/// Parse every `[mcp.servers.<id>]` table from `config.toml`
/// text. Missing sections yield an empty list; a malformed
/// entry is a configuration error (launch still proceeds with
/// no MCP servers — the caller decides how to surface it).
///
/// # Errors
///
/// Returns [`McpError::Config`] when the TOML is invalid or an
/// entry does not deserialize into a [`ServerConfig`].
pub fn parse_config(text: &str) -> std::result::Result<Vec<(String, ServerConfig)>, McpError> {
    let document: toml::Table =
        toml::from_str(text).map_err(|e| McpError::Config(format!("invalid TOML: {e}")))?;
    let Some(servers) = document
        .get("mcp")
        .and_then(toml::Value::as_table)
        .and_then(|m| m.get("servers"))
        .and_then(toml::Value::as_table)
    else {
        return Ok(Vec::new());
    };
    let mut configs = Vec::new();
    for (id, value) in servers {
        let config: ServerConfig = value
            .clone()
            .try_into()
            .map_err(|e| McpError::Config(format!("server {id:?}: {e}")))?;
        configs.push((id.clone(), config));
    }
    configs.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(configs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_round_trips() {
        assert_eq!(
            serde_json::from_str::<Transport>(r#""stdio""#).unwrap(),
            Transport::Stdio
        );
        assert_eq!(
            serde_json::to_string(&Transport::Http).unwrap(),
            r#""http""#
        );
    }

    #[test]
    fn parses_plan_example_config() {
        let text = r#"
            [mcp.servers.github]
            transport = "stdio"
            command = "npx"
            args = ["-y", "@modelcontextprotocol/server-github"]
            env = { TOKEN = "secret" }

            [mcp.servers.remote]
            transport = "http"
            url = "https://example.invalid/mcp"
            headers = { Authorization = "Bearer token" }
            enabled = false
        "#;
        let configs = parse_config(text).unwrap();
        assert_eq!(configs.len(), 2);
        let (id, github) = &configs[0];
        assert_eq!(id, "github");
        assert_eq!(github.transport, Transport::Stdio);
        assert_eq!(github.command.as_deref(), Some("npx"));
        assert!(github.enabled, "enabled defaults to true");
        let (id, remote) = &configs[1];
        assert_eq!(id, "remote");
        assert!(!remote.enabled);
        assert_eq!(remote.url.as_deref(), Some("https://example.invalid/mcp"));
    }

    #[test]
    fn missing_section_is_empty_and_bad_toml_is_config_error() {
        assert_eq!(parse_config("[providers]\n").unwrap(), Vec::new());
        assert!(matches!(
            parse_config("this is [not toml"),
            Err(McpError::Config(_))
        ));
        assert!(matches!(
            parse_config("[mcp.servers.x]\ntransport = \"carrier-pigeon\"\n"),
            Err(McpError::Config(_))
        ));
    }
}
