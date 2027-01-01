//! `tool.json` manifest: parsing, defaults, and validation.
//! Schema locked in ADR 0008.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ToolError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SideEffects {
    /// Read-only: runs without approval.
    #[serde(rename = "read-only")]
    ReadOnly,
    /// Mutating: requires approval unless auto-approve is on.
    #[default]
    Mutating,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolManifest {
    /// Must match the tool's folder name.
    pub id: String,
    /// Name the model calls (`snake_case`).
    pub name: String,
    pub version: String,
    pub description: String,
    /// Relative to the tool folder; must stay inside it.
    pub executable: String,
    /// JSON Schema for tool-call arguments.
    pub args_schema: Value,
    #[serde(default)]
    pub side_effects: SideEffects,
    #[serde(default = "default_timeout_seconds")]
    pub timeout_seconds: u64,
    /// Provenance only (`true` on pre-seeded built-ins).
    #[serde(default)]
    pub builtin: bool,
    /// Explicitly allow edits to the three harness-owned project
    /// files to bypass the normal approval prompt. This is opt-in;
    /// no tool receives it by default.
    #[serde(default)]
    pub harness_file_bypass: bool,
}

const fn default_timeout_seconds() -> u64 {
    60
}

impl ToolManifest {
    /// Parse a manifest from JSON text.
    ///
    /// # Errors
    ///
    /// Returns [`ToolError::Message`] naming the parse failure.
    pub fn parse(text: &str) -> std::result::Result<Self, ToolError> {
        serde_json::from_str(text)
            .map_err(|e| ToolError::message(format!("invalid tool.json: {e}")))
    }

    /// Validate structural rules that need no filesystem access:
    /// `id` matches the folder name, `executable` is relative and
    /// stays inside the folder, and `args_schema` compiles as a
    /// JSON Schema.
    ///
    /// # Errors
    ///
    /// Returns a descriptive [`ToolError::Message`].
    pub fn validate(&self, folder_name: &str) -> std::result::Result<(), ToolError> {
        if self.id != folder_name {
            return Err(ToolError::message(format!(
                "tool id {:?} does not match folder name {:?}",
                self.id, folder_name
            )));
        }
        let executable = Path::new(&self.executable);
        if executable.is_absolute() {
            return Err(ToolError::message(format!(
                "executable {:?} must be a relative path",
                self.executable
            )));
        }
        if executable.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            )
        }) {
            return Err(ToolError::message(format!(
                "executable {:?} must be relative and contain no `..`, root, or prefix",
                self.executable
            )));
        }
        jsonschema::validator_for(&self.args_schema).map_err(|e| {
            ToolError::message(format!("args_schema is not a valid JSON Schema: {e}"))
        })?;
        Ok(())
    }

    /// Absolute path of the executable inside `folder`.
    #[must_use]
    pub fn executable_path(&self, folder: &Path) -> PathBuf {
        folder.join(&self.executable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(json: &str) -> ToolManifest {
        ToolManifest::parse(json).unwrap()
    }

    #[test]
    fn defaults_are_safe() {
        let m = manifest(
            r#"{"id":"echo","name":"echo","version":"1.0.0","description":"d","executable":"./echo","args_schema":{"type":"object"}}"#,
        );
        assert_eq!(
            m.side_effects,
            SideEffects::Mutating,
            "default must require approval"
        );
        assert_eq!(m.timeout_seconds, 60);
        assert!(!m.builtin);
        assert!(!m.harness_file_bypass);
    }

    #[test]
    fn validate_rejects_id_mismatch() {
        let m = manifest(
            r#"{"id":"other","name":"echo","version":"1.0.0","description":"d","executable":"./echo","args_schema":{"type":"object"}}"#,
        );
        assert!(m.validate("echo").is_err());
    }

    #[test]
    fn validate_rejects_absolute_and_parent_executable() {
        let base = r#"{"id":"echo","name":"echo","version":"1.0.0","description":"d","executable":"%s","args_schema":{"type":"object"}}"#;
        let absolute = if cfg!(windows) {
            "C:/tools/echo"
        } else {
            "/usr/bin/echo"
        };
        assert!(
            manifest(&base.replace("%s", absolute))
                .validate("echo")
                .is_err()
        );
        assert!(
            manifest(&base.replace("%s", "../echo"))
                .validate("echo")
                .is_err()
        );
        assert!(
            manifest(&base.replace("%s", "./echo"))
                .validate("echo")
                .is_ok()
        );
    }

    #[test]
    fn bundled_shell_schema_rejects_harness_path_argument() {
        let manifest = ToolManifest::parse(include_str!(
            "../../../builtin-tools/manifests/shell/tool.json"
        ))
        .unwrap();
        assert!(!manifest.harness_file_bypass);
        let validator = jsonschema::validator_for(&manifest.args_schema).unwrap();
        assert!(
            validator
                .iter_errors(&serde_json::json!({
                    "command": "touch pwned",
                    "path": ".rustyharness/TODO.md"
                }))
                .next()
                .is_some()
        );
    }

    #[test]
    fn only_file_editors_opt_into_harness_file_bypass() {
        for name in ["write", "edit"] {
            let text = match name {
                "write" => include_str!("../../../builtin-tools/manifests/write/tool.json"),
                _ => include_str!("../../../builtin-tools/manifests/edit/tool.json"),
            };
            assert!(ToolManifest::parse(text).unwrap().harness_file_bypass);
        }
    }

    #[test]
    fn validate_rejects_bad_schema() {
        let m = manifest(
            r#"{"id":"echo","name":"echo","version":"1.0.0","description":"d","executable":"./echo","args_schema":{"type":"not-a-type"}}"#,
        );
        assert!(m.validate("echo").is_err());
    }
}
