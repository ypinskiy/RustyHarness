use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Persisted enable/disable overrides (`<global-dir>/extensions.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionState {
    #[serde(default)]
    pub enabled: BTreeMap<String, bool>,
}

fn state_path(global_dir: &Path) -> std::path::PathBuf {
    global_dir.join("extensions.json")
}

/// Load persisted state; a missing or corrupt file yields defaults.
#[must_use]
pub fn load_state(global_dir: &Path) -> ExtensionState {
    std::fs::read_to_string(state_path(global_dir))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

/// Save state atomically (temp file + rename).
///
/// # Errors
///
/// Returns [`std::io::Error`] when the write fails.
pub fn save_state(global_dir: &Path, state: &ExtensionState) -> std::io::Result<()> {
    let path = state_path(global_dir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(state)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, text)?;
    std::fs::rename(&temp, path)
}

/// Persist an enable/disable override for one extension.
///
/// # Errors
///
/// Returns [`std::io::Error`] when the write fails.
pub fn set_enabled(global_dir: &Path, id: &str, enabled: bool) -> std::io::Result<()> {
    let mut state = load_state(global_dir);
    state.enabled.insert(id.to_string(), enabled);
    save_state(global_dir, &state)
}
