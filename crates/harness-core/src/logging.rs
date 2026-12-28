//! Structured logging via `tracing`, with a file subscriber under
//! `<global-dir>/logs/`. Call [`init_logging`] once at startup,
//! before any other subsystem runs.
//!
//! The log file is `rustyharness.log`, appended to across runs.
//! `RUST_LOG` (tracing env-filter syntax) controls verbosity and
//! defaults to `info`. This is a Phase 1 foundation: Phase 6 adds
//! per-run correlation if needed.

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};

use crate::{HarnessError, Result};

pub const LOG_DIR_NAME: &str = "logs";
pub const LOG_FILE_NAME: &str = "rustyharness.log";

/// Resolve `<global_dir>/logs/rusty-harness.log` (pure path math,
/// no I/O) so tests can assert layout without touching the disk.
#[must_use]
pub fn log_file_path(global_dir: &Path) -> PathBuf {
    global_dir.join(LOG_DIR_NAME).join(LOG_FILE_NAME)
}

/// Initialize the global `tracing` subscriber writing to
/// `<global_dir>/logs/rusty-harness.log`.
///
/// Creates `logs/` if needed.
///
/// # Errors
///
/// Returns a [`HarnessError::Io`] if `logs/` cannot be created or the
/// log file cannot be opened, and a [`HarnessError::Message`] if the
/// subscriber is already set (e.g. in tests).
pub fn init_logging(global_dir: &Path) -> Result<()> {
    let log_dir = global_dir.join(LOG_DIR_NAME);
    std::fs::create_dir_all(&log_dir).map_err(|source| {
        HarnessError::io(
            format!("creating log directory {}", log_dir.display()),
            source,
        )
    })?;

    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_file_path(global_dir))
        .map_err(|source| {
            HarnessError::io(
                format!("opening log file {}", log_file_path(global_dir).display()),
                source,
            )
        })?;

    let filter = std::env::var("RUST_LOG").unwrap_or_else(|_| "info".to_string());
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(file)
        .with_ansi(false)
        .try_init()
        .map_err(|e| HarnessError::message(format!("failed to initialize logging: {e}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_file_path_is_under_global_dir_logs() {
        let root = Path::new("data").join("RustyHarness");
        assert_eq!(
            log_file_path(&root),
            root.join("logs").join("rustyharness.log")
        );
    }

    #[test]
    fn init_logging_creates_logs_dir_and_file() {
        let tmp = tempfile::TempDir::new().expect("tempdir");
        let global = tmp.path().join("global");
        init_logging(&global).expect("first init");
        assert!(log_file_path(&global).exists());
        // Second init fails cleanly (subscriber already set), no panic.
        assert!(init_logging(&global).is_err());
    }
}
