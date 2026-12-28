//! Minimal JSON-RPC 2.0 framing shared by both transports.

use serde::Serialize;
use serde_json::{Value, json};

use crate::error::McpError;

/// A JSON-RPC request with a numeric id.
#[derive(Debug, Serialize)]
pub struct Request {
    pub jsonrpc: &'static str,
    pub id: u64,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl Request {
    #[must_use]
    pub fn new(id: u64, method: impl Into<String>, params: Option<Value>) -> Self {
        Self {
            jsonrpc: "2.0",
            id,
            method: method.into(),
            params,
        }
    }
}

/// A JSON-RPC notification (no id; the peer must not reply).
#[derive(Debug, Serialize)]
pub struct Notification {
    pub jsonrpc: &'static str,
    pub method: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl Notification {
    #[must_use]
    pub fn new(method: impl Into<String>, params: Option<Value>) -> Self {
        Self {
            jsonrpc: "2.0",
            method: method.into(),
            params,
        }
    }
}

/// A parsed inbound message: either a response to one of our
/// requests or a notification from the server.
#[derive(Debug)]
pub enum Inbound {
    Result { id: u64, result: Value },
    Error { id: u64, error: McpError },
    Notification { method: String },
    Other,
}

/// Parse one JSON-RPC message (a line over stdio, or one `data:`
/// payload over Streamable HTTP). Anything that is not a response
/// to our request is reported as a notification / other so the
/// caller can ignore it instead of failing.
///
/// # Errors
///
/// Returns [`McpError::BadResponse`] when the line is not valid
/// JSON.
pub fn parse_inbound(line: &str) -> std::result::Result<Inbound, McpError> {
    let value: Value = serde_json::from_str(line)?;
    if value.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Ok(Inbound::Other);
    }
    if let Some(id) = value.get("id").and_then(Value::as_u64) {
        if let Some(result) = value.get("result") {
            return Ok(Inbound::Result {
                id,
                result: result.clone(),
            });
        }
        if let Some(error) = value.get("error") {
            return Ok(Inbound::Error {
                id,
                error: McpError::JsonRpc {
                    code: error.get("code").and_then(Value::as_i64).unwrap_or(-32603),
                    message: error
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown error")
                        .to_string(),
                    data: error.get("data").cloned(),
                },
            });
        }
        return Ok(Inbound::Other);
    }
    if let Some(method) = value.get("method").and_then(Value::as_str) {
        return Ok(Inbound::Notification {
            method: method.to_string(),
        });
    }
    Ok(Inbound::Other)
}

/// Build the `initialize` request params for the given client id.
#[must_use]
pub fn initialize_params(client_name: &str, client_version: &str) -> Value {
    json!({
        "protocolVersion": crate::types::PROTOCOL_VERSION,
        "capabilities": {},
        "clientInfo": { "name": client_name, "version": client_version },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_result_and_error() {
        match parse_inbound(r#"{"jsonrpc":"2.0","id":3,"result":{"ok":true}}"#).unwrap() {
            Inbound::Result { id, result } => {
                assert_eq!(id, 3);
                assert_eq!(result, json!({"ok": true}));
            }
            other => panic!("expected result, got {other:?}"),
        }
        match parse_inbound(
            r#"{"jsonrpc":"2.0","id":4,"error":{"code":-32602,"message":"bad params"}}"#,
        )
        .unwrap()
        {
            Inbound::Error { id, error } => {
                assert_eq!(id, 4);
                assert!(matches!(error, McpError::JsonRpc { code: -32602, .. }));
            }
            other => panic!("expected error, got {other:?}"),
        }
    }

    #[test]
    fn notifications_and_non_responses_are_not_errors() {
        assert!(matches!(
            parse_inbound(r#"{"jsonrpc":"2.0","method":"tools/list_changed"}"#).unwrap(),
            Inbound::Notification { method } if method == "tools/list_changed"
        ));
        assert!(parse_inbound("not json").is_err());
        assert!(matches!(
            parse_inbound(r#"{"jsonrpc":"2.0","id":9}"#).unwrap(),
            Inbound::Other
        ));
    }

    #[test]
    fn request_serializes_without_null_params() {
        let req = Request::new(1, "ping", None);
        assert_eq!(
            serde_json::to_string(&req).unwrap(),
            r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#
        );
    }
}
