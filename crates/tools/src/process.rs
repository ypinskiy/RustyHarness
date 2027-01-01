//! Process-tree setup and termination shared by tool, diagnostics,
//! and MCP subprocesses.
//!
//! Unix children are started in a new process group so a timeout can
//! signal the whole group, including background descendants. Windows
//! uses an isolated job object, with `taskkill /T /F` only as a fallback
//! when job assignment or termination is unavailable.

#[cfg(unix)]
use std::time::Duration;

use tokio::process::{Child as TokioChild, Command as TokioCommand};

/// Put a Tokio child in its own process group on Unix. On Windows the
/// tree-killing implementation below does not require a new group.
pub fn configure_tokio(command: &mut TokioCommand) {
    #[cfg(unix)]
    {
        command.process_group(0);
    }
    #[cfg(not(unix))]
    {
        let _ = command;
    }
}

/// Put a standard-library child in its own process group on Unix.
/// This is useful for synchronous wrappers that own a child directly.
pub fn configure_std(command: &mut std::process::Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(not(unix))]
    {
        let _ = command;
    }
}

/// Owns the platform process-tree guard for one spawned child.
/// Unix uses process groups; Windows assigns the child to a job object
/// and also retains a taskkill fallback for descendants created before
/// assignment completed.
pub struct ProcessTreeGuard {
    #[cfg(windows)]
    job: Option<win_process::JobObject>,
    #[cfg(windows)]
    pid: Option<u32>,
    #[cfg(windows)]
    assigned: bool,
}

impl ProcessTreeGuard {
    #[must_use]
    pub fn new() -> Self {
        Self {
            #[cfg(windows)]
            job: win_process::JobObject::new(),
            #[cfg(windows)]
            pid: None,
            #[cfg(windows)]
            assigned: false,
        }
    }

    /// Assign the direct child immediately after spawn. The PID is
    /// retained for the taskkill fallback and for exited-child cleanup.
    pub fn assign(&mut self, pid: Option<u32>) {
        #[cfg(windows)]
        {
            self.pid = pid;
            self.assigned = if let (Some(job), Some(pid)) = (&self.job, pid) {
                job.assign_pid(pid)
            } else {
                false
            };
        }
        #[cfg(not(windows))]
        {
            let _ = pid;
        }
    }

    /// Terminate the job and, as a fallback, the direct child's tree.
    /// `running` prevents a PID-based fallback after the direct child has
    /// already exited; the job handle remains valid for its descendants.
    pub fn terminate(&self, running: bool) {
        #[cfg(windows)]
        {
            let terminated = self
                .job
                .as_ref()
                .is_some_and(win_process::JobObject::terminate);
            if running
                && (!self.assigned || !terminated)
                && let Some(pid) = self.pid
            {
                kill_windows_tree(pid);
            }
        }
        #[cfg(not(windows))]
        {
            let _ = running;
        }
    }

    /// Terminate and reap a Tokio child using this guard's platform
    /// process-tree mechanism.
    pub async fn kill_tokio(&self, child: &mut TokioChild, pid: Option<u32>, running: bool) {
        #[cfg(windows)]
        {
            let _ = pid;
            self.terminate(running);
            let _ = child.kill().await;
            let _ = child.wait().await;
        }
        #[cfg(not(windows))]
        {
            let _ = running;
            terminate_tokio(child, pid).await;
        }
    }

    /// Synchronous counterpart to [`Self::kill_tokio`].
    pub fn kill_std(&self, child: &mut std::process::Child, running: bool) {
        #[cfg(windows)]
        {
            self.terminate(running);
            let _ = child.kill();
            let _ = child.wait();
        }
        #[cfg(not(windows))]
        {
            let _ = running;
            kill_std_tree(child);
        }
    }
}

impl Default for ProcessTreeGuard {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(unix)]
fn signal_group(pid: u32, signal: &str) {
    let _ = std::process::Command::new("kill")
        .arg(signal)
        .arg(format!("-{pid}"))
        .status();
}

#[cfg(windows)]
fn kill_windows_tree(pid: u32) {
    let pid = pid.to_string();
    let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
    let taskkill = std::path::Path::new(&system_root)
        .join("System32")
        .join("taskkill.exe");
    let _ = std::process::Command::new(taskkill)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .arg("/PID")
        .arg(pid)
        .arg("/T")
        .arg("/F")
        .status();
}

async fn terminate_tokio(child: &mut TokioChild, pid: Option<u32>) {
    if let Some(pid) = pid {
        #[cfg(unix)]
        {
            signal_group(pid, "-TERM");
            tokio::time::sleep(Duration::from_millis(25)).await;
            signal_group(pid, "-KILL");
        }
        #[cfg(windows)]
        {
            kill_windows_tree(pid);
        }
    }
    // Reap the direct child as well. These calls are best-effort because
    // the group signal may already have reaped it.
    let _ = child.kill().await;
    let _ = child.wait().await;
}

/// Terminate a Tokio child and all descendants in its process group or
/// Windows process tree, then reap the direct child.
pub async fn kill_tokio_tree(child: &mut TokioChild) {
    let pid = child.id();
    terminate_tokio(child, pid).await;
}

/// Terminate using a PID captured at spawn. This remains effective if
/// the direct child has already exited but descendants still hold pipes.
pub async fn kill_tokio_tree_with_id(child: &mut TokioChild, pid: Option<u32>) {
    terminate_tokio(child, pid).await;
}

/// Synchronous counterpart used by the built-in shell wrapper.
pub fn kill_std_tree(child: &mut std::process::Child) {
    let pid = child.id();
    #[cfg(unix)]
    {
        signal_group(pid, "-TERM");
        std::thread::sleep(Duration::from_millis(25));
        signal_group(pid, "-KILL");
    }
    #[cfg(windows)]
    {
        kill_windows_tree(pid);
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn saved_pid_kills_descendants_after_direct_child_exits() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("descendant-finished");
        let script = format!("(sleep 0.15; touch '{}') & exit 0", marker.display());
        let mut command = TokioCommand::new("sh");
        command.arg("-c").arg(script);
        command.stdout(std::process::Stdio::null());
        command.stderr(std::process::Stdio::null());
        configure_tokio(&mut command);
        let mut child = command.spawn().unwrap();
        let process_id = child.id();
        let _ = child.wait().await;
        kill_tokio_tree_with_id(&mut child, process_id).await;
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert!(!marker.exists(), "background descendant survived tree kill");
    }

    #[tokio::test]
    async fn timeout_tree_kill_reaches_background_descendants() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join("descendant-finished");
        let script = format!("(sleep 0.15; touch '{}') & wait", marker.display());
        let mut command = TokioCommand::new("sh");
        command.arg("-c").arg(script);
        command.stdout(std::process::Stdio::null());
        command.stderr(std::process::Stdio::null());
        configure_tokio(&mut command);
        let mut child = command.spawn().unwrap();
        tokio::time::sleep(Duration::from_millis(40)).await;
        kill_tokio_tree(&mut child).await;
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert!(!marker.exists(), "background descendant survived tree kill");
    }
}
