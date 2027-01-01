//! Diagnostics runner (PLAN §3.27, ADR 0011): auto-detect a
//! check command, run it after mutating batches, and return
//! failures for injection into the agent's next request.
//! Passes are silent; timeouts count as failures.

use std::{path::Path, time::Duration};

use serde::Serialize;
use tokio::process::Command;

use crate::GitError;

/// Default diagnostics timeout (120s, ADR 0011).
pub const DEFAULT_TIMEOUT_SECONDS: u64 = 120;

/// A detected or overridden check command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckCommand {
    pub program: String,
    pub args: Vec<String>,
}

/// Detect the check command for a workspace (ADR 0011 table,
/// first match wins). `None` means no diagnostics (silent).
#[must_use]
pub fn detect(workspace: &Path) -> Option<CheckCommand> {
    let exists = |name: &str| workspace.join(name).exists();
    if exists("Cargo.toml") {
        return Some(CheckCommand {
            program: "cargo".into(),
            args: vec!["check".into(), "--message-format".into(), "short".into()],
        });
    }
    if exists("package.json") {
        let has_build = std::fs::read_to_string(workspace.join("package.json"))
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .and_then(|value| {
                value
                    .get("scripts")
                    .and_then(|scripts| scripts.get("build"))
                    .cloned()
            })
            .is_some();
        if has_build {
            return Some(CheckCommand {
                program: "npm".into(),
                args: vec!["run".into(), "build".into()],
            });
        }
        if exists("tsconfig.json") {
            return Some(CheckCommand {
                program: "npx".into(),
                args: vec!["tsc".into(), "--noEmit".into()],
            });
        }
        return None;
    }
    if exists("pyproject.toml") || exists("pytest.ini") || exists("setup.cfg") {
        return Some(CheckCommand {
            program: "python".into(),
            args: vec!["-m".into(), "pytest".into(), "-q".into()],
        });
    }
    if exists("go.mod") {
        return Some(CheckCommand {
            program: "go".into(),
            args: vec!["vet".into(), "./...".into()],
        });
    }
    if exists("pom.xml") {
        return Some(CheckCommand {
            program: "mvn".into(),
            args: vec!["-q".into(), "compile".into()],
        });
    }
    if workspace.join("build.gradle").exists() || workspace.join("build.gradle.kts").exists() {
        return Some(CheckCommand {
            program: "./gradlew".into(),
            args: vec!["compileJava".into(), "--quiet".into()],
        });
    }
    None
}

/// Result of one diagnostics run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiagnosticsResult {
    pub command: CheckCommand,
    pub exit_code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub duration_ms: u64,
}

impl DiagnosticsResult {
    #[must_use]
    pub fn passed(&self) -> bool {
        !self.timed_out && self.exit_code == Some(0)
    }

    /// Failure text for injection into the model's next
    /// request (PLAN §3.27): command, exit code, output,
    /// head-and-tail truncated per §3.25. `None` on pass.
    #[must_use]
    pub fn failure_text(&self) -> Option<String> {
        self.failure_text_with_warnings(false)
    }

    /// Return failure output, or warning output when explicitly enabled.
    #[must_use]
    pub fn failure_text_with_warnings(&self, include_warnings: bool) -> Option<String> {
        let combined = format!("{}{}", self.stdout, self.stderr);
        let has_warnings = combined
            .lines()
            .any(|line| line.to_lowercase().contains("warning"));
        if self.passed() && !(include_warnings && has_warnings) {
            return None;
        }
        let label = if self.passed() {
            "[Diagnostics warnings]"
        } else {
            "[Diagnostics failure]"
        };
        let mut text = format!(
            "{label} `{}` {} in {}ms\n",
            self.command.program,
            if self.timed_out {
                "timed out".to_string()
            } else {
                format!("exited with code {}", self.exit_code.unwrap_or(-1))
            },
            self.duration_ms
        );
        text.push_str(&self.command.args.join(" "));
        text.push('\n');
        if !combined.trim().is_empty() {
            text.push_str(&tools::truncate_output(
                &combined,
                tools::TruncationConfig::default(),
            ));
        }
        Some(text)
    }
}

/// Run a check command with the workspace as cwd, a sanitized
/// environment (OS allowlist only), and a timeout. A timeout
/// kills the process and counts as a failure.
///
/// # Errors
///
/// Returns [`GitError::Operation`] when the process cannot spawn.
pub async fn run(
    workspace: &Path,
    command: &CheckCommand,
    timeout_seconds: u64,
) -> Result<DiagnosticsResult, GitError> {
    let started = std::time::Instant::now();
    let mut cmd = Command::new(&command.program);
    cmd.args(&command.args).current_dir(workspace).env_clear();
    for var in [
        "PATH",
        "HOME",
        "USERPROFILE",
        "SYSTEMROOT",
        "TEMP",
        "TMP",
        "LANG",
        "COMSPEC",
    ] {
        if let Ok(value) = std::env::var(var) {
            cmd.env(var, value);
        }
    }
    cmd.kill_on_drop(true);
    tools::process::configure_tokio(&mut cmd);
    let mut process_tree = tools::process::ProcessTreeGuard::new();
    let mut child = cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|source| GitError::Operation(format!("spawning {}: {source}", command.program)))?;
    let process_id = child.id();
    process_tree.assign(process_id);
    let max_bytes = tools::TruncationConfig::default().max_bytes;
    let stdout_task = child
        .stdout
        .take()
        .map(|pipe| tokio::spawn(async move { tools::read_capped(pipe, max_bytes).await }));
    let stderr_task = child
        .stderr
        .take()
        .map(|pipe| tokio::spawn(async move { tools::read_capped(pipe, max_bytes).await }));
    let stdout_abort = stdout_task
        .as_ref()
        .map(tokio::task::JoinHandle::abort_handle);
    let stderr_abort = stderr_task
        .as_ref()
        .map(tokio::task::JoinHandle::abort_handle);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_seconds);
    let captured = tokio::time::timeout_at(deadline, async {
        let status = child
            .wait()
            .await
            .map_err(|source| GitError::Operation(format!("waiting for diagnostics: {source}")))?;
        let stdout = tools::execute::finish_capture(stdout_task, "stdout")
            .await
            .map_err(|error| GitError::Operation(error.to_string()))?;
        let stderr = tools::execute::finish_capture(stderr_task, "stderr")
            .await
            .map_err(|error| GitError::Operation(error.to_string()))?;
        Ok::<_, GitError>((status, stdout, stderr))
    })
    .await;
    let (status, stdout, stderr, timed_out) = if let Ok(result) = captured {
        let (status, stdout, stderr) = result?;
        (Some(status), stdout, stderr, false)
    } else {
        if let Some(handle) = stdout_abort {
            handle.abort();
        }
        if let Some(handle) = stderr_abort {
            handle.abort();
        }
        drop(child.stdout.take());
        drop(child.stderr.take());
        let running = child.id().is_some();
        process_tree
            .kill_tokio(&mut child, process_id, running)
            .await;
        (None, Vec::new(), Vec::new(), true)
    };
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    Ok(DiagnosticsResult {
        command: command.clone(),
        exit_code: status.and_then(|s| s.code()),
        stdout: String::from_utf8_lossy(&stdout).into_owned(),
        stderr: String::from_utf8_lossy(&stderr).into_owned(),
        timed_out,
        duration_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(dir: &Path, name: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(name), "{}").unwrap();
    }

    #[test]
    fn detection_follows_the_adr_table() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(detect(root.path()), None);
        touch(root.path(), "Cargo.toml");
        assert_eq!(detect(root.path()).unwrap().program, "cargo");
    }

    #[test]
    fn npm_build_preferred_over_tsc() {
        let root = tempfile::tempdir().unwrap();
        touch(root.path(), "package.json");
        std::fs::write(
            root.path().join("package.json"),
            r#"{"scripts": {"build": "vite build"}}"#,
        )
        .unwrap();
        touch(root.path(), "tsconfig.json");
        let detected = detect(root.path()).unwrap();
        assert_eq!(detected.program, "npm");
    }

    #[test]
    fn pytest_and_go_detection() {
        let root = tempfile::tempdir().unwrap();
        touch(root.path(), "pyproject.toml");
        assert_eq!(detect(root.path()).unwrap().program, "python");
        let root2 = tempfile::tempdir().unwrap();
        touch(root2.path(), "go.mod");
        assert_eq!(detect(root2.path()).unwrap().program, "go");
    }

    #[tokio::test]
    async fn run_captures_failure_and_timeout() {
        let root = tempfile::tempdir().unwrap();
        #[cfg(windows)]
        let failing = CheckCommand {
            program: "cmd".into(),
            args: vec!["/C".into(), "exit 3".into()],
        };
        #[cfg(not(windows))]
        let failing = CheckCommand {
            program: "sh".into(),
            args: vec!["-c".into(), "exit 3".into()],
        };
        let result = run(root.path(), &failing, 10).await.unwrap();
        assert_eq!(result.exit_code, Some(3));
        assert!(!result.passed());
        assert!(
            result
                .failure_text()
                .unwrap()
                .contains("exited with code 3")
        );

        #[cfg(windows)]
        let slow = CheckCommand {
            program: "cmd".into(),
            args: vec!["/C".into(), "ping -n 10 127.0.0.1 >nul".into()],
        };
        #[cfg(not(windows))]
        let slow = CheckCommand {
            program: "sh".into(),
            args: vec!["-c".into(), "sleep 5".into()],
        };
        let result = run(root.path(), &slow, 1).await.unwrap();
        assert!(result.timed_out);
        assert!(!result.passed());
    }
}
