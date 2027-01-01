//! End-to-end tests for each seeded tool binary: stdin JSON in,
//! stdout JSON out, `RUSTYHARNESS_WORKSPACE` confinement.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn run(tool: &str, workspace: &Path, args: &serde_json::Value) -> serde_json::Value {
    let exe = std::env::var(format!("CARGO_BIN_EXE_{tool}")).expect("bin path");
    let mut child = Command::new(exe)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("RUSTYHARNESS_WORKSPACE", workspace)
        .spawn()
        .expect("spawn tool");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(serde_json::to_string(args).unwrap().as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "tool {tool} crashed: {output:?}");
    serde_json::from_slice(&output.stdout).expect("stdout must be JSON")
}

fn content(result: &serde_json::Value) -> &str {
    result["content"].as_str().unwrap()
}

#[test]
fn read_full_and_range() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.txt"), "one\ntwo\nthree\n").unwrap();
    assert_eq!(
        content(&run(
            "read",
            dir.path(),
            &serde_json::json!({"path": "a.txt"})
        )),
        "one\ntwo\nthree"
    );
    assert_eq!(
        content(&run(
            "read",
            dir.path(),
            &serde_json::json!({"path": "a.txt", "start_line": 2, "end_line": 2})
        )),
        "two"
    );
    let bad = run(
        "read",
        dir.path(),
        &serde_json::json!({"path": "../outside.txt"}),
    );
    assert_eq!(bad["is_error"], serde_json::json!(true));
}

#[test]
fn read_empty_file_returns_empty_content() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("empty.txt"), "").unwrap();
    let result = run(
        "read",
        dir.path(),
        &serde_json::json!({"path": "empty.txt"}),
    );
    assert_eq!(result["is_error"], serde_json::json!(false));
    assert_eq!(content(&result), "");
}

#[test]
fn list_dir_sorted_with_hidden_skipped() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("b.txt"), "").unwrap();
    std::fs::write(dir.path().join("a.txt"), "").unwrap();
    std::fs::write(dir.path().join(".hidden"), "").unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    assert_eq!(
        content(&run("list_dir", dir.path(), &serde_json::json!({}))),
        "a.txt\nb.txt\nsub/"
    );
}

#[test]
fn grep_finds_and_caps() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("x.txt"), "apple\nbanana\napple pie\n").unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    std::fs::write(dir.path().join("sub/y.txt"), "apple again\n").unwrap();
    let result = run("grep", dir.path(), &serde_json::json!({"pattern": "apple"}));
    let out = content(&result);
    assert!(out.contains("x.txt:1: apple"), "{out}");
    assert!(out.contains("sub/y.txt:1: apple again"), "{out}");
    let result = run(
        "grep",
        dir.path(),
        &serde_json::json!({"pattern": "apple", "max_results": 1}),
    );
    let capped = content(&result);
    assert!(capped.contains("capped at 1"), "{capped}");
    assert_eq!(
        run(
            "grep",
            dir.path(),
            &serde_json::json!({ "pattern": "[invalid" })
        )
        .get("is_error"),
        Some(&serde_json::json!(true))
    );
}

#[test]
fn glob_matches_inside_workspace() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("src/deep")).unwrap();
    std::fs::write(dir.path().join("src/main.rs"), "").unwrap();
    std::fs::write(dir.path().join("src/deep/util.rs"), "").unwrap();
    std::fs::write(dir.path().join("README.md"), "").unwrap();
    let result = run(
        "glob",
        dir.path(),
        &serde_json::json!({"pattern": "src/**/*.rs"}),
    );
    let out = content(&result);
    assert!(out.contains("src/main.rs"), "{out}");
    assert!(out.contains("src/deep/util.rs"), "{out}");
    assert!(!out.contains("README"));
    let traversal = run(
        "glob",
        dir.path(),
        &serde_json::json!({"pattern": "../outside/*.rs"}),
    );
    assert_eq!(traversal["is_error"], serde_json::json!(true));
}

#[cfg(unix)]
#[test]
fn glob_rejects_symlink_escape() {
    let dir = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("secret.rs"), "").unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("link")).unwrap();
    let result = run(
        "glob",
        dir.path(),
        &serde_json::json!({"pattern": "link/*.rs"}),
    );
    assert!(!content(&result).contains("secret.rs"));
}

#[test]
fn write_creates_parents_and_edit_requires_unique_match() {
    let dir = tempfile::tempdir().unwrap();
    run(
        "write",
        dir.path(),
        &serde_json::json!({"path": "deep/nested.txt", "content": "hello world"}),
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("deep/nested.txt")).unwrap(),
        "hello world"
    );

    let edited = run(
        "edit",
        dir.path(),
        &serde_json::json!({"path": "deep/nested.txt", "old_text": "world", "new_text": "there"}),
    );
    assert_eq!(edited["is_error"], serde_json::json!(false));
    assert_eq!(
        std::fs::read_to_string(dir.path().join("deep/nested.txt")).unwrap(),
        "hello there"
    );

    let missing = run(
        "edit",
        dir.path(),
        &serde_json::json!({"path": "deep/nested.txt", "old_text": "nope", "new_text": "x"}),
    );
    assert_eq!(missing["is_error"], serde_json::json!(true));

    std::fs::write(dir.path().join("dup.txt"), "aa aa").unwrap();
    let dup = run(
        "edit",
        dir.path(),
        &serde_json::json!({"path": "dup.txt", "old_text": "aa", "new_text": "bb"}),
    );
    assert_eq!(dup["is_error"], serde_json::json!(true));
    assert!(content(&dup).contains("unique"), "{}", content(&dup));
}

#[test]
#[cfg(unix)]
#[test]
fn grep_does_not_follow_directory_symlinks() {
    use std::os::unix::fs::symlink;

    let workspace = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(workspace.path().join("safe.txt"), "apple safe").unwrap();
    std::fs::write(outside.path().join("secret.txt"), "apple secret").unwrap();
    symlink(outside.path(), workspace.path().join("link")).unwrap();
    let result = run(
        "grep",
        workspace.path(),
        &serde_json::json!({"pattern": "apple"}),
    );
    let output = content(&result);
    assert!(output.contains("safe.txt"), "{output}");
    assert!(!output.contains("secret"), "{output}");
}

#[test]
fn shell_runs_in_workspace_and_reports_exit_codes() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("marker.txt"), "here").unwrap();
    let command = "echo hello";
    let out = run(
        "shell",
        dir.path(),
        &serde_json::json!({"command": command}),
    );
    assert_eq!(out["is_error"], serde_json::json!(false));
    assert!(content(&out).contains("hello"), "{}", content(&out));

    let failing = "exit 3";
    let out = run(
        "shell",
        dir.path(),
        &serde_json::json!({"command": failing}),
    );
    assert_eq!(out["is_error"], serde_json::json!(true));
    assert!(content(&out).contains("exit code 3"), "{}", content(&out));
}
