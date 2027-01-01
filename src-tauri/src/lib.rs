#![allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
//! Tauri shell: window, commands, and event plumbing.
//!
//! Phase 6 wires the backend: workspaces, sessions, tools
//! (seeded + discovered + MCP), providers, streaming runs via
//! `Channel`s, approvals/`ask_user` round-trips, and export.

mod commands;
mod run;
mod state;
mod tools;

use std::sync::Arc;

use harness_core::init_logging;
use store::GlobalPaths;
use tauri::Manager;

use crate::state::Backend;

/// Run the Tauri application (blocking).
///
/// # Panics
///
/// Panics if the Tauri application fails to start or exits with an
/// error (`.expect` on the run result).
#[cfg_attr(mobile, tauri::mobile_entry_point)]
#[allow(clippy::too_many_lines)]
pub fn run() {
    if let Ok(global) = GlobalPaths::resolve() {
        if let Err(err) = init_logging(global.root()) {
            eprintln!("rustyharness: failed to initialize logging: {err}");
        }
    } else {
        eprintln!("rustyharness: global data directory unavailable; logging disabled");
    }

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let backend =
                Arc::new(Backend::init().map_err(|e| -> Box<dyn std::error::Error> { e })?);
            let _ = themes::seed_bundled(&backend.global_dir);
            let global_dir = backend.global_dir.clone();
            let resource_dir = app.path().resource_dir().ok();
            let config_text = std::fs::read_to_string(global_dir.join("config.toml")).ok();
            let backend_for_tools = backend.clone();
            tauri::async_runtime::spawn(async move {
                let mut loaded = crate::tools::load(
                    &global_dir,
                    resource_dir.as_deref(),
                    config_text.as_deref(),
                )
                .await;
                loaded.truncation = crate::tools::truncation_config_from_cap(
                    backend_for_tools
                        .config
                        .lock()
                        .unwrap()
                        .general
                        .output_truncation_cap,
                );
                backend_for_tools
                    .mcp_health
                    .lock()
                    .unwrap()
                    .clone_from(&loaded.mcp_health);
                *backend_for_tools.tools.lock().unwrap() = loaded;
            });
            if let Some(last) = backend.workspaces.lock().unwrap().last_opened().cloned() {
                backend.restart_watcher(app.handle(), &last.path);
            }
            app.manage(backend);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::health_check,
            commands::list_workspaces,
            commands::add_workspace,
            commands::rename_workspace,
            commands::remove_workspace,
            commands::select_workspace,
            commands::list_sessions,
            commands::search_sessions,
            commands::import_session,
            commands::create_session,
            commands::load_session,
            commands::rename_session,
            commands::delete_session,
            commands::fork_session,
            commands::export_session,
            commands::send_message,
            commands::cancel_run,
            commands::enqueue_message,
            commands::dequeue_message,
            commands::steer_message,
            commands::answer_approval,
            commands::answer_ask_user,
            commands::list_providers,
            commands::save_provider,
            commands::delete_provider,
            commands::set_api_key,
            commands::list_models,
            commands::get_settings,
            commands::set_settings,
            commands::list_tools,
            commands::set_tool_enabled,
            commands::set_workspace_tool_policy,
            commands::restore_builtin_tool,
            commands::list_skills,
            commands::set_skill_enabled,
            commands::pick_folder,
            commands::list_files,
            commands::read_attachment,
            commands::read_project_file,
            commands::fetch_models,
            commands::test_connection,
            commands::duplicate_provider,
            commands::set_compaction,
            commands::set_diagnostics,
            commands::save_model_override,
            commands::list_mcp_servers,
            commands::save_mcp_server,
            commands::delete_mcp_server,
            commands::set_mcp_enabled,
            commands::open_tools_folder,
            commands::compact_now,
            commands::compaction_status,
            commands::list_extensions,
            commands::set_extension_enabled,
            commands::resume_warnings,
            commands::list_themes,
            commands::list_tree,
            commands::git_status,
            commands::git_diff,
            commands::undo_last_turn,
            commands::count_tokens,
            commands::context_usage,
            commands::context_window,
        ])
        .build(tauri::generate_context!())
        .expect("error while building rustyharness");
    app.run(|app, event| {
        if matches!(event, tauri::RunEvent::Exit)
            && let Some(backend) = app.try_state::<Arc<Backend>>()
        {
            let backend = backend.inner().clone();
            tauri::async_runtime::block_on(backend.shutdown_mcp());
        }
    });
}
