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

impl Contributions {
    /// Skill roots for this extension (defaults to `skills/`).
    #[must_use]
    pub fn skill_roots(&self, extension_dir: &Path) -> Vec<PathBuf> {
        let dirs = if self.skills.is_empty() {
            vec!["skills".to_string()]
        } else {
            self.skills.clone()
        };
        dirs.into_iter()
            .map(|dir| extension_dir.join(dir))
            .collect()
    }

    /// Context roots for this extension (defaults to `context/`).
    #[must_use]
    pub fn context_roots(&self, extension_dir: &Path) -> Vec<PathBuf> {
        let dirs = if self.context.is_empty() {
            vec!["context".to_string()]
        } else {
            self.context.clone()
        };
        dirs.into_iter()
            .map(|dir| extension_dir.join(dir))
            .collect()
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
