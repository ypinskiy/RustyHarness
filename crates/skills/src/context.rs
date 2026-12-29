//! Context-file loading (PLAN §3.3): scan `context/` dirs for
//! `.md`/`.txt`, sorted by filename, global first then project,
//! project replacing global by filename. A configurable byte
//! budget applies; files that do not fit are reported as
//! overflow, never silently truncated.

use std::path::{Path, PathBuf};

/// Default total context budget (16 KiB).
pub const DEFAULT_CONTEXT_BUDGET_BYTES: usize = 16 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextSource {
    Global,
    Project,
    /// Contributed by a global extension (PLAN §3.4).
    Extension(String),
}

impl ContextSource {
    #[must_use]
    pub fn label(self) -> String {
        match self {
            ContextSource::Global => "global".to_string(),
            ContextSource::Project => "project".to_string(),
            ContextSource::Extension(id) => format!("extension:{id}"),
        }
    }
}

/// One context file slated for the system prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextFile {
    /// File name (the replacement key across sources).
    pub name: String,
    pub content: String,
    pub source: ContextSource,
}

/// Result of a context load: included files in injection
/// order, plus the names of files skipped for budget overflow.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ContextReport {
    pub files: Vec<ContextFile>,
    pub overflow: Vec<String>,
}

/// Load context files from `<global_dir>/context/` and
/// `<workspace>/.rustyharness/context/`. Read failures are
/// ignored (a vanished file should not break a turn); unreadable
/// entries are simply absent from the report.
#[must_use]
pub fn load_context(
    global_dir: &Path,
    workspace_root: &Path,
    budget_bytes: usize,
) -> ContextReport {
    load_context_with_extensions(global_dir, workspace_root, budget_bytes, &[])
}

/// Load context files, then scan enabled extension context
/// roots (lowest precedence: user/project files shadow
/// extension files of the same name).
#[must_use]
pub fn load_context_with_extensions(
    global_dir: &Path,
    workspace_root: &Path,
    budget_bytes: usize,
    extension_roots: &[(String, PathBuf)],
) -> ContextReport {
    let mut by_name: Vec<ContextFile> = Vec::new();
    let mut roots: Vec<(PathBuf, ContextSource)> = vec![
        (global_dir.join("context"), ContextSource::Global),
        (
            workspace_root.join(".rustyharness").join("context"),
            ContextSource::Project,
        ),
    ];
    for (id, dir) in extension_roots {
        roots.push((dir.clone(), ContextSource::Extension(id.clone())));
    }
    for (dir, source) in roots {
        for path in context_files(&dir) {
            let Ok(content) = std::fs::read_to_string(&path) else {
                continue;
            };
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_string();
            if let Some(existing) = by_name.iter_mut().find(|f| f.name == name) {
                *existing = ContextFile {
                    name,
                    content,
                    source: source.clone(),
                };
            } else {
                by_name.push(ContextFile {
                    name,
                    content,
                    source: source.clone(),
                });
            }
        }
    }
    // Preserve the global-then-project injection order: files
    // replaced by a project copy keep their original slot.
    let mut report = ContextReport::default();
    let mut used = 0;
    for file in by_name {
        if used + file.content.len() <= budget_bytes {
            used += file.content.len();
            report.files.push(file);
        } else {
            report.overflow.push(file.name);
        }
    }
    report
}

fn context_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext == "md" || ext == "txt")
        })
        .collect();
    files.sort();
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, file: &str, content: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(file), content).unwrap();
    }

    #[test]
    fn global_then_project_sorted_with_replacement() {
        let root = tempfile::tempdir().unwrap();
        let global = root.path().join("global");
        let ws = root.path().join("ws");
        write(&global.join("context"), "b.md", "global b");
        write(&global.join("context"), "a.md", "global a");
        write(
            &ws.join(".rustyharness").join("context"),
            "b.md",
            "project b",
        );
        write(
            &ws.join(".rustyharness").join("context"),
            "c.txt",
            "project c",
        );
        let report = load_context(global.as_path(), ws.as_path(), 10_000);
        let names: Vec<_> = report.files.iter().map(|f| f.name.clone()).collect();
        assert_eq!(names, vec!["a.md", "b.md", "c.txt"]);
        assert_eq!(report.files[1].content, "project b");
        assert_eq!(report.files[1].source, ContextSource::Project);
        assert_eq!(report.overflow, Vec::<String>::new());
    }

    #[test]
    fn budget_overflow_is_reported_not_truncated() {
        let root = tempfile::tempdir().unwrap();
        let global = root.path().join("global");
        let ws = root.path().join("ws");
        write(&global.join("context"), "a.md", &"x".repeat(10));
        write(&global.join("context"), "b.md", &"y".repeat(10));
        let report = load_context(global.as_path(), ws.as_path(), 12);
        assert_eq!(report.files.len(), 1);
        assert_eq!(report.overflow, vec!["b.md".to_string()]);
    }

    #[test]
    fn missing_dirs_are_empty() {
        let root = tempfile::tempdir().unwrap();
        let report = load_context(root.path(), root.path(), 100);
        assert_eq!(report, ContextReport::default());
    }
}
