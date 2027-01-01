use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// One declarative tool definition contributed by an extension.
/// Definitions are surfaced (listed, validated) but never
/// executed — extensions have no executor (PLAN §3.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionTool {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub side_effects: String,
    #[serde(default)]
    pub args_schema: serde_json::Value,
}

fn default_version() -> String {
    "1.0.0".to_string()
}

/// What an extension contributes to discovery.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contributions {
    /// Skill directories relative to the extension root
    /// (default: `skills/`).
    #[serde(default)]
    pub skills: Vec<String>,
    /// Context directories relative to the extension root
    /// (default: `context/`).
    #[serde(default)]
    pub context: Vec<String>,
    #[serde(default)]
    pub tools: Vec<ExtensionTool>,
}

fn contribution_roots(extension_dir: &Path, configured: &[String], default: &str) -> Vec<PathBuf> {
    let dirs = if configured.is_empty() {
        vec![default.to_string()]
    } else {
        configured.to_vec()
    };
    let Ok(extension_root) = extension_dir.canonicalize() else {
        return Vec::new();
    };
    dirs.into_iter()
        .filter_map(|dir| {
            let relative = Path::new(&dir);
            if relative.is_absolute()
                || relative.components().any(|component| {
                    matches!(
                        component,
                        std::path::Component::ParentDir
                            | std::path::Component::RootDir
                            | std::path::Component::Prefix(_)
                    )
                })
            {
                return None;
            }
            let candidate = extension_root.join(relative);
            match candidate.canonicalize() {
                Ok(canonical) if canonical.starts_with(&extension_root) => Some(canonical),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    let mut ancestor = candidate.as_path();
                    loop {
                        match ancestor.canonicalize() {
                            Ok(path) => {
                                return (path.starts_with(&extension_root)).then_some(candidate);
                            }
                            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                                ancestor = ancestor.parent()?;
                            }
                            Err(_) => return None,
                        }
                    }
                }
                Ok(_) | Err(_) => None,
            }
        })
        .collect()
}

impl Contributions {
    /// Skill roots for this extension (defaults to `skills/`).
    #[must_use]
    pub fn skill_roots(&self, extension_dir: &Path) -> Vec<PathBuf> {
        contribution_roots(extension_dir, &self.skills, "skills")
    }

    /// Context roots for this extension (defaults to `context/`).
    #[must_use]
    pub fn context_roots(&self, extension_dir: &Path) -> Vec<PathBuf> {
        contribution_roots(extension_dir, &self.context, "context")
    }
}

/// The `extension.json` manifest (PLAN §3.4).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub contributes: Contributions,
}

fn default_enabled() -> bool {
    true
}

impl ExtensionManifest {
    /// Validation errors for the required fields, if any.
    #[must_use]
    pub fn validation_error(&self) -> Option<String> {
        if self.id.trim().is_empty() {
            return Some("manifest is missing `id`".to_string());
        }
        if self.name.trim().is_empty() {
            return Some("manifest is missing `name`".to_string());
        }
        if self.version.trim().is_empty() {
            return Some("manifest is missing `version`".to_string());
        }
        None
    }
}

/// A discovered extension, resolved against persisted state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extension {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub dir: PathBuf,
    pub enabled: bool,
    pub contributes: Contributions,
}

impl Extension {
    #[must_use]
    pub fn skill_roots(&self) -> Vec<PathBuf> {
        self.contributes.skill_roots(&self.dir)
    }

    #[must_use]
    pub fn context_roots(&self) -> Vec<PathBuf> {
        self.contributes.context_roots(&self.dir)
    }

    /// Tool definitions contributed by this extension.
    #[must_use]
    pub fn tool_definitions(&self) -> &[ExtensionTool] {
        &self.contributes.tools
    }
}

/// Result of scanning the extensions folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExtensionReport {
    pub extensions: Vec<Extension>,
    pub warnings: Vec<String>,
}
