//! MCP server transports (PLAN §5.6).

use serde::{Deserialize, Serialize};

/// How the harness reaches an MCP server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Transport {
    /// Local subprocess over stdin/stdout JSON-RPC (priority 1).
    Stdio,
    /// Streamable HTTP endpoint (priority 2).
    Http,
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
}
