use serde::Serialize;

#[derive(Serialize)]
pub struct Health {
    pub ok: bool,
    pub message: String,
}

/// Spike command: proves the Rust -> JS invoke round-trip.
/// In Phase 1 this pattern becomes the real `health_check` command.
#[tauri::command]
fn greet(name: String) -> Health {
    Health {
        ok: true,
        message: format!("Hello, {name}! (from Rust via invoke)"),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![greet])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
