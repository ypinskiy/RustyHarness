//! Harness-managed project files (PLAN §3.17, ADR 0012):
//! `.rustyharness/TODO.md`, `SCRATCH.md`, `PROJECT.md` plus a
//! `.gitignore` listing exactly the three. Seeding never
//! overwrites; `PROJECT.md` starts from the workspace README
//! when one exists.

use std::path::{Component, Path, PathBuf};

pub const TODO_TEMPLATE: &str = "# TODO\n\n- [ ] \n";

pub const SCRATCH_TEMPLATE: &str =
    "# Scratch\n\nWorking notes for the agent. Findings worth keeping in context live here.\n";

pub const PROJECT_TEMPLATE: &str = "# Project\n\nOverview of this project. The agent updates this when scope or features change.\n";

/// The three harness-owned file names, in canonical order.
pub const HARNESS_FILES: [&str; 3] = ["TODO.md", "SCRATCH.md", "PROJECT.md"];

/// What seeding did: files created vs already present.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectSeedReport {
    pub created: Vec<String>,
    pub existing: Vec<String>,
}

/// Seed `.rustyharness/` files on first workspace open.
/// Never overwrites an existing file; `.gitignore` is written
/// (never overwritten) with exactly the three harness files.
/// Missing parent directories are created.
///
/// # Errors
///
/// Returns an I/O error when a file cannot be written.
pub fn seed_project_files(workspace_root: &Path) -> std::io::Result<ProjectSeedReport> {
    let dir = crate::paths::confined_path(workspace_root, Path::new(".rustyharness"), true)?;
    std::fs::create_dir_all(&dir)?;
    let mut report = ProjectSeedReport::default();
    for (name, template) in [
        ("TODO.md", TODO_TEMPLATE),
        ("SCRATCH.md", SCRATCH_TEMPLATE),
        ("PROJECT.md", PROJECT_TEMPLATE),
    ] {
        let path = crate::paths::confined_path(&dir, Path::new(name), true)?;
        if path.exists() {
            report.existing.push(name.to_string());
        } else {
            let content = if name == "PROJECT.md" {
                crate::paths::confined_path(workspace_root, Path::new("README.md"), false)
                    .ok()
                    .and_then(|path| std::fs::read_to_string(path).ok())
                    .unwrap_or_else(|| template.to_string())
            } else {
                template.to_string()
            };
            std::fs::write(&path, content)?;
            report.created.push(name.to_string());
        }
    }
    let gitignore = crate::paths::confined_path(&dir, Path::new(".gitignore"), true)?;
    if !gitignore.exists() {
        std::fs::write(&gitignore, HARNESS_FILES.join("\n") + "\n")?;
    }
    Ok(report)
}

/// Read `PROJECT.md` and `SCRATCH.md` for prompt injection.
/// Missing files yield `None` (seeding may not have run yet).
#[must_use]
pub fn read_project_files(workspace_root: &Path) -> (Option<String>, Option<String>) {
    let read = |name: &str| {
        crate::paths::confined_path(
            workspace_root,
            Path::new(".rustyharness").join(name).as_path(),
            false,
        )
        .ok()
        .and_then(|path| std::fs::read_to_string(path).ok())
    };
    (read("PROJECT.md"), read("SCRATCH.md"))
}

/// Whether a mutating tool call targets one of the three
/// harness-owned files, by resolved path (ADR 0012): the
/// call's `path` argument joined to the workspace, lexically
/// normalized, must land directly in `.rustyharness/` with a
/// harness-file name. Such calls bypass approval.
#[must_use]
pub fn is_harness_file(workspace_root: &Path, args: &serde_json::Value) -> bool {
    let Some(raw) = args.get("path").and_then(serde_json::Value::as_str) else {
        return false;
    };
    let joined = if Path::new(raw).is_absolute() {
        PathBuf::from(raw)
    } else {
        workspace_root.join(raw)
    };
    let normalized = normalize_lexical(&joined);
    let Some(file_name) = normalized.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if !HARNESS_FILES.contains(&file_name) {
        return false;
    }
    let lexical_match = normalized
        .parent()
        .and_then(|p| p.file_name())
        .is_some_and(|n| n == ".rustyharness")
        && normalized
            .parent()
            .and_then(|parent| parent.parent())
            .is_some_and(|grandparent| {
                normalize_lexical(grandparent) == normalize_lexical(workspace_root)
            });
    if !lexical_match {
        return false;
    }

    // Approval bypass is only safe for a real harness directory and a
    // real harness file, not a symlink to an arbitrary target.
    let Ok(workspace) = workspace_root.canonicalize() else {
        // Synthetic roots are useful for pure path tests. Real workspace
        // roots are canonicalized and checked below.
        return lexical_match;
    };
    let expected_harness = workspace.join(".rustyharness");
    let Ok(canonical_harness) = expected_harness.canonicalize() else {
        return false;
    };
    if canonical_harness != expected_harness {
        return false;
    }
    let canonical_target = match normalized.canonicalize() {
        Ok(path) => path,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let Some(parent) = normalized.parent() else {
                return false;
            };
            let Ok(parent) = parent.canonicalize() else {
                return false;
            };
            let Some(name) = normalized.file_name() else {
                return false;
            };
            parent.join(name)
        }
        Err(_) => return false,
    };
    canonical_target.parent() == Some(canonical_harness.as_path())
}

/// Lexically normalize a path (collapse `.` and `..` without
/// touching the filesystem, so not-yet-existing targets work).
#[must_use]
pub fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// One checkbox line from `TODO.md`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoItem {
    pub text: String,
    pub done: bool,
    /// 1-based line number in the file.
    pub line: usize,
}

/// Parse `- [ ]` / `- [x]` / `- [X]` checkbox lines from
/// `TODO.md`, in file order. Non-checkbox lines are ignored.
#[must_use]
pub fn parse_todos(text: &str) -> Vec<TodoItem> {
    text.lines()
        .enumerate()
        .filter_map(|(index, line)| {
            let trimmed = line.trim_start();
            let rest = trimmed.strip_prefix("- [")?;
            let mut chars = rest.chars();
            let mark = chars.next()?;
            let rest = chars.as_str();
            if !rest.starts_with(']') {
                return None;
            }
            Some(TodoItem {
                text: rest[1..].trim().to_string(),
                done: mark == 'x' || mark == 'X',
                line: index + 1,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_templates_and_gitignore_once() {
        let root = tempfile::tempdir().unwrap();
        let report = seed_project_files(root.path()).unwrap();
        assert_eq!(report.created, vec!["TODO.md", "SCRATCH.md", "PROJECT.md"]);
        assert_eq!(
            std::fs::read_to_string(root.path().join(".rustyharness/.gitignore")).unwrap(),
            "TODO.md\nSCRATCH.md\nPROJECT.md\n"
        );
        // Second run: nothing created, user edits survive.
        std::fs::write(root.path().join(".rustyharness/TODO.md"), "- [x] custom\n").unwrap();
        let report = seed_project_files(root.path()).unwrap();
        assert_eq!(report.created, Vec::<String>::new());
        assert_eq!(
            std::fs::read_to_string(root.path().join(".rustyharness/TODO.md")).unwrap(),
            "- [x] custom\n"
        );
    }

    #[test]
    fn project_file_seeds_from_readme() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(
            root.path().join("README.md"),
            "# My Project\n\nDescription.\n",
        )
        .unwrap();
        seed_project_files(root.path()).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.path().join(".rustyharness/PROJECT.md")).unwrap(),
            "# My Project\n\nDescription.\n"
        );
    }

    #[test]
    fn malformed_checkbox_lines_are_ignored_without_panicking() {
        let items = parse_todos("- [\n- [💡] unicode mark\n- [x] valid\n");
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].text, "unicode mark");
        assert!(!items[0].done);
        assert!(items[1].done);
    }

    #[test]
    fn parses_checkboxes() {
        let items = parse_todos(
            "# TODO\n\n- [ ] first task\n- [x] done task\n- [X] also done\nplain line\n- [ ]   spaced   \n",
        );
        assert_eq!(
            items,
            vec![
                TodoItem {
                    text: "first task".into(),
                    done: false,
                    line: 3
                },
                TodoItem {
                    text: "done task".into(),
                    done: true,
                    line: 4
                },
                TodoItem {
                    text: "also done".into(),
                    done: true,
                    line: 5
                },
                TodoItem {
                    text: "spaced".into(),
                    done: false,
                    line: 7
                },
            ]
        );
    }

    #[test]
    fn harness_file_detection_is_by_resolved_path() {
        let root = Path::new("/ws");
        let args = |path: &str| serde_json::json!({ "path": path });
        assert!(is_harness_file(root, &args(".rustyharness/TODO.md")));
        assert!(is_harness_file(
            root,
            &args(".rustyharness/../.rustyharness/SCRATCH.md")
        ));
        assert!(is_harness_file(root, &args("/ws/.rustyharness/PROJECT.md")));
        assert!(!is_harness_file(root, &args("src/main.rs")));
        assert!(!is_harness_file(root, &args(".rustyharness/skills/foo.md")));
        assert!(!is_harness_file(root, &args(".rustyharness/OTHER.md")));
        assert!(!is_harness_file(root, &serde_json::json!({})));
    }

    #[cfg(unix)]
    #[test]
    fn project_files_reject_symlink_escape() {
        use std::os::unix::fs::symlink;

        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join(".rustyharness")).unwrap();
        std::fs::write(outside.path().join("SCRATCH.md"), "outside").unwrap();
        symlink(
            outside.path().join("SCRATCH.md"),
            root.path().join(".rustyharness/SCRATCH.md"),
        )
        .unwrap();
        assert_eq!(read_project_files(root.path()).1, None);

        let other = tempfile::tempdir().unwrap();
        symlink(outside.path(), other.path().join(".rustyharness")).unwrap();
        assert!(seed_project_files(other.path()).is_err());
        assert!(!outside.path().join("TODO.md").exists());
    }

    #[cfg(unix)]
    #[test]
    fn readme_symlink_cannot_seed_project_from_outside() {
        use std::os::unix::fs::symlink;

        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("README.md"), "outside secret").unwrap();
        symlink(
            outside.path().join("README.md"),
            root.path().join("README.md"),
        )
        .unwrap();
        seed_project_files(root.path()).unwrap();
        let project =
            std::fs::read_to_string(root.path().join(".rustyharness/PROJECT.md")).unwrap();
        assert!(!project.contains("outside secret"));
        assert!(project.contains("# Project"));
    }
}
