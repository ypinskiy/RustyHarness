//! Seeding of built-in tool folders into `<global-dir>/tools/`
//! (PLAN §4.9). Idempotent via `.seeded.json`: existing folders
//! are never overwritten, updates add only ids not yet recorded,
//! and deleting a folder never triggers a re-seed — restoring is
//! an explicit [`restore_builtin`] action.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::ToolError;

const SEEDED_FILE: &str = ".seeded.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct SeededRecord {
    pub seeded_version: String,
    #[serde(default)]
    pub ids: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SeedReport {
    pub added: Vec<String>,
    pub skipped: Vec<String>,
}

fn seeded_path(tools_dir: &Path) -> PathBuf {
    tools_dir.join(SEEDED_FILE)
}

fn read_record(tools_dir: &Path) -> SeededRecord {
    std::fs::read_to_string(seeded_path(tools_dir))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

fn write_record(tools_dir: &Path, record: &SeededRecord) -> std::result::Result<(), ToolError> {
    std::fs::create_dir_all(tools_dir)
        .map_err(|e| ToolError::io(format!("creating tools dir {}", tools_dir.display()), e))?;
    let tmp = seeded_path(tools_dir).with_extension("json.tmp");
    std::fs::write(
        &tmp,
        serde_json::to_string_pretty(record)
            .map_err(|e| ToolError::message(format!("serializing .seeded.json: {e}")))?,
    )
    .map_err(|e| ToolError::io("writing .seeded.json", e))?;
    std::fs::rename(&tmp, seeded_path(tools_dir))
        .map_err(|e| ToolError::io("installing .seeded.json", e))?;
    Ok(())
}

fn copy_dir(source: &Path, dest: &Path) -> std::result::Result<(), ToolError> {
    std::fs::create_dir_all(dest)
        .map_err(|e| ToolError::io(format!("creating {}", dest.display()), e))?;
    for entry in std::fs::read_dir(source)
        .map_err(|e| ToolError::io(format!("reading {}", source.display()), e))?
    {
        let entry = entry.map_err(|e| ToolError::io("reading directory entry", e))?;
        let from = entry.path();
        let to = dest.join(entry.file_name());
        if from.is_dir() {
            copy_dir(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)
                .map_err(|e| ToolError::io(format!("copying {}", from.display()), e))?;
        }
    }
    Ok(())
}

fn source_ids(source_dir: &Path) -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(source_dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join("tool.json").is_file())
        .filter_map(|p| p.file_name().and_then(|n| n.to_str().map(str::to_string)))
        .collect();
    ids.sort();
    ids
}

/// Seed `source_dir` folders into `tools_dir` that have not been
/// recorded yet. Never overwrites an existing folder. Returns
/// what was added vs skipped.
///
/// # Errors
///
/// Returns [`ToolError`] when a folder cannot be copied or the
/// `.seeded.json` record cannot be written.
pub fn seed_tools(
    source_dir: &Path,
    tools_dir: &Path,
    seeded_version: &str,
) -> std::result::Result<SeedReport, ToolError> {
    let mut record = read_record(tools_dir);
    let mut report = SeedReport::default();
    for id in source_ids(source_dir) {
        if record.ids.contains(&id) {
            report.skipped.push(id);
            continue;
        }
        let dest = tools_dir.join(&id);
        if dest.exists() {
            // User-managed copy: leave it alone, but record the id
            // so seeding does not keep trying.
            report.skipped.push(id.clone());
        } else {
            copy_dir(&source_dir.join(&id), &dest)?;
            report.added.push(id.clone());
        }
        record.ids.push(id);
    }
    record.seeded_version = seeded_version.to_string();
    record.ids.sort();
    write_record(tools_dir, &record)?;
    Ok(report)
}

/// Re-copy a single built-in folder.
///
/// # Errors
///
/// Returns [`ToolError`] when the folder already exists
/// (restoring must never overwrite user edits), when no such
/// built-in exists in the source, or when copying fails.
pub fn restore_builtin(
    source_dir: &Path,
    tools_dir: &Path,
    id: &str,
) -> std::result::Result<(), ToolError> {
    let dest = tools_dir.join(id);
    if dest.exists() {
        return Err(ToolError::message(format!(
            "cannot restore {id}: folder already exists"
        )));
    }
    let source = source_dir.join(id);
    if !source.join("tool.json").is_file() {
        return Err(ToolError::message(format!(
            "no built-in tool {id} in source directory"
        )));
    }
    copy_dir(&source, &dest)?;
    let mut record = read_record(tools_dir);
    if !record.ids.iter().any(|existing| existing == id) {
        record.ids.push(id.to_string());
    }
    write_record(tools_dir, &record)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn make_source(dir: &Path, ids: &[&str]) {
        for id in ids {
            let folder = dir.join(id);
            fs::create_dir_all(&folder).unwrap();
            fs::write(
                folder.join("tool.json"),
                format!(r#"{{"id":"{id}","name":"{id}","version":"1.0.0","description":"d","executable":"./{id}","args_schema":{{"type":"object"}}}}"#),
            )
            .unwrap();
            fs::write(folder.join(id), format!("binary for {id}")).unwrap();
        }
    }

    #[test]
    fn first_launch_seeds_everything() {
        let tmp = tempfile::TempDir::new().unwrap();
        let source = tmp.path().join("source");
        let tools = tmp.path().join("tools");
        make_source(&source, &["read", "write"]);
        let report = seed_tools(&source, &tools, "1.0.0").unwrap();
        assert_eq!(report.added, vec!["read", "write"]);
        assert!(tools.join("read/tool.json").is_file());
        assert!(tools.join(".seeded.json").is_file());
    }

    #[test]
    fn edited_folder_is_never_overwritten() {
        let tmp = tempfile::TempDir::new().unwrap();
        let source = tmp.path().join("source");
        let tools = tmp.path().join("tools");
        make_source(&source, &["read"]);
        seed_tools(&source, &tools, "1.0.0").unwrap();
        fs::write(tools.join("read/read"), "user-edited").unwrap();
        // New seeded version: still must not touch the edited folder.
        let report = seed_tools(&source, &tools, "2.0.0").unwrap();
        assert_eq!(report.added, Vec::<String>::new());
        assert_eq!(
            fs::read_to_string(tools.join("read/read")).unwrap(),
            "user-edited"
        );
    }

    #[test]
    fn update_adds_only_new_ids() {
        let tmp = tempfile::TempDir::new().unwrap();
        let source = tmp.path().join("source");
        let tools = tmp.path().join("tools");
        make_source(&source, &["read"]);
        seed_tools(&source, &tools, "1.0.0").unwrap();
        make_source(&source, &["read", "grep"]);
        let report = seed_tools(&source, &tools, "1.1.0").unwrap();
        assert_eq!(report.added, vec!["grep"]);
    }

    #[test]
    fn deleting_folder_does_not_reseed() {
        let tmp = tempfile::TempDir::new().unwrap();
        let source = tmp.path().join("source");
        let tools = tmp.path().join("tools");
        make_source(&source, &["read"]);
        seed_tools(&source, &tools, "1.0.0").unwrap();
        fs::remove_dir_all(tools.join("read")).unwrap();
        let report = seed_tools(&source, &tools, "1.0.0").unwrap();
        assert_eq!(report.added, Vec::<String>::new());
        assert!(!tools.join("read").exists());
    }

    #[test]
    fn restore_builtin_recopies_single_folder() {
        let tmp = tempfile::TempDir::new().unwrap();
        let source = tmp.path().join("source");
        let tools = tmp.path().join("tools");
        make_source(&source, &["read", "write"]);
        seed_tools(&source, &tools, "1.0.0").unwrap();
        fs::remove_dir_all(tools.join("write")).unwrap();
        restore_builtin(&source, &tools, "write").unwrap();
        assert!(tools.join("write/tool.json").is_file());
        assert!(
            restore_builtin(&source, &tools, "write").is_err(),
            "second restore must refuse"
        );
        assert!(restore_builtin(&source, &tools, "nope").is_err());
    }
}
