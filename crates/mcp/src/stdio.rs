//! Stdio transport: spawn the server process, speak JSON-RPC
//! 2.0 line-delimited over stdin/stdout. A background reader
//! task dispatches responses to pending requests by id.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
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

use tools::ToolContext;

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
    process_id: Option<u32>,
    process_tree: tools::process::ProcessTreeGuard,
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
        let workspace = std::env::var_os("RUSTYHARNESS_WORKSPACE")
            .map(PathBuf::from)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        Self::connect_with_workspace(id, command, args, env, &workspace).await
    }

    /// Spawn a stdio server with a specific workspace as its cwd and
    /// `RUSTYHARNESS_WORKSPACE` environment variable.
    ///
    /// # Errors
    ///
    /// Returns [`McpError`] when the process cannot spawn or the handshake
    /// fails.
    ///
    /// # Panics
    ///
    /// Panics if the internal pending-request lock is poisoned.
    #[allow(clippy::too_many_lines)]
    pub async fn connect_with_workspace(
        id: &str,
        command: &str,
        args: &[String],
        env: &BTreeMap<String, String>,
        workspace_root: &Path,
    ) -> std::result::Result<Self, McpError> {
        let workspace = workspace_root
            .canonicalize()
            .unwrap_or_else(|_| workspace_root.to_path_buf());
        let mut cmd = command_for(Path::new(command));
        cmd.current_dir(&workspace);
        cmd.kill_on_drop(true);
        tools::process::configure_tokio(&mut cmd);
        let mut process_tree = tools::process::ProcessTreeGuard::new();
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
        cmd.env("RUSTYHARNESS_WORKSPACE", workspace);
        let mut child = cmd.spawn().map_err(|source| McpError::Spawn {
            name: id.to_string(),
            source,
        })?;
        let process_id = child.id();
        process_tree.assign(process_id);
        let Some(stdin) = child.stdin.take() else {
            let running = child.id().is_some();
            process_tree
                .kill_tokio(&mut child, process_id, running)
                .await;
            return Err(McpError::bad_response("stdio server stdin was not piped"));
        };
        let Some(stdout) = child.stdout.take() else {
            let running = child.id().is_some();
            process_tree
                .kill_tokio(&mut child, process_id, running)
                .await;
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
        let server_info = match handshake(id, &stdin, &pending, &next_id).await {
            Ok(info) => info,
            Err(error) => {
                let running = child.id().is_some();
                process_tree
                    .kill_tokio(&mut child, process_id, running)
                    .await;
                return Err(error);
            }
        };
        Ok(Self {
            id: id.to_string(),
            server_info,
            stdin,
            pending,
            next_id,
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            child: AsyncMutex::new(Some(child)),
            process_id,
            process_tree,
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
            let running = child.id().is_some();
            self.process_tree
                .kill_tokio(&mut child, self.process_id, running)
                .await;
        }
    }
}

/// A stdio MCP manager that keeps one server process per workspace.
/// This lets a single configured server honor each run's `ToolContext`
/// without changing the process cwd underneath an active call.
pub struct StdioClientManager {
    id: String,
    server_info: ServerInfo,
    command: String,
    args: Vec<String>,
    env: BTreeMap<String, String>,
    default_workspace: PathBuf,
    processes: AsyncMutex<HashMap<PathBuf, Arc<StdioClient>>>,
}

impl StdioClientManager {
    /// Connect a manager and its default workspace process.
    ///
    /// # Errors
    ///
    /// Returns [`McpError`] when the process cannot spawn or the handshake
    /// fails.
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
        let workspace = std::env::var_os("RUSTYHARNESS_WORKSPACE")
            .map(PathBuf::from)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let workspace = workspace.canonicalize().unwrap_or(workspace);
        let process = Arc::new(
            StdioClient::connect_with_workspace(id, command, args, env, &workspace).await?,
        );
        let server_info = process.server_info.clone();
        let mut processes = HashMap::new();
        processes.insert(workspace.clone(), process);
        Ok(Self {
            id: id.to_string(),
            server_info,
            command: command.to_string(),
            args: args.to_vec(),
            env: env.clone(),
            default_workspace: workspace,
            processes: AsyncMutex::new(processes),
        })
    }

    async fn default_process(&self) -> Arc<StdioClient> {
        self.processes
            .lock()
            .await
            .get(&self.default_workspace)
            .cloned()
            .expect("default MCP process is registered")
    }

    async fn process_for(
        &self,
        workspace: &Path,
    ) -> std::result::Result<Arc<StdioClient>, McpError> {
        let workspace = workspace
            .canonicalize()
            .unwrap_or_else(|_| workspace.to_path_buf());
        let mut processes = self.processes.lock().await;
        if let Some(process) = processes.get(&workspace) {
            return Ok(process.clone());
        }
        let process = Arc::new(
            StdioClient::connect_with_workspace(
                &self.id,
                &self.command,
                &self.args,
                &self.env,
                &workspace,
            )
            .await?,
        );
        processes.insert(workspace, process.clone());
        Ok(process)
    }
}

#[async_trait]
impl McpClient for StdioClientManager {
    fn server_info(&self) -> &ServerInfo {
        &self.server_info
    }

    async fn list_tools(&self) -> std::result::Result<Vec<ToolDefinition>, McpError> {
        self.default_process().await.list_tools().await
    }

    async fn call_tool(
        &self,
        name: &str,
        arguments: Value,
    ) -> std::result::Result<CallToolResult, McpError> {
        self.default_process()
            .await
            .call_tool(name, arguments)
            .await
    }

    async fn call_tool_with_context(
        &self,
        name: &str,
        arguments: Value,
        ctx: &ToolContext,
    ) -> std::result::Result<CallToolResult, McpError> {
        self.process_for(&ctx.workspace_root)
            .await?
            .call_tool(name, arguments)
            .await
    }

    async fn shutdown(&self) {
        let processes = {
            let mut guard = self.processes.lock().await;
            std::mem::take(&mut *guard)
                .into_values()
                .collect::<Vec<_>>()
        };
        for process in processes {
            process.shutdown().await;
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
