//! Global declarative extensions (PLAN §3.4, Phase 10).
//!
//! Extensions live in `<global-dir>/extensions/<id>/extension.json`
//! and are declarative only: they contribute skills, context
//! files, and tool *definitions*. They never execute code —
//! executable tools live in the tools folder (ADR 0005).
//!
//! Enable/disable state persists in `<global-dir>/extensions.json`
//! and wins over the manifest's `enabled` default.

mod manifest;
mod state;

pub use manifest::{Contributions, Extension, ExtensionManifest, ExtensionReport, ExtensionTool};
pub use state::{load_state, save_state, set_enabled};

use std::path::Path;

/// Scan `<global_dir>/extensions/*/extension.json`, validate each
/// manifest, and return the enabled/disabled split. Invalid
/// manifests become warnings — discovery never fails (PLAN §3.4).
#[must_use]
pub fn discover(global_dir: &Path) -> ExtensionReport {
    let mut report = ExtensionReport::default();
    let root = global_dir.join("extensions");
    let Ok(entries) = std::fs::read_dir(&root) else {
        return report;
    };
    let mut dirs: Vec<_> = entries
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    let state = state::load_state(global_dir);
    for dir in dirs {
        let manifest_path = dir.join("extension.json");
        let Ok(text) = std::fs::read_to_string(&manifest_path) else {
            report.warnings.push(format!(
                "extension at {} has no extension.json",
                dir.display()
            ));
            continue;
        };
        let manifest: ExtensionManifest = match serde_json::from_str(&text) {
            Ok(manifest) => manifest,
            Err(err) => {
                report.warnings.push(format!(
                    "invalid manifest at {}: {err}",
                    manifest_path.display()
                ));
                continue;
            }
        };
        if let Some(reason) = manifest.validation_error() {
            report.warnings.push(format!(
                "invalid manifest at {}: {reason}",
                manifest_path.display()
            ));
            continue;
        }
        let enabled = state
            .enabled
            .get(&manifest.id)
            .copied()
            .unwrap_or(manifest.enabled);
        report.extensions.push(Extension {
            id: manifest.id.clone(),
            name: manifest.name,
            version: manifest.version,
            description: manifest.description,
            dir,
            enabled,
            contributes: manifest.contributes,
        });
    }
    report.extensions.sort_by(|a, b| a.id.cmp(&b.id));
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write_extension(global: &Path, id: &str, manifest: &str) {
        let dir = global.join("extensions").join(id);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("extension.json"), manifest).unwrap();
    }

    #[test]
    fn discover_loads_valid_manifest_with_defaults() {
        let root = tempfile::tempdir().unwrap();
        write_extension(
            root.path(),
            "demo",
            r#"{"id": "demo", "name": "Demo", "version": "1.0.0"}"#,
        );
        let report = discover(root.path());
        assert_eq!(report.warnings.len(), 0);
        assert_eq!(report.extensions.len(), 1);
        assert!(report.extensions[0].enabled);
    }

    #[test]
    fn discover_reports_invalid_manifests_and_missing_files() {
        let root = tempfile::tempdir().unwrap();
        write_extension(root.path(), "bad", r#"{"id": "", "name": "x"}"#);
        write_extension(root.path(), "broken", "{not json");
        fs::create_dir_all(root.path().join("extensions").join("empty")).unwrap();
        let report = discover(root.path());
        assert_eq!(report.extensions.len(), 0);
        assert_eq!(report.warnings.len(), 3);
    }

    #[test]
    fn enable_disable_persists_across_discovery() {
        let root = tempfile::tempdir().unwrap();
        write_extension(
            root.path(),
            "demo",
            r#"{"id": "demo", "name": "Demo", "version": "1.0.0"}"#,
        );
        assert!(discover(root.path()).extensions[0].enabled);
        set_enabled(root.path(), "demo", false).unwrap();
        let report = discover(root.path());
        assert!(!report.extensions[0].enabled);
        set_enabled(root.path(), "demo", true).unwrap();
        assert!(discover(root.path()).extensions[0].enabled);
    }

    #[test]
    fn contributions_surface_skills_context_and_tool_definitions() {
        let root = tempfile::tempdir().unwrap();
        write_extension(
            root.path(),
            "demo",
            r#"{
                "id": "demo", "name": "Demo", "version": "1.0.0",
                "contributes": {
                    "tools": [{"name": "ext_tool", "description": "declared", "side_effects": "read-only"}]
                }
            }"#,
        );
        let extension = &discover(root.path()).extensions[0];
        assert_eq!(extension.skill_roots().len(), 1);
        assert_eq!(extension.context_roots().len(), 1);
        assert_eq!(extension.tool_definitions().len(), 1);
        assert_eq!(extension.tool_definitions()[0].name, "ext_tool");
    }
}
