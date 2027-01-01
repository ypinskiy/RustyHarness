//! Stdio transport: spawn the server process, speak JSON-RPC
//! 2.0 line-delimited over stdin/stdout. A background reader
//! task dispatches responses to pending requests by id.

use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, ChildStdin, Command},
    sync::{Mutex as AsyncMutex, oneshot},
};

use crate::{
    client::{DEFAULT_REQUEST_TIMEOUT, McpClient},
    error::McpError,
    jsonrpc::{self, Inbound, Request},
    types::{CallToolResult, InitializeResult, ServerInfo, ToolDefinition},
};

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<std::result::Result<Value, McpError>>>>>;

/// A connected stdio MCP server.
pub struct StdioClient {
    id: String,
    server_info: ServerInfo,
    stdin: AsyncMutex<ChildStdin>,
    pending: Pending,
    next_id: std::sync::atomic::AtomicU64,
    request_timeout: Duration,
    child: AsyncMutex<Option<Child>>,
}

impl StdioClient {
    /// Spawn the server and perform the `initialize` handshake.
    ///
    /// # Errors
    ///
    /// Returns [`McpError`] when the process cannot spawn or the
    /// handshake fails.
    ///
    /// # Panics
    ///
    /// Panics if the internal pending-request lock is poisoned.
    pub async fn connect(
        id: &str,
        command: &str,
        args: &[String],
        env: &BTreeMap<String, String>,
    ) -> std::result::Result<Self, McpError> {
        let mut cmd = command_for(Path::new(command));
        for arg in args {
            cmd.arg(arg);
        }
        cmd.stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .env_clear();
        // Minimal OS allowlist (like folder tools) + configured env.
        for var in [
            "PATH",
            "HOME",
            "USERPROFILE",
            "SYSTEMROOT",
            "TEMP",
            "TMP",
            "COMSPEC",
        ] {
            if let Ok(value) = std::env::var(var) {
                cmd.env(var, value);
            }
        }
        for (key, value) in env {
            cmd.env(key, value);
        }
        let mut child = cmd.spawn().map_err(|source| McpError::Spawn {
            name: id.to_string(),
            source,
        })?;
        let Some(stdin) = child.stdin.take() else {
            return Err(McpError::bad_response("stdio server stdin was not piped"));
        };
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill().await;
            return Err(McpError::bad_response("stdio server stdout was not piped"));
        };
        // Drain stderr so a chatty server cannot block on a full pipe.
        if let Some(mut stderr) = child.stderr.take() {
            tokio::spawn(async move {
                // Diagnostics are deliberately discarded; draining to a
                // sink prevents a chatty server from blocking on a full pipe
                // without retaining an unbounded buffer.
                let _ = tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await;
            });
        }
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        let reader_pending = Arc::clone(&pending);
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if line.trim().is_empty() {
                    continue;
                }
                match jsonrpc::parse_inbound(&line) {
                    Ok(Inbound::Result { id, result }) => {
                        if let Some(tx) = reader_pending.lock().unwrap().remove(&id) {
                            let _ = tx.send(Ok(result));
                        }
                    }
                    Ok(Inbound::Error { id, error }) => {
                        if let Some(tx) = reader_pending.lock().unwrap().remove(&id) {
                            let _ = tx.send(Err(error));
                        }
                    }
                    // Notifications and unparsable lines are ignored:
                    // servers may emit progress logs on stdout.
                    _ => {}
                }
            }
            for (_, tx) in reader_pending.lock().unwrap().drain() {
                let _ = tx.send(Err(McpError::Transport(
                    "stdio server closed stdout".to_string(),
                )));
            }
        });
        let stdin = AsyncMutex::new(stdin);
        let next_id = std::sync::atomic::AtomicU64::new(1);
        let server_info = handshake(id, &stdin, &pending, &next_id).await?;
        Ok(Self {
            id: id.to_string(),
            server_info,
            stdin,
            pending,
            next_id,
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            child: AsyncMutex::new(Some(child)),
        })
    }

    async fn request(
        &self,
        method: &str,
        params: Option<Value>,
    ) -> std::result::Result<Value, McpError> {
        do_request(
            &self.stdin,
            &self.pending,
            &self.next_id,
            &self.id,
            self.request_timeout,
            method,
            params,
        )
        .await
    }
}

/// `initialize` handshake + `notifications/initialized`, run
/// before the client is constructed so `server_info` is known.
async fn handshake(
    id: &str,
    stdin: &AsyncMutex<ChildStdin>,
    pending: &Pending,
    next_id: &std::sync::atomic::AtomicU64,
) -> std::result::Result<ServerInfo, McpError> {
    let result = do_request(
        stdin,
        pending,
        next_id,
        id,
        DEFAULT_REQUEST_TIMEOUT,
        "initialize",
        Some(jsonrpc::initialize_params(
            "rusty-harness",
            env!("CARGO_PKG_VERSION"),
        )),
    )
    .await?;
    let parsed: InitializeResult = serde_json::from_value(result)
        .map_err(|e| McpError::bad_response(format!("initialize result: {e}")))?;
    do_notify(stdin, "notifications/initialized", None).await?;
    Ok(parsed
        .server_info
        .unwrap_or_else(|| ServerInfo::fallback(id)))
}

async fn do_request(
    stdin: &AsyncMutex<ChildStdin>,
    pending: &Pending,
    next_id: &std::sync::atomic::AtomicU64,
    id: &str,
    timeout: Duration,
    method: &str,
    params: Option<Value>,
) -> std::result::Result<Value, McpError> {
    let request_id = next_id.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let (tx, rx) = oneshot::channel();
    pending.lock().unwrap().insert(request_id, tx);
    let line = serde_json::to_string(&Request::new(request_id, method, params))?;
    {
        let mut stdin = stdin.lock().await;
        let written: std::io::Result<()> = async {
            stdin.write_all(line.as_bytes()).await?;
            stdin.write_all(b"\n").await?;
            stdin.flush().await
        }
        .await;
        if let Err(source) = written {
            pending.lock().unwrap().remove(&request_id);
            return Err(McpError::io("writing JSON-RPC request", source));
        }
    }
    match tokio::time::timeout(timeout, rx).await {
        Ok(Ok(Ok(result))) => Ok(result),
        Ok(Ok(Err(error))) => Err(error),
        Ok(Err(_)) => Err(McpError::Transport(format!(
            "stdio server {id:?} dropped the pending request"
        ))),
        Err(_) => {
            pending.lock().unwrap().remove(&request_id);
            Err(McpError::Timeout {
                name: id.to_string(),
                timeout_seconds: timeout.as_secs(),
            })
        }
    }
}

async fn do_notify(
    stdin: &AsyncMutex<ChildStdin>,
    method: &str,
    params: Option<Value>,
) -> std::result::Result<(), McpError> {
    let line = serde_json::to_string(&jsonrpc::Notification::new(method, params))?;
    let mut stdin = stdin.lock().await;
    let written: std::io::Result<()> = async {
        stdin.write_all(line.as_bytes()).await?;
        stdin.write_all(b"\n").await?;
        stdin.flush().await
    }
    .await;
    written.map_err(|source| McpError::io("writing JSON-RPC notification", source))
}

#[async_trait]
impl McpClient for StdioClient {
    fn server_info(&self) -> &ServerInfo {
        &self.server_info
    }

    async fn list_tools(&self) -> std::result::Result<Vec<ToolDefinition>, McpError> {
        let result = self.request("tools/list", None).await?;
        let tools = result
            .get("tools")
            .and_then(Value::as_array)
            .ok_or_else(|| McpError::bad_response("tools/list result has no tools array"))?;
        tools
            .iter()
            .map(|value| {
                serde_json::from_value(value.clone())
                    .map_err(|e| McpError::bad_response(format!("tools/list entry: {e}")))
            })
            .collect()
    }

    async fn call_tool(
        &self,
        name: &str,
        arguments: Value,
    ) -> std::result::Result<CallToolResult, McpError> {
        let result = self
            .request(
                "tools/call",
                Some(json!({ "name": name, "arguments": arguments })),
            )
            .await?;
        serde_json::from_value(result)
            .map_err(|e| McpError::bad_response(format!("tools/call result: {e}")))
    }

    async fn shutdown(&self) {
        if let Some(mut child) = self.child.lock().await.take() {
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
    }
}

/// Interpreter dispatch for script servers, mirroring the
/// folder-tool rule (ADR 0008).
fn command_for(command: &Path) -> Command {
    let extension = command
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "bat" | "cmd" => {
            let mut cmd = Command::new("cmd");
            cmd.arg("/C").arg(command);
            cmd
        }
        "ps1" => {
            let mut cmd = Command::new("powershell");
            cmd.arg("-NoProfile")
                .arg("-ExecutionPolicy")
                .arg("Bypass")
                .arg("-File")
                .arg(command);
            cmd
        }
        "py" => {
            let mut cmd = Command::new("python");
            cmd.arg(command);
            cmd
        }
        "sh" => {
            let mut cmd = Command::new("sh");
            cmd.arg(command);
            cmd
        }
        _ => Command::new(command),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_dispatch_covers_script_extensions() {
        assert_eq!(
            command_for(Path::new("srv.bat"))
                .as_std()
                .get_program()
                .to_string_lossy(),
            "cmd"
        );
        assert_eq!(
            command_for(Path::new("srv.exe"))
                .as_std()
                .get_program()
                .to_string_lossy(),
            "srv.exe"
        );
    }
}
