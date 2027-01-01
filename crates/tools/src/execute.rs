//! Subprocess tool execution: spawn the manifest's executable
//! with the workspace as cwd, arguments as JSON on stdin, result
//! as JSON (or plain text) on stdout. See ADR 0008.

use std::io;
use std::path::PathBuf;
use std::time::Duration;
use tokio::task::JoinHandle;

use serde_json::Value;
use tokio::process::Command;

use crate::{
    ToolError, ToolManifest, ToolOutput, ToolRegistry,
    capture::{CapturedOutput, read_capped},
    manifest::SideEffects,
    tool::{Result, Tool, ToolContext},
    truncate::{TruncationConfig, truncate_output},
};

/// Environment variables inherited from the parent, beyond the
/// two harness-set variables. Provider API keys are never in
/// this list (PLAN §4.9 isolation).
const ENV_ALLOWLIST: &[&str] = &[
    "PATH",
    "HOME",
    "USERPROFILE",
    "SYSTEMROOT",
    "TEMP",
    "TMP",
    "LANG",
    "LC_ALL",
    "COMSPEC",
    "NUMBER_OF_PROCESSORS",
    "PROCESSOR_ARCHITECTURE",
];

/// A tool discovered from a folder, executed as a subprocess.
pub struct SubprocessTool {
    manifest: ToolManifest,
    executable_path: PathBuf,
    truncation: TruncationConfig,
}

impl SubprocessTool {
    #[must_use]
    pub fn new(manifest: ToolManifest, executable_path: PathBuf) -> Self {
        Self {
            manifest,
            executable_path,
            truncation: TruncationConfig::default(),
        }
    }

    #[must_use]
    pub fn with_truncation(mut self, truncation: TruncationConfig) -> Self {
        self.truncation = truncation;
        self
    }

    /// Build a registry from a [`crate::discovery::StartupReport`].
    #[must_use]
    pub fn registry_from_report(report: &crate::discovery::StartupReport) -> ToolRegistry {
        let mut registry = ToolRegistry::new();
        for loaded in &report.loaded {
            registry.register(std::sync::Arc::new(Self::new(
                loaded.manifest.clone(),
                loaded.executable_path.clone(),
            )));
        }
        registry
    }
}

fn command_for(executable: &std::path::Path) -> Command {
    let extension = executable
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "bat" | "cmd" => {
            let mut cmd = Command::new("cmd");
            cmd.arg("/C").arg(executable);
            cmd
        }
        "ps1" => {
            let mut cmd = Command::new("powershell");
            cmd.arg("-NoProfile")
                .arg("-ExecutionPolicy")
                .arg("Bypass")
                .arg("-File")
                .arg(executable);
            cmd
        }
        "py" => {
            let mut cmd = Command::new("python");
            cmd.arg(executable);
            cmd
        }
        "sh" => {
            let mut cmd = Command::new("sh");
            cmd.arg(executable);
            cmd
        }
        _ => Command::new(executable),
    }
}

/// # Errors
///
/// Returns an error when the capture task fails or the pipe cannot be read.
pub async fn finish_capture(
    task: Option<JoinHandle<io::Result<CapturedOutput>>>,
    stream: &str,
) -> Result<Vec<u8>> {
    let Some(task) = task else {
        return Ok(Vec::new());
    };
    match task.await {
        Ok(Ok(captured)) => Ok(captured.bytes),
        Ok(Err(source)) => Err(ToolError::io(format!("reading tool {stream}"), source)),
        Err(error) => Err(ToolError::message(format!(
            "tool {stream} capture failed: {error}"
        ))),
    }
}

#[async_trait::async_trait]
#[allow(clippy::too_many_lines)]
impl Tool for SubprocessTool {
    fn name(&self) -> &str {
        &self.manifest.name
    }

    fn description(&self) -> &str {
        &self.manifest.description
    }

    fn args_schema(&self) -> Value {
        self.manifest.args_schema.clone()
    }

    fn side_effects(&self) -> SideEffects {
        self.manifest.side_effects
    }

    fn version(&self) -> &str {
        &self.manifest.version
    }

    fn allows_harness_file_bypass(&self) -> bool {
        self.manifest.harness_file_bypass
    }

    fn validate_args(&self, args: &Value) -> std::result::Result<(), String> {
        let validator = jsonschema::validator_for(&self.manifest.args_schema)
            .map_err(|e| format!("invalid args_schema: {e}"))?;
        if let Some(error) = validator.iter_errors(args).next() {
            return Err(format!("{}: {}", error.instance_path, error));
        }
        Ok(())
    }

    async fn execute(&self, args: Value, ctx: &ToolContext) -> Result<ToolOutput> {
        let name = self.manifest.name.clone();
        let mut command = command_for(&self.executable_path);
        command
            .current_dir(&ctx.workspace_root)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .env_clear();
        for var in ENV_ALLOWLIST {
            if let Ok(value) = std::env::var(var) {
                command.env(var, value);
            }
        }
        command.env(
            "RUSTYHARNESS_WORKSPACE",
            std::fs::canonicalize(&ctx.workspace_root)
                .unwrap_or_else(|_| ctx.workspace_root.clone()),
        );
        command.env("RUSTYHARNESS_TOOL_ID", &self.manifest.id);

        let serialized_args = serde_json::to_string(&args)
            .map_err(|e| ToolError::message(format!("serializing tool args: {e}")))?;
        command.kill_on_drop(true);
        crate::process::configure_tokio(&mut command);
        let mut process_tree = crate::process::ProcessTreeGuard::new();
        let mut child = command.spawn().map_err(|source| ToolError::Spawn {
            name: name.clone(),
            source,
        })?;
        let process_id = child.id();
        process_tree.assign(process_id);
        if let Some(mut stdin) = child.stdin.take() {
            use tokio::io::AsyncWriteExt;
            if let Err(source) = stdin.write_all(serialized_args.as_bytes()).await {
                drop(stdin);
                let running = child.id().is_some();
                process_tree
                    .kill_tokio(&mut child, process_id, running)
                    .await;
                return Err(ToolError::io("writing tool arguments", source));
            }
            drop(stdin);
        }
        // Drain both pipes concurrently. The same deadline covers process
        // exit and pipe draining, so descendants cannot hold us open forever.
        let max_bytes = self.truncation.max_bytes;
        let stdout_task = child
            .stdout
            .take()
            .map(|handle| tokio::spawn(async move { read_capped(handle, max_bytes).await }));
        let stderr_task = child
            .stderr
            .take()
            .map(|handle| tokio::spawn(async move { read_capped(handle, max_bytes).await }));
        let stdout_abort = stdout_task
            .as_ref()
            .map(tokio::task::JoinHandle::abort_handle);
        let stderr_abort = stderr_task
            .as_ref()
            .map(tokio::task::JoinHandle::abort_handle);
        let deadline =
            tokio::time::Instant::now() + Duration::from_secs(self.manifest.timeout_seconds);
        let captured = tokio::time::timeout_at(deadline, async {
            let status = child
                .wait()
                .await
                .map_err(|source| ToolError::io("waiting for tool", source))?;
            let stdout = finish_capture(stdout_task, "stdout").await?;
            let stderr = finish_capture(stderr_task, "stderr").await?;
            Ok::<_, ToolError>((status, stdout, stderr))
        })
        .await;
        let (status, stdout_bytes, stderr_bytes) = if let Ok(result) = captured {
            result?
        } else {
            if let Some(handle) = stdout_abort {
                handle.abort();
            }
            if let Some(handle) = stderr_abort {
                handle.abort();
            }
            drop(child.stdin.take());
            drop(child.stdout.take());
            drop(child.stderr.take());
            let running = child.id().is_some();
            process_tree
                .kill_tokio(&mut child, process_id, running)
                .await;
            return Err(ToolError::Timeout {
                name,
                timeout_seconds: self.manifest.timeout_seconds,
            });
        };
        let stdout = String::from_utf8_lossy(&stdout_bytes).into_owned();
        let stderr = String::from_utf8_lossy(&stderr_bytes).into_owned();

        if !status.success() {
            let detail = if !stderr.trim().is_empty() {
                stderr.trim().to_string()
            } else if !stdout.trim().is_empty() {
                stdout.trim().to_string()
            } else {
                format!("exit code {}", status.code().unwrap_or(-1))
            };
            return Ok(ToolOutput::error(truncate_output(&detail, self.truncation)));
        }
        let trimmed = stdout.trim();
        if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
            match value.get("content").and_then(Value::as_str) {
                Some(content) => Ok(ToolOutput {
                    content: truncate_output(content, self.truncation),
                    is_error: value
                        .get("is_error")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    details: value.get("details").cloned(),
                }),
                None => Err(ToolError::BadOutput {
                    name,
                    detail: "JSON output without a string `content` field".to_string(),
                }),
            }
        } else {
            Ok(ToolOutput::ok(truncate_output(trimmed, self.truncation)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn manifest() -> ToolManifest {
        ToolManifest {
            id: "echo".into(),
            name: "echo".into(),
            version: "1.0.0".into(),
            description: "d".into(),
            executable: "./echo".into(),
            args_schema: json!({
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"]
            }),
            side_effects: SideEffects::ReadOnly,
            timeout_seconds: 10,
            builtin: false,
            harness_file_bypass: false,
        }
    }

    #[test]
    fn validate_args_names_failing_field() {
        let tool = SubprocessTool::new(manifest(), PathBuf::from("./echo"));
        let err = tool.validate_args(&json!({ "text": 42 })).unwrap_err();
        assert!(err.contains("text"), "{err}");
        assert!(tool.validate_args(&json!({ "text": "ok" })).is_ok());
        assert!(
            tool.validate_args(&json!({})).is_err(),
            "missing required text"
        );
    }

    #[test]
    fn defaults_match_manifest() {
        let tool = SubprocessTool::new(manifest(), PathBuf::from("./echo"));
        assert_eq!(tool.version(), "1.0.0");
        assert_eq!(tool.side_effects(), SideEffects::ReadOnly);
    }
}
