//! `shell` — run a command in the workspace cwd, capturing output.

use builtin_tools::{run, workspace_root};
use serde::Deserialize;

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
        let output = command
            .arg(&args.command)
            .current_dir(workspace_root())
            .output()
            .map_err(|e| format!("cannot run command: {e}"))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let mut content = stdout[..stdout.len().min(CAP)].to_string();
        if !stderr.trim().is_empty() {
            content.push_str("\n[stderr]\n");
            content.push_str(&stderr[..stderr.len().min(CAP)]);
        }
        if output.status.success() {
            Ok((content, false))
        } else {
            Ok((
                format!(
                    "exit code {}\n{content}",
                    output.status.code().unwrap_or(-1)
                ),
                true,
            ))
        }
    });
}
