//! Tauri shell: window, commands, and event plumbing.
//!
//! Phase 1: one [`health_check`] command proving the backend is
//! alive, plus startup initialization of logging and global-path
//! resolution. Real commands (workspaces, sessions, send, …)
//! land in Phase 6.

use serde::Serialize;

use harness_core::init_logging;
use store::GlobalPaths;

/// Health-check payload returned to the frontend.
#[derive(Debug, Serialize)]
pub struct HealthCheck {
    pub ok: bool,
    /// Workspace crate version.
    pub version: &'static str,
    /// Resolved global data directory (ADR 0013), if resolvable.
    pub global_dir: Option<String>,
}

/// Prove the Rust backend is alive and initialized.
#[tauri::command]
fn health_check() -> HealthCheck {
    HealthCheck {
        ok: true,
        version: env!("CARGO_PKG_VERSION"),
        global_dir: GlobalPaths::resolve()
            .ok()
            .map(|p| p.root().display().to_string()),
    }
}

/// Run the Tauri application (blocking).
///
/// # Panics
///
/// Panics if the Tauri application fails to start or exits with an
/// error (`.expect` on the run result).
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    if let Ok(global) = GlobalPaths::resolve() {
        if let Err(err) = init_logging(global.root()) {
            eprintln!("rustyharness: failed to initialize logging: {err}");
        }
    } else {
        eprintln!("rustyharness: global data directory unavailable; logging disabled");
    }

    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![health_check])
        .run(tauri::generate_context!())
        .expect("error while running rustyharness");
}
