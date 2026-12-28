//! Normalized thinking levels (PLAN §3.12) and their translation
//! to provider-specific request fields (ADR 0002).
//!
//! Translation is a pure function over the request JSON so every
//! mapping row can be unit-tested without a server. Unknown fields
//! are never sent: each [`ThinkingStyle`] emits at most one
//! thinking field.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Normalized reasoning-effort control shown in the composer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThinkingLevel {
    /// Thinking disabled (actively disabled where the provider
    /// supports it, otherwise the field is omitted).
    Off,
    Low,
    #[default]
    Medium,
    High,
    /// Top of the provider's range (collapses to `High` on most
    /// providers; see ADR 0002).
    Max,
}

impl fmt::Display for ThinkingLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self {
            Self::Off => "Off",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Max => "Max",
        };
        write!(f, "{label}")
    }
}

/// Which request-field dialect a provider expects (ADR 0002).
/// Set from the preset, user-overridable in Settings (Phase 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThinkingStyle {
    /// Ollama: top-level `think`.
    Ollama,
    /// `OpenAI`: top-level `reasoning_effort`.
    #[default]
    OpenAi,
    /// `OpenRouter`: nested `reasoning: { effort }`.
    OpenRouter,
    /// LM Studio: top-level `reasoning_effort` (pass-through).
    LmStudio,
    /// vLLM: top-level `reasoning_effort` (chat-template dependent).
    Vllm,
    /// `LocalAI`: top-level `reasoning_effort`.
    LocalAi,
    /// Qwen-style chat templates: `chat_template_kwargs.enable_thinking`
    /// (boolean only — no graded levels).
    ChatTemplateKwargs,
}

impl ThinkingStyle {
    /// Heuristic from the base URL, used only to pre-fill a preset.
    /// The user can override it in Settings; a wrong guess fails
    /// soft (thinking silently off) because unknown fields are
    /// omitted, not defaulted.
    #[must_use]
    pub fn from_base_url(base_url: &str) -> Self {
        if base_url.contains(":11434") || base_url.contains("ollama") {
            Self::Ollama
        } else if base_url.contains(":1234") || base_url.contains("lmstudio") {
            Self::LmStudio
        } else if base_url.contains("openrouter") {
            Self::OpenRouter
        } else if base_url.contains("vllm") {
            Self::Vllm
        } else if base_url.contains("localai") {
            Self::LocalAi
        } else {
            Self::OpenAi
        }
    }
}

/// Map a level onto the graded string a style uses.
/// Returns `None` for `Off` on styles that cannot actively disable
/// thinking (the field is then omitted entirely).
fn graded_value(level: ThinkingLevel) -> Option<&'static str> {
    match level {
        ThinkingLevel::Off => None,
        ThinkingLevel::Low => Some("low"),
        ThinkingLevel::Medium => Some("medium"),
        ThinkingLevel::High | ThinkingLevel::Max => Some("high"),
    }
}

/// Apply `level` under `style` to a chat-completions request body.
///
/// `Off` actively disables thinking where the style supports it
/// (`think: false` / `enable_thinking: false`); on the graded
/// styles it omits the field, which is the documented "thinking
/// off" behavior for those APIs.
pub fn apply_thinking(body: &mut Value, level: ThinkingLevel, style: ThinkingStyle) {
    let Some(obj) = body.as_object_mut() else {
        return;
    };
    match style {
        ThinkingStyle::Ollama => {
            obj.insert(
                "think".to_string(),
                json!(match level {
                    ThinkingLevel::Off => Value::Bool(false),
                    ThinkingLevel::Low => Value::String("low".to_string()),
                    ThinkingLevel::Medium => Value::String("medium".to_string()),
                    ThinkingLevel::High | ThinkingLevel::Max => Value::String("high".to_string()),
                }),
            );
        }
        ThinkingStyle::OpenAi
        | ThinkingStyle::LmStudio
        | ThinkingStyle::Vllm
        | ThinkingStyle::LocalAi => {
            if let Some(value) = graded_value(level) {
                obj.insert(
                    "reasoning_effort".to_string(),
                    Value::String(value.to_string()),
                );
            }
        }
        ThinkingStyle::OpenRouter => {
            if let Some(value) = graded_value(level) {
                obj.insert("reasoning".to_string(), json!({ "effort": value }));
            }
        }
        ThinkingStyle::ChatTemplateKwargs => {
            obj.insert(
                "chat_template_kwargs".to_string(),
                json!({ "enable_thinking": level != ThinkingLevel::Off }),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body_with_thinking(level: ThinkingLevel, style: ThinkingStyle) -> Value {
        let mut body = json!({ "model": "m", "messages": [] });
        apply_thinking(&mut body, level, style);
        body
    }

    #[test]
    fn serde_round_trips_lowercase() {
        for (level, json_str) in [
            (ThinkingLevel::Off, r#""off""#),
            (ThinkingLevel::Low, r#""low""#),
            (ThinkingLevel::Medium, r#""medium""#),
            (ThinkingLevel::High, r#""high""#),
            (ThinkingLevel::Max, r#""max""#),
        ] {
            assert_eq!(serde_json::to_string(&level).unwrap(), json_str);
            assert_eq!(
                serde_json::from_str::<ThinkingLevel>(json_str).unwrap(),
                level
            );
        }
    }

    #[test]
    fn default_is_medium() {
        assert_eq!(ThinkingLevel::default(), ThinkingLevel::Medium);
    }

    #[test]
    fn ollama_uses_think_and_off_is_false() {
        assert_eq!(
            body_with_thinking(ThinkingLevel::Off, ThinkingStyle::Ollama)["think"],
            json!(false)
        );
        assert_eq!(
            body_with_thinking(ThinkingLevel::Low, ThinkingStyle::Ollama)["think"],
            json!("low")
        );
        assert_eq!(
            body_with_thinking(ThinkingLevel::Max, ThinkingStyle::Ollama)["think"],
            json!("high")
        );
    }

    #[test]
    fn openai_style_uses_reasoning_effort_and_omits_off() {
        assert_eq!(
            body_with_thinking(ThinkingLevel::High, ThinkingStyle::OpenAi)["reasoning_effort"],
            json!("high")
        );
        // Off must omit the field entirely (many servers reject defaults).
        assert!(
            body_with_thinking(ThinkingLevel::Off, ThinkingStyle::OpenAi)
                .get("reasoning_effort")
                .is_none()
        );
    }

    #[test]
    fn lmstudio_vllm_localai_share_openai_dialect() {
        for style in [
            ThinkingStyle::LmStudio,
            ThinkingStyle::Vllm,
            ThinkingStyle::LocalAi,
        ] {
            assert_eq!(
                body_with_thinking(ThinkingLevel::Medium, style)["reasoning_effort"],
                json!("medium")
            );
            assert!(
                body_with_thinking(ThinkingLevel::Off, style)
                    .get("reasoning_effort")
                    .is_none()
            );
        }
    }

    #[test]
    fn openrouter_uses_nested_reasoning_effort() {
        assert_eq!(
            body_with_thinking(ThinkingLevel::Low, ThinkingStyle::OpenRouter)["reasoning"],
            json!({ "effort": "low" })
        );
        assert!(
            body_with_thinking(ThinkingLevel::Off, ThinkingStyle::OpenRouter)
                .get("reasoning")
                .is_none()
        );
    }

    #[test]
    fn chat_template_kwargs_is_boolean_only() {
        assert_eq!(
            body_with_thinking(ThinkingLevel::Max, ThinkingStyle::ChatTemplateKwargs)["chat_template_kwargs"],
            json!({ "enable_thinking": true })
        );
        assert_eq!(
            body_with_thinking(ThinkingLevel::Off, ThinkingStyle::ChatTemplateKwargs)["chat_template_kwargs"],
            json!({ "enable_thinking": false })
        );
    }

    #[test]
    fn from_base_url_detects_presets() {
        assert_eq!(
            ThinkingStyle::from_base_url("http://localhost:11434/v1"),
            ThinkingStyle::Ollama
        );
        assert_eq!(
            ThinkingStyle::from_base_url("http://localhost:1234/v1"),
            ThinkingStyle::LmStudio
        );
        assert_eq!(
            ThinkingStyle::from_base_url("https://openrouter.ai/api/v1"),
            ThinkingStyle::OpenRouter
        );
        assert_eq!(
            ThinkingStyle::from_base_url("https://api.openai.com/v1"),
            ThinkingStyle::OpenAi
        );
    }
}
