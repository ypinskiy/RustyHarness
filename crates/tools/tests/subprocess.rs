//! Subprocess executor tests: interpreter dispatch, stdin/stdout
//! protocol, env sanitization, timeout, and non-zero exits.
//! Fixture scripts are `.bat` on Windows and `.sh` on Unix.

use std::path::{Path, PathBuf};

use tools::{SideEffects, SubprocessTool, Tool, ToolContext, ToolError, ToolManifest};

fn script_name() -> &'static str {
    if cfg!(windows) { "tool.bat" } else { "tool.sh" }
}

fn make_tool(dir: &Path, id: &str, script: &str, timeout_seconds: u64) -> SubprocessTool {
    let folder = dir.join(id);
    std::fs::create_dir_all(&folder).unwrap();
    let script_path = folder.join(script_name());
    std::fs::write(&script_path, script).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let manifest = ToolManifest {
        id: id.to_string(),
        name: id.to_string(),
        version: "2.3.4".into(),
        description: "test tool".into(),
        executable: format!("./{}", script_name()),
        args_schema: serde_json::json!({
            "type": "object",
            "properties": { "text": { "type": "string" } },
            "required": ["text"]
        }),
        side_effects: SideEffects::ReadOnly,
        timeout_seconds,
        builtin: false,
        harness_file_bypass: false,
    };
    SubprocessTool::new(manifest, script_path)
}

fn ctx(workspace: &Path) -> ToolContext {
    ToolContext {
        workspace_root: workspace.to_path_buf(),
    }
}

#[cfg(windows)]
const JSON_SCRIPT: &str =
    "@echo off\r\necho {\"content\":\"hello from bat\",\"is_error\":false}\r\n";
#[cfg(not(windows))]
const JSON_SCRIPT: &str = "#!/bin/sh\necho '{\"content\":\"hello from sh\",\"is_error\":false}'\n";

#[cfg(windows)]
const PLAIN_SCRIPT: &str = "@echo off\r\necho plain hello\r\n";
#[cfg(not(windows))]
const PLAIN_SCRIPT: &str = "#!/bin/sh\necho plain hello\n";

#[cfg(windows)]
const FAIL_SCRIPT: &str = "@echo off\r\necho something went wrong 1>&2\r\nexit /b 3\r\n";
#[cfg(not(windows))]
const FAIL_SCRIPT: &str = "#!/bin/sh\necho something went wrong 1>&2\nexit 3\n";

#[cfg(windows)]
const SLEEP_SCRIPT: &str = "@echo off\r\nping -n 6 127.0.0.1 >nul\r\necho done\r\n";
#[cfg(not(windows))]
const SLEEP_SCRIPT: &str = "#!/bin/sh\nsleep 5\necho done\n";

#[cfg(windows)]
const ENV_SCRIPT: &str = "@echo off\r\necho %RUSTYHARNESS_WORKSPACE%\r\nif defined MY_SECRET (echo SECRET_LEAKED) else (echo NO_SECRET)\r\n";
#[cfg(not(windows))]
const ENV_SCRIPT: &str = "#!/bin/sh\necho \"$RUSTYHARNESS_WORKSPACE\"\nif [ -n \"$MY_SECRET\" ]; then echo SECRET_LEAKED; else echo NO_SECRET; fi\n";

#[tokio::test]
async fn json_output_is_parsed() {
    let dir = tempfile::tempdir().unwrap();
    let tool = make_tool(dir.path(), "echo-json", JSON_SCRIPT, 10);
    let out = tool
        .execute(serde_json::json!({"text": "x"}), &ctx(dir.path()))
        .await
        .unwrap();
    assert!(!out.is_error);
    assert!(out.content.contains("hello from"), "{}", out.content);
    assert_eq!(tool.version(), "2.3.4");
}

#[tokio::test]
async fn plain_text_output_is_success() {
    let dir = tempfile::tempdir().unwrap();
    let tool = make_tool(dir.path(), "plain", PLAIN_SCRIPT, 10);
    let out = tool
        .execute(serde_json::json!({"text": "x"}), &ctx(dir.path()))
        .await
        .unwrap();
    assert!(!out.is_error);
    assert!(out.content.contains("plain hello"), "{}", out.content);
}

#[tokio::test]
async fn non_zero_exit_becomes_error_result_not_crash() {
    let dir = tempfile::tempdir().unwrap();
    let tool = make_tool(dir.path(), "failer", FAIL_SCRIPT, 10);
    let out = tool
        .execute(serde_json::json!({"text": "x"}), &ctx(dir.path()))
        .await
        .unwrap();
    assert!(out.is_error);
    assert!(
        out.content.contains("something went wrong"),
        "{}",
        out.content
    );
}

#[tokio::test]
async fn timeout_kills_the_child() {
    let dir = tempfile::tempdir().unwrap();
    let tool = make_tool(dir.path(), "slow", SLEEP_SCRIPT, 1);
    let err = tool
        .execute(serde_json::json!({"text": "x"}), &ctx(dir.path()))
        .await
        .expect_err("1s timeout must fire");
    assert!(
        matches!(
            err,
            ToolError::Timeout {
                timeout_seconds: 1,
                ..
            }
        ),
        "{err}"
    );
}

#[tokio::test]
async fn environment_is_sanitized_and_workspace_injected() {
    // The test process's env must contain MY_SECRET for the
    // sanitization check to mean anything. Re-exec this test
    // binary with it set (workspace forbids unsafe `set_var`).
    if std::env::var_os("RUSTYHARNESS_PHASE35_REEXEC").is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["environment_is_sanitized_and_workspace_injected", "--exact"])
            .env("RUSTYHARNESS_PHASE35_REEXEC", "1")
            .env("MY_SECRET", "hunter2")
            .status()
            .expect("re-exec test binary");
        assert!(status.success(), "re-exec'd env test failed");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let tool = make_tool(dir.path(), "envcheck", ENV_SCRIPT, 10);
    let out = tool
        .execute(serde_json::json!({"text": "x"}), &ctx(dir.path()))
        .await
        .unwrap();
    assert!(!out.is_error, "{}", out.content);
    // The executor injects the workspace path (possibly in
    // verbatim or canonical form); assert on its final
    // component, which proves injection without depending on
    // path-prefix conventions.
    let expected = dir
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let first_line = out.content.lines().next().unwrap_or_default();
    assert!(
        first_line.ends_with(&expected),
        "expected first line to end with {expected}: {}",
        out.content
    );
    assert!(
        out.content.contains("NO_SECRET"),
        "parent env must not leak: {}",
        out.content
    );
    assert!(!out.content.contains("SECRET_LEAKED"));
}

#[tokio::test]
async fn invalid_args_are_rejected_before_execution() {
    let dir = tempfile::tempdir().unwrap();
    let tool = make_tool(dir.path(), "guarded", JSON_SCRIPT, 10);
    let err = tool
        .validate_args(&serde_json::json!({"text": 42}))
        .unwrap_err();
    assert!(err.contains("text"), "{err}");
    assert!(
        tool.validate_args(&serde_json::json!({"text": "fine"}))
            .is_ok()
    );
}

#[tokio::test]
async fn default_side_effects_is_mutating() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("defaulted");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("tool.json"), r#"{"id":"defaulted","name":"defaulted","version":"1.0.0","description":"d","executable":"./x","args_schema":{"type":"object"}}"#).unwrap();
    std::fs::write(folder.join("x"), b"stub").unwrap();
    let report = tools::discover(dir.path());
    assert_eq!(report.loaded.len(), 1);
    assert_eq!(
        report.loaded[0].manifest.side_effects,
        SideEffects::Mutating
    );
    assert_eq!(report.loaded[0].manifest.timeout_seconds, 60);
}

#[test]
fn path_buf_sanity() {
    let _ = PathBuf::from("x");
}
