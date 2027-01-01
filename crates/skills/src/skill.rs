//! Skill discovery and precedence (PLAN §3.2): scan global
//! then project folders, project overrides global by `name`,
//! missing `name` is skipped with a warning, disabled skills
//! are excluded from injection.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
};

use crate::frontmatter::{Activation, parse_skill};

/// Where a skill was found.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SkillSource {
    Global,
    Project,
    /// Contributed by a global extension (PLAN §3.4).
    Extension(String),
}

impl SkillSource {
    #[must_use]
    pub fn label(self) -> String {
        match self {
            SkillSource::Global => "global".to_string(),
            SkillSource::Project => "project".to_string(),
            SkillSource::Extension(id) => format!("extension:{id}"),
        }
    }
}

/// One discovered skill, ready for injection or `load_skill`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub triggers: Vec<String>,
    pub tags: Vec<String>,
    pub activation: Activation,
    pub body: String,
    pub source: SkillSource,
    pub path: PathBuf,
}

/// What discovery found: enabled skills in catalog order
/// (global sorted by filename, then project sorted by
/// filename, project winning name collisions), plus warnings
/// and the names of disabled skills.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SkillReport {
    pub skills: Vec<Skill>,
    pub warnings: Vec<String>,
    pub disabled: Vec<String>,
}

/// In-memory skill set from one discovery pass.
#[derive(Debug, Clone, Default)]
pub struct SkillRegistry {
    skills: HashMap<String, Skill>,
}

impl SkillRegistry {
    #[must_use]
    pub fn from_report(report: &SkillReport) -> Self {
        Self {
            skills: report
                .skills
                .iter()
                .map(|skill| (skill.name.clone(), skill.clone()))
                .collect(),
        }
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Skill> {
        self.skills.get(name)
    }

    /// `(name, description)` catalog entries, sorted by name.
    #[must_use]
    pub fn catalog(&self) -> Vec<(String, String)> {
        let mut entries: Vec<(String, String)> = self
            .skills
            .values()
            .map(|skill| (skill.name.clone(), skill.description.clone()))
            .collect();
        entries.sort();
        entries
    }

    /// `(name, body)` for `activation: always` skills, sorted.
    #[must_use]
    pub fn always_on(&self) -> Vec<(String, String)> {
        let mut entries: Vec<(String, String)> = self
            .skills
            .values()
            .filter(|skill| skill.activation == Activation::Always)
            .map(|skill| (skill.name.clone(), skill.body.clone()))
            .collect();
        entries.sort();
        entries
    }

    #[must_use]
    pub fn load_body(&self, name: &str) -> Option<String> {
        self.skills.get(name).map(|skill| skill.body.clone())
    }
}

/// Scan `<global_dir>/skills/` then
/// `<workspace>/.rustyharness/skills/`. `disabled` names are
/// excluded and reported; duplicate names keep the project
/// copy and warn about the shadowed global one. Never fails:
/// bad files become warnings (PLAN §3.2).
#[must_use]
pub fn discover<S: std::hash::BuildHasher>(
    global_dir: &Path,
    workspace_root: &Path,
    disabled: &HashSet<String, S>,
) -> SkillReport {
    discover_with_extensions(global_dir, workspace_root, disabled, &[])
}

/// Discover skills, then scan enabled extension skill roots
/// (lowest precedence: user/global/project skills shadow
/// extension skills of the same name).
#[must_use]
pub fn discover_with_extensions<S: std::hash::BuildHasher>(
    global_dir: &Path,
    workspace_root: &Path,
    disabled: &HashSet<String, S>,
    extension_roots: &[(String, PathBuf)],
) -> SkillReport {
    let mut report = SkillReport::default();
    let mut seen: HashMap<String, SkillSource> = HashMap::new();
    let mut roots: Vec<(PathBuf, SkillSource)> = Vec::new();
    if let Ok(dir) = crate::paths::confined_path(global_dir, Path::new("skills"), true) {
        roots.push((dir, SkillSource::Global));
    }
    if let Ok(dir) = crate::paths::confined_path(
        workspace_root,
        Path::new(".rustyharness").join("skills").as_path(),
        true,
    ) {
        roots.push((dir, SkillSource::Project));
    }
    for (id, dir) in extension_roots {
        roots.push((dir.clone(), SkillSource::Extension(id.clone())));
    }
    for (dir, source) in &roots {
        for path in markdown_files(dir) {
            let Some(skill) = load_skill_file(&path, source.clone(), &mut report.warnings) else {
                continue;
            };
            if disabled.contains(&skill.name) {
                report.disabled.push(skill.name.clone());
                seen.insert(skill.name.clone(), source.clone());
                continue;
            }
            if let Some(previous) = seen.get(&skill.name) {
                if *previous == SkillSource::Global && *source == SkillSource::Project {
                    report.warnings.push(format!(
                        "project skill {:?} overrides global skill of the same name",
                        skill.name
                    ));
                } else {
                    report.warnings.push(format!(
                        "duplicate skill {:?} in {} folder; keeping the first",
                        skill.name,
                        source.clone().label()
                    ));
                    continue;
                }
            }
            seen.insert(skill.name.clone(), source.clone());
            if let Some(existing) = report.skills.iter_mut().find(|s| s.name == skill.name) {
                *existing = skill;
            } else {
                report.skills.push(skill);
            }
        }
    }
    report
}

fn markdown_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(root_metadata) = std::fs::symlink_metadata(dir) else {
        return Vec::new();
    };
    if !root_metadata.is_dir() || root_metadata.file_type().is_symlink() {
        return Vec::new();
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(std::result::Result::ok)
        .filter_map(|entry| {
            let kind = entry.file_type().ok()?;
            if kind.is_symlink() || !kind.is_file() {
                return None;
            }
            let path = entry.path();
            path.extension()
                .is_some_and(|ext| ext == "md")
                .then_some(path)
        })
        .collect();
    files.sort();
    files
}

fn load_skill_file(path: &Path, source: SkillSource, warnings: &mut Vec<String>) -> Option<Skill> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("{}: {e}", path.display()))
        .ok()?;
    let parsed = match parse_skill(&text) {
        Ok(parsed) => parsed,
        Err(e) => {
            warnings.push(format!("skipping skill at {}: {e}", path.display()));
            return None;
        }
    };
    let Some(name) = parsed.frontmatter.name.filter(|n| !n.trim().is_empty()) else {
        warnings.push(format!(
            "skipping skill at {}: missing `name` in frontmatter",
            path.display()
        ));
        return None;
    };
    Some(Skill {
        name,
        description: parsed.frontmatter.description.unwrap_or_default(),
        triggers: parsed.frontmatter.triggers,
        tags: parsed.frontmatter.tags,
        activation: parsed.frontmatter.activation,
        body: parsed.body.trim().to_string(),
        source,
        path: path.to_path_buf(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_skill(dir: &Path, file: &str, text: &str) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(file), text).unwrap();
    }

    #[test]
    fn project_overrides_global_by_name() {
        let root = tempfile::tempdir().unwrap();
        let global = root.path().join("global");
        let ws = root.path().join("ws");
        write_skill(
            &global.join("skills"),
            "rust.md",
            "---\nname: rust\ndescription: Global rust.\n---\nglobal body",
        );
        write_skill(
            &ws.join(".rustyharness").join("skills"),
            "rust.md",
            "---\nname: rust\ndescription: Project rust.\n---\nproject body",
        );
        let report = discover(global.as_path(), ws.as_path(), &HashSet::new());
        assert_eq!(report.skills.len(), 1);
        assert_eq!(report.skills[0].body, "project body");
        assert_eq!(report.skills[0].source, SkillSource::Project);
        assert_eq!(report.warnings.len(), 1);
        assert!(report.warnings[0].contains("overrides"));
    }

    #[test]
    fn missing_name_and_bad_files_warn_not_crash() {
        let root = tempfile::tempdir().unwrap();
        let global = root.path().join("global");
        let ws = root.path().join("ws");
        write_skill(&global.join("skills"), "anon.md", "# No frontmatter");
        write_skill(
            &global.join("skills"),
            "broken.md",
            "---\nname: [bad\n---\nbody",
        );
        write_skill(&global.join("skills"), "ok.md", "---\nname: ok\n---\nbody");
        let report = discover(global.as_path(), ws.as_path(), &HashSet::new());
        assert_eq!(report.skills.len(), 1);
        assert_eq!(report.skills[0].name, "ok");
        assert_eq!(report.warnings.len(), 2);
    }

    #[test]
    fn disabled_skills_are_excluded_and_reported() {
        let root = tempfile::tempdir().unwrap();
        let global = root.path().join("global");
        let ws = root.path().join("ws");
        write_skill(&global.join("skills"), "a.md", "---\nname: a\n---\nbody a");
        let mut disabled = HashSet::new();
        disabled.insert("a".to_string());
        let report = discover(global.as_path(), ws.as_path(), &disabled);
        assert_eq!(report.skills, Vec::new());
        assert_eq!(report.disabled, vec!["a".to_string()]);
    }

    #[test]
    fn registry_catalog_and_always_on() {
        let root = tempfile::tempdir().unwrap();
        let global = root.path().join("global");
        let ws = root.path().join("ws");
        write_skill(
            &global.join("skills"),
            "z.md",
            "---\nname: zed\ndescription: Z.\nactivation: always\n---\nzed body",
        );
        write_skill(
            &global.join("skills"),
            "a.md",
            "---\nname: alpha\ndescription: A.\n---\nalpha body",
        );
        let registry =
            SkillRegistry::from_report(&discover(global.as_path(), ws.as_path(), &HashSet::new()));
        assert_eq!(
            registry.catalog(),
            vec![
                ("alpha".to_string(), "A.".to_string()),
                ("zed".to_string(), "Z.".to_string()),
            ]
        );
        assert_eq!(
            registry.always_on(),
            vec![("zed".to_string(), "zed body".to_string())]
        );
        assert_eq!(registry.load_body("alpha").as_deref(), Some("alpha body"));
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_skill_files_are_not_loaded() {
        use std::os::unix::fs::symlink;

        let root = tempfile::tempdir().unwrap();
        let global = root.path().join("global");
        let workspace = root.path().join("workspace");
        let outside = tempfile::tempdir().unwrap();
        write_skill(
            &workspace.join(".rustyharness").join("skills"),
            "safe.md",
            "---\nname: safe\n---\nsafe body",
        );
        std::fs::write(
            outside.path().join("secret.md"),
            "---\nname: secret\n---\nsecret body",
        )
        .unwrap();
        symlink(
            outside.path().join("secret.md"),
            workspace.join(".rustyharness/skills/link.md"),
        )
        .unwrap();
        let report = discover(&global, &workspace, &HashSet::new());
        assert_eq!(report.skills.len(), 1);
        assert_eq!(report.skills[0].name, "safe");
    }
}
