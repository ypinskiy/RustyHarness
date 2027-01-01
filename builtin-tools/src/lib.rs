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

/// Maximum text file size read into memory by built-in file tools.
pub const MAX_TEXT_FILE_BYTES: u64 = 4 * 1024 * 1024;

/// Read a UTF-8 text file without allowing an unbounded allocation.
///
/// # Errors
///
/// Returns an I/O error when the file cannot be read, is not UTF-8, or
/// exceeds [`MAX_TEXT_FILE_BYTES`].
pub fn read_text_file(path: &Path) -> std::io::Result<String> {
    let metadata = std::fs::metadata(path)?;
    if metadata.len() > MAX_TEXT_FILE_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("file exceeds the {MAX_TEXT_FILE_BYTES} byte text limit"),
        ));
    }
    std::fs::read_to_string(path)
}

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

/// Read at most a bounded amount of a synchronous pipe while retaining
/// a rolling tail. This is used by the shell built-in, which has its own
/// child process beneath the harness executor.
///
/// # Errors
///
/// Returns an I/O error when the pipe cannot be read.
pub fn read_capped<R: Read>(mut reader: R, max_bytes: usize) -> std::io::Result<Vec<u8>> {
    let max_bytes = max_bytes.max(1);
    let keep = (max_bytes / 2).max(1);
    let mut full = Vec::new();
    let mut tail = Vec::new();
    let mut total = 0u64;
    let mut chunk = [0u8; 8192];
    loop {
        let read = reader.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(read as u64);
        if full.len() < max_bytes {
            let take = (max_bytes - full.len()).min(read);
            full.extend_from_slice(&chunk[..take]);
        }
        tail.extend_from_slice(&chunk[..read]);
        if tail.len() > keep {
            let excess = tail.len() - keep;
            tail.drain(..excess);
        }
    }
    if total <= max_bytes as u64 {
        return Ok(full);
    }
    let mut output = full[..keep.min(full.len())].to_vec();
    output.extend_from_slice(b"\n... [output truncated] ...\n");
    output.extend_from_slice(&tail);
    Ok(output)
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

    let lexical_candidate = workspace.join(&normalized);
    let root = match workspace.canonicalize() {
        Ok(root) => root,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // Synthetic roots are useful for pure path tests. Real
            // workspaces are checked component by component below.
            return Ok(lexical_candidate);
        }
        Err(error) => {
            return Err(format!(
                "cannot resolve workspace {}: {error}",
                workspace.display()
            ));
        }
    };

    // Walk every existing component. In particular, symlink_metadata
    // sees dangling symlinks even though canonicalize/read_dir would
    // report NotFound; canonicalizing each link rejects both dangling
    // links and links whose target leaves the workspace.
    let mut current = root.clone();
    let mut components = normalized.components().peekable();
    while let Some(component) = components.next() {
        let Component::Normal(part) = component else {
            continue;
        };
        current.push(part);
        match std::fs::symlink_metadata(&current) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    let target = current
                        .canonicalize()
                        .map_err(|e| format!("cannot resolve {}: {e}", current.display()))?;
                    if !target.starts_with(&root) {
                        return Err(format!("path escapes workspace: {relative}"));
                    }
                    current = target;
                } else if metadata.is_dir() {
                    // Continue through a real directory.
                } else if components.peek().is_some() {
                    return Err(format!("not a directory: {}", current.display()));
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                // All existing ancestors have been checked. Missing
                // descendants cannot redirect this operation by themselves.
                break;
            }
            Err(error) => {
                return Err(format!("cannot inspect {}: {error}", current.display()));
            }
        }
    }
    Ok(lexical_candidate)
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

    #[cfg(unix)]
    #[test]
    fn confine_rejects_symlink_escape() {
        let workspace = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.txt"), "secret").unwrap();
        std::os::unix::fs::symlink(outside.path(), workspace.path().join("link")).unwrap();
        assert!(confine(workspace.path(), "link/secret.txt").is_err());

        std::os::unix::fs::symlink(
            outside.path().join("missing-target"),
            workspace.path().join("dangling"),
        )
        .unwrap();
        assert!(confine(workspace.path(), "dangling/new.txt").is_err());
        assert!(confine(workspace.path(), "dangling").is_err());
    }
}
