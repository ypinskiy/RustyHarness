//! `extension.json` manifest (schema locked in ADR 0005).

use serde::{Deserialize, Serialize};

/// What an extension contributes. In v1, `tools` entries may only
/// reference existing folder tools by id — extensions never
/// execute code (PLAN §3.4/§3.16).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Contributions {
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default)]
    pub context: Vec<String>,
    #[serde(default)]
    pub tools: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionManifest {
    /// Kebab-case unique id; required.
    pub id: String,
    pub name: String,
    /// Semver version; required.
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub contributes: Contributions,
}

const fn default_enabled() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_minimal_manifest_with_defaults() {
        let m: ExtensionManifest =
            serde_json::from_str(r#"{"id":"demo","name":"Demo","version":"1.0.0"}"#).unwrap();
        assert!(m.enabled, "enabled must default to true");
        assert_eq!(m.description, "");
        assert_eq!(m.contributes.skills, Vec::<String>::new());
    }

    #[test]
    fn missing_required_field_is_rejected() {
        // `version` is required by ADR 0005.
        assert!(
            serde_json::from_str::<ExtensionManifest>(r#"{"id":"demo","name":"Demo"}"#).is_err()
        );
    }

    #[test]
    fn parses_contributions() {
        let m: ExtensionManifest = serde_json::from_str(
            r#"{"id":"demo","name":"Demo","version":"1.0.0","enabled":false,
                "contributes":{"skills":["skills/*.md"],"context":["context/*.md"],"tools":[]}}"#,
        )
        .unwrap();
        assert!(!m.enabled);
        assert_eq!(m.contributes.skills, vec!["skills/*.md".to_string()]);
    }
}
