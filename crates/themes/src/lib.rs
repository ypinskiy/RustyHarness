//! App themes (PLAN §3.34).
//!
//! A theme is a JSON file in `<global-dir>/themes/`, structured
//! like a DESIGN.md design system: identity, a `colors` block
//! with `light` and `dark` palettes, `typography`, `spacing`,
//! `radius`, and `components`. The frontend applies the selected
//! theme as CSS custom properties; components only ever use
//! semantic tokens (`surface`, `ink`, `muted`, `line`, `accent`,
//! status colors), never hard-coded palette classes.
//!
//! `default.json` is embedded from the repo-root `themes/` folder
//! and seeded into the global directory on first launch.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Tokens every palette must define.
pub const REQUIRED_TOKENS: &[&str] = &[
    "surface-1",
    "surface-2",
    "surface-3",
    "ink",
    "muted",
    "line",
    "accent",
    "on-accent",
    "success",
    "success-bg",
    "danger",
    "danger-bg",
    "warning",
    "warning-bg",
    "info",
    "info-bg",
];

const DEFAULT_THEME_JSON: &str = include_str!("../../../themes/default.json");

/// One theme file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Theme {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    pub colors: Palettes,
    #[serde(default)]
    pub typography: BTreeMap<String, String>,
    #[serde(default)]
    pub spacing: BTreeMap<String, String>,
    #[serde(default)]
    pub radius: BTreeMap<String, String>,
    #[serde(default)]
    pub components: serde_json::Value,
    /// True for the seeded built-in theme.
    #[serde(default, skip_serializing)]
    pub builtin: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Palettes {
    pub light: BTreeMap<String, String>,
    pub dark: BTreeMap<String, String>,
}

impl Theme {
    /// Validation error for required fields and palette tokens.
    #[must_use]
    pub fn validation_error(&self) -> Option<String> {
        if self.id.trim().is_empty() {
            return Some("theme is missing `id`".to_string());
        }
        if self.name.trim().is_empty() {
            return Some("theme is missing `name`".to_string());
        }
        if self.version.trim().is_empty() {
            return Some("theme is missing `version`".to_string());
        }
        for (label, palette) in [("light", &self.colors.light), ("dark", &self.colors.dark)] {
            for token in REQUIRED_TOKENS {
                if !palette.contains_key(*token) {
                    return Some(format!("{label} palette is missing token `{token}`"));
                }
            }
        }
        None
    }
}

/// Result of scanning the themes folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThemeReport {
    pub themes: Vec<Theme>,
    pub warnings: Vec<String>,
}

/// Scan `<global_dir>/themes/*.json`, validating each file.
/// Invalid files become warnings — discovery never fails.
#[must_use]
pub fn discover(global_dir: &Path) -> ThemeReport {
    let mut report = ThemeReport::default();
    let root = global_dir.join("themes");
    let Ok(entries) = std::fs::read_dir(&root) else {
        return report;
    };
    let mut files: Vec<_> = entries
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    for file in files {
        let Ok(text) = std::fs::read_to_string(&file) else {
            report
                .warnings
                .push(format!("unreadable theme at {}", file.display()));
            continue;
        };
        let theme: Theme = match serde_json::from_str(&text) {
            Ok(theme) => theme,
            Err(err) => {
                report
                    .warnings
                    .push(format!("invalid theme at {}: {err}", file.display()));
                continue;
            }
        };
        if let Some(reason) = theme.validation_error() {
            report
                .warnings
                .push(format!("invalid theme at {}: {reason}", file.display()));
            continue;
        }
        let mut theme = theme;
        theme.builtin = theme.id == "default";
        report.themes.push(theme);
    }
    report.themes.sort_by(|a, b| a.id.cmp(&b.id));
    report
}

/// Seed the built-in `default.json` into the global themes
/// folder when absent. Never overwrites a user-edited copy.
///
/// # Errors
///
/// Returns [`std::io::Error`] when the write fails.
pub fn seed_default(global_dir: &Path) -> std::io::Result<bool> {
    let target = global_dir.join("themes").join("default.json");
    if target.exists() {
        return Ok(false);
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&target, DEFAULT_THEME_JSON)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_default_is_valid() {
        let theme: Theme = serde_json::from_str(DEFAULT_THEME_JSON).unwrap();
        assert_eq!(theme.validation_error(), None);
    }

    #[test]
    fn seed_then_discover_round_trips() {
        let root = tempfile::tempdir().unwrap();
        assert!(seed_default(root.path()).unwrap());
        assert!(!seed_default(root.path()).unwrap());
        let report = discover(root.path());
        assert!(report.warnings.is_empty());
        assert_eq!(report.themes.len(), 1);
        assert!(report.themes[0].builtin);
    }

    #[test]
    fn discover_reports_invalid_themes() {
        let root = tempfile::tempdir().unwrap();
        seed_default(root.path()).unwrap();
        std::fs::write(
            root.path().join("themes").join("bad.json"),
            r#"{"id": "bad", "name": "Bad", "version": "1.0.0", "colors": {"light": {}, "dark": {}}}"#,
        )
        .unwrap();
        let report = discover(root.path());
        assert_eq!(report.themes.len(), 1);
        assert_eq!(report.warnings.len(), 1);
    }
}
