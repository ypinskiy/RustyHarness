//! Provider configuration. Persisted in `config.toml` (Phase 5/9)
//! with the API key held in the OS keyring (ADR 0004); in memory
//! the key is just an `Option<String>` here.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::thinking::ThinkingStyle;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderConfig {
    /// Stable id (used as the keyring username, ADR 0004).
    pub id: String,
    pub name: String,
    /// Base URL, e.g. `http://localhost:11434/v1` or
    /// `https://api.openai.com/v1`. A trailing slash is tolerated.
    pub base_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
    /// Extra headers sent on every request (applied after auth,
    /// so a user header may override the generated `Authorization`).
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    #[serde(default)]
    pub thinking_style: ThinkingStyle,
}

impl ProviderConfig {
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        base_url: impl Into<String>,
    ) -> Self {
        let base_url = base_url.into();
        let thinking_style = ThinkingStyle::from_base_url(&base_url);
        Self {
            id: id.into(),
            name: name.into(),
            base_url,
            api_key: None,
            headers: BTreeMap::new(),
            default_model: None,
            thinking_style,
        }
    }

    /// Join `path` (e.g. `"/models"`) onto the base URL with exactly
    /// one slash, regardless of a trailing slash on the base.
    #[must_use]
    pub fn url(&self, path: &str) -> String {
        format!(
            "{}/{}",
            self.base_url.trim_end_matches('/'),
            path.trim_start_matches('/')
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_joins_with_single_slash() {
        let c = ProviderConfig::new("ollama", "Ollama", "http://localhost:11434/v1/");
        assert_eq!(c.url("/models"), "http://localhost:11434/v1/models");
        assert_eq!(
            c.url("/chat/completions"),
            "http://localhost:11434/v1/chat/completions"
        );
    }

    #[test]
    fn new_detects_thinking_style_from_url() {
        let c = ProviderConfig::new("ollama", "Ollama", "http://localhost:11434/v1");
        assert_eq!(c.thinking_style, ThinkingStyle::Ollama);
    }
}
