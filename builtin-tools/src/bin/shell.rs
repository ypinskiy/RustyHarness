//! `shell` — run a command in the workspace cwd, capturing output.

use builtin_tools::{read_capped, run, workspace_root};
use serde::Deserialize;

fn prefix_utf8(text: &str, max_bytes: usize) -> &str {
    if text.len() <= max_bytes {
        return text;
    }
    let mut end = max_bytes;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[derive(Deserialize)]
struct Args {
    command: String,
}

/// Each stream is capped so a runaway command cannot flood the
/// context window (the harness truncates further, §3.25).
const CAP: usize = 64 * 1024;

fn main() {
    run::<Args, _>(|args| {
        let mut command = if cfg!(windows) {
            let mut cmd = std::process::Command::new("cmd");
            cmd.arg("/C");
            cmd
        } else {
            let mut cmd = std::process::Command::new("sh");
            cmd.arg("-c");
            cmd
        };
        command
            .arg(&args.command)
            .current_dir(workspace_root())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped());
        // The harness executor starts this binary in a process group;
        // keep the command in that same group so a timeout kills both
        // the wrapper and its descendants. Do not create a new group here.
        let mut process_tree = tools::process::ProcessTreeGuard::new();
        let mut child = command
            .spawn()
            .map_err(|e| format!("cannot run command: {e}"))?;
        process_tree.assign(Some(child.id()));
        let stdout_pipe = child.stdout.take();
        let stderr_pipe = child.stderr.take();
        let stdout_thread = std::thread::spawn(move || match stdout_pipe {
            Some(pipe) => read_capped(pipe, CAP).map_err(|e| e.to_string()),
            None => Ok(Vec::new()),
        });
        let stderr_thread = std::thread::spawn(move || match stderr_pipe {
            Some(pipe) => read_capped(pipe, CAP).map_err(|e| e.to_string()),
            None => Ok(Vec::new()),
        });
        let status = match child.wait() {
            Ok(status) => status,
            Err(error) => {
                let running = child.try_wait().ok().flatten().is_none();
                process_tree.kill_std(&mut child, running);
                return Err(format!("cannot wait for command: {error}"));
            }
        };
        let stdout = stdout_thread
            .join()
            .map_err(|_| "stdout capture failed".to_string())??;
        let stderr = stderr_thread
            .join()
            .map_err(|_| "stderr capture failed".to_string())??;
        let stdout = String::from_utf8_lossy(&stdout);
        let stderr = String::from_utf8_lossy(&stderr);
        let mut content = prefix_utf8(&stdout, CAP).to_string();
        if !stderr.trim().is_empty() {
            content.push_str("\n[stderr]\n");
            content.push_str(prefix_utf8(&stderr, CAP));
        }
        if status.success() {
            Ok((content, false))
        } else {
            Ok((
                format!("exit code {}\n{content}", status.code().unwrap_or(-1)),
                true,
            ))
        }
    });
}
