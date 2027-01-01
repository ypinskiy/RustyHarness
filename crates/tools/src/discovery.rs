//! Launch-time discovery of `<global-dir>/tools/*/`. Scanned
//! once at startup in sorted folder order; seeded and user-added
//! tools go through exactly the same code path. Invalid tools are
//! skipped with a recorded error — launch never fails (PLAN §4.9).

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use serde::Serialize;

use crate::manifest::ToolManifest;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscoveryErrorKind {
    ManifestMissing,
    ManifestParse(String),
    InvalidManifest(String),
    DuplicateId(String),
    DuplicateName(String),
    ExecutableMissing,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiscoveryError {
    pub folder: PathBuf,
    pub kind: DiscoveryErrorKind,
}

impl std::fmt::Display for DiscoveryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {:?}", self.folder.display(), self.kind)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LoadedTool {
    pub manifest: ToolManifest,
    pub folder: PathBuf,
    pub executable_path: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct StartupReport {
    pub loaded: Vec<LoadedTool>,
    pub errors: Vec<DiscoveryError>,
}

/// Scan `tools_dir` once. A missing directory is not an error
/// (fresh profile before seeding) — it yields an empty report.
#[must_use]
pub fn discover(tools_dir: &Path) -> StartupReport {
    let mut report = StartupReport::default();
    let Ok(entries) = std::fs::read_dir(tools_dir) else {
        return report;
    };
    let mut folders: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    folders.sort();

    let mut seen_ids: HashSet<String> = HashSet::new();
    let mut seen_names: HashSet<String> = HashSet::new();

    for folder in folders {
        let Some(folder_name) = folder
            .file_name()
            .and_then(|n| n.to_str().map(str::to_string))
        else {
            continue;
        };
        let manifest_path = folder.join("tool.json");
        if !manifest_path.is_file() {
            report.errors.push(DiscoveryError {
                folder,
                kind: DiscoveryErrorKind::ManifestMissing,
            });
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&manifest_path) else {
            report.errors.push(DiscoveryError {
                folder,
                kind: DiscoveryErrorKind::ManifestParse("cannot read tool.json".to_string()),
            });
            continue;
        };
        let manifest = match ToolManifest::parse(&text) {
            Ok(m) => m,
            Err(err) => {
                report.errors.push(DiscoveryError {
                    folder,
                    kind: DiscoveryErrorKind::ManifestParse(err.to_string()),
                });
                continue;
            }
        };
        if let Err(err) = manifest.validate(&folder_name) {
            report.errors.push(DiscoveryError {
                folder,
                kind: DiscoveryErrorKind::InvalidManifest(err.to_string()),
            });
            continue;
        }
        // No built-in priority: first in sorted order wins.
        if seen_ids.contains(&manifest.id) {
            report.errors.push(DiscoveryError {
                folder,
                kind: DiscoveryErrorKind::DuplicateId(manifest.id.clone()),
            });
            continue;
        }
        if seen_names.contains(&manifest.name) {
            report.errors.push(DiscoveryError {
                folder,
                kind: DiscoveryErrorKind::DuplicateName(manifest.name.clone()),
            });
            continue;
        }
        let executable_path = manifest.executable_path(&folder);
        if !executable_path.is_file() {
            report.errors.push(DiscoveryError {
                folder,
                kind: DiscoveryErrorKind::ExecutableMissing,
            });
            continue;
        }
        let confined_executable = match (
            folder.canonicalize().ok(),
            executable_path.canonicalize().ok(),
        ) {
            (Some(folder), Some(executable)) => executable.starts_with(folder),
            _ => false,
        };
        if !confined_executable {
            report.errors.push(DiscoveryError {
                folder,
                kind: DiscoveryErrorKind::InvalidManifest(
                    "executable resolves outside the tool folder".to_string(),
                ),
            });
            continue;
        }
        seen_ids.insert(manifest.id.clone());
        seen_names.insert(manifest.name.clone());
        report.loaded.push(LoadedTool {
            manifest,
            folder,
            executable_path,
        });
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write_tool(dir: &Path, id: &str, name: &str, executable: &str) {
        let folder = dir.join(id);
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("tool.json"),
            format!(
                r#"{{"id":"{id}","name":"{name}","version":"1.0.0","description":"d","executable":"{executable}","args_schema":{{"type":"object"}}}}"#
            ),
        )
        .unwrap();
        fs::write(folder.join(executable.trim_start_matches("./")), b"stub").unwrap();
    }

    #[test]
    fn loads_valid_tools_sorted() {
        let dir = tempfile::TempDir::new().unwrap();
        write_tool(dir.path(), "zeta", "zeta", "./zeta");
        write_tool(dir.path(), "alpha", "alpha", "./alpha");
        let report = discover(dir.path());
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        assert_eq!(report.loaded.len(), 2);
        assert_eq!(report.loaded[0].manifest.id, "alpha");
    }

    #[test]
    fn invalid_manifest_is_skipped_not_fatal() {
        let dir = tempfile::TempDir::new().unwrap();
        let bad = dir.path().join("bad");
        fs::create_dir_all(&bad).unwrap();
        fs::write(bad.join("tool.json"), "{not json").unwrap();
        write_tool(dir.path(), "good", "good", "./good");
        let report = discover(dir.path());
        assert_eq!(report.loaded.len(), 1);
        assert_eq!(report.errors.len(), 1);
    }

    #[test]
    fn duplicate_id_first_sorted_wins() {
        let dir = tempfile::TempDir::new().unwrap();
        // Two folders, same manifest id (second one invalid by the
        // id-matches-folder rule, so use duplicate *name* instead).
        write_tool(dir.path(), "a-tool", "shared", "./a-tool");
        write_tool(dir.path(), "b-tool", "shared", "./b-tool");
        let report = discover(dir.path());
        assert_eq!(report.loaded.len(), 1);
        assert_eq!(report.loaded[0].manifest.id, "a-tool");
        assert_eq!(report.errors.len(), 1);
        assert!(matches!(
            report.errors[0].kind,
            DiscoveryErrorKind::DuplicateName(_)
        ));
    }

    #[test]
    fn missing_executable_is_reported() {
        let dir = tempfile::TempDir::new().unwrap();
        let folder = dir.path().join("ghost");
        fs::create_dir_all(&folder).unwrap();
        fs::write(
            folder.join("tool.json"),
            r#"{"id":"ghost","name":"ghost","version":"1.0.0","description":"d","executable":"./ghost","args_schema":{"type":"object"}}"#,
        )
        .unwrap();
        let report = discover(dir.path());
        assert_eq!(report.loaded, Vec::new());
        assert!(matches!(
            report.errors[0].kind,
            DiscoveryErrorKind::ExecutableMissing
        ));
    }

    #[test]
    fn missing_tools_dir_is_empty_report() {
        let dir = tempfile::TempDir::new().unwrap();
        let report = discover(&dir.path().join("nope"));
        assert_eq!(report.loaded, Vec::new());
        assert_eq!(report.errors, Vec::new());
    }
}
