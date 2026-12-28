//! Shared helpers for seeded built-in tools.
//!
//! Protocol (ADR 0008): arguments arrive as a JSON object on
//! stdin; results go to stdout as JSON
//! `{ "content": "...", "is_error": false }`. Tools always exit
//! 0 and report logical failures via `is_error` — a non-zero
//! exit is reserved for harness-level failures (crashes), which
//! the executor turns into an error result anyway.
//!
//! Every tool confines itself to `RUSTYHARNESS_WORKSPACE` with
//! [`confine`]: absolute paths and `..` traversal are rejected.

use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

/// Read and parse the JSON argument object from stdin.
///
/// # Errors
///
/// Returns a message when stdin cannot be read or is not valid JSON.
pub fn read_args<T: for<'de> Deserialize<'de>>() -> Result<T, String> {
    let mut raw = String::new();
    std::io::stdin()
        .read_to_string(&mut raw)
        .map_err(|e| format!("reading stdin: {e}"))?;
    serde_json::from_str(&raw).map_err(|e| format!("invalid JSON arguments: {e}"))
}

/// Emit a result and exit 0.
pub fn emit(content: &str, is_error: bool) -> ! {
    println!(
        "{}",
        serde_json::json!({ "content": content, "is_error": is_error })
    );
    std::process::exit(0);
}

/// Convenience: run a handler that returns `(content, is_error)`.
pub fn run<T, F>(handler: F) -> !
where
    T: for<'de> Deserialize<'de>,
    F: FnOnce(T) -> Result<(String, bool), String>,
{
    match read_args::<T>() {
        Ok(args) => match handler(args) {
            Ok((content, is_error)) => emit(&content, is_error),
            Err(message) => emit(&message, true),
        },
        Err(message) => emit(&message, true),
    }
}

/// Workspace root from `RUSTYHARNESS_WORKSPACE` (fallback: cwd).
pub fn workspace_root() -> PathBuf {
    std::env::var("RUSTYHARNESS_WORKSPACE").map_or_else(
        |_| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        PathBuf::from,
    )
}

/// Resolve `relative` inside `workspace`, rejecting absolute
/// paths and any `..` component. The check is lexical (no
/// symlink resolution), matching the harness's documented
/// confinement model.
///
/// # Errors
///
/// Returns a message when the path is absolute or escapes the workspace.
pub fn confine(workspace: &Path, relative: &str) -> Result<PathBuf, String> {
    let path = Path::new(relative);
    if path.is_absolute() {
        return Err(format!("absolute paths are not allowed: {relative}"));
    }
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => normalized.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                return Err(format!("path escapes workspace: {relative}"));
            }
            Component::RootDir | Component::Prefix(_) => {
                return Err(format!("absolute paths are not allowed: {relative}"));
            }
        }
    }
    Ok(workspace.join(normalized))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn confine_accepts_relative_paths() {
        let ws = Path::new("/ws");
        assert_eq!(
            confine(ws, "src/main.rs").unwrap(),
            Path::new("/ws/src/main.rs")
        );
        assert_eq!(confine(ws, "./a.txt").unwrap(), Path::new("/ws/a.txt"));
    }

    #[test]
    fn confine_rejects_traversal_and_absolute() {
        let ws = Path::new("/ws");
        assert!(confine(ws, "../secret").is_err());
        assert!(confine(ws, "a/../../secret").is_err());
        #[cfg(windows)]
        assert!(confine(ws, r"C:\Windows\system32").is_err());
        #[cfg(not(windows))]
        assert!(confine(ws, "/etc/passwd").is_err());
    }
}
