//! Per-skill enable/disable persistence. The set of disabled
//! skill names lives in `<global-dir>/disabled-skills.json`
//! (a JSON array). A missing or corrupt file means "nothing
//! disabled" — discovery must never fail on settings.

use std::{collections::HashSet, path::Path};

fn disabled_path(global_dir: &Path) -> std::path::PathBuf {
    global_dir.join("disabled-skills.json")
}

/// Load the disabled-skill set; empty when the file is absent
/// or unparsable.
#[must_use]
pub fn load_disabled(global_dir: &Path) -> HashSet<String> {
    std::fs::read_to_string(disabled_path(global_dir))
        .ok()
        .and_then(|text| serde_json::from_str::<HashSet<String>>(&text).ok())
        .unwrap_or_default()
}

/// Persist the disabled-skill set.
///
/// # Errors
///
/// Returns an I/O error when the file cannot be written.
pub fn save_disabled<S: std::hash::BuildHasher>(
    global_dir: &Path,
    disabled: &HashSet<String, S>,
) -> std::io::Result<()> {
    std::fs::create_dir_all(global_dir)?;
    let text = serde_json::to_string_pretty(disabled).map_err(std::io::Error::other)?;
    std::fs::write(disabled_path(global_dir), text)
}

/// Toggle one skill and persist. Returns the new disabled set.
///
/// # Errors
///
/// Returns an I/O error when the file cannot be written.
pub fn set_enabled(
    global_dir: &Path,
    name: &str,
    enabled: bool,
) -> std::io::Result<HashSet<String>> {
    let mut disabled = load_disabled(global_dir);
    if enabled {
        disabled.remove(name);
    } else {
        disabled.insert(name.to_string());
    }
    save_disabled(global_dir, &disabled)?;
    Ok(disabled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_missing_file_means_nothing_disabled() {
        let root = tempfile::tempdir().unwrap();
        assert!(load_disabled(root.path()).is_empty());
        let mut disabled = HashSet::new();
        disabled.insert("noisy".to_string());
        save_disabled(root.path(), &disabled).unwrap();
        assert_eq!(load_disabled(root.path()), disabled);
        set_enabled(root.path(), "noisy", true).unwrap();
        assert!(load_disabled(root.path()).is_empty());
    }

    #[test]
    fn corrupt_file_is_treated_as_empty() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("disabled-skills.json"), "{not json").unwrap();
        assert!(load_disabled(root.path()).is_empty());
    }
}
