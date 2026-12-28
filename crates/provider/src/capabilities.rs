//! Capability inference from `/models` metadata and override
//! application (PLAN §3.26).
//!
//! `/models` shapes vary by server. Ollama returns only
//! `id`/`object`/`created`/`owned_by` (fixture
//! `models-ollama.json`) — every capability stays `None` (unknown).
//! Other servers report window sizes under several key names and
//! capability flags as booleans or as a `capabilities` list/object.
//! This module recognizes all of them; anything unrecognized is
//! left unknown rather than guessed.

use serde_json::Value;

use crate::types::{ModelCapabilities, ModelCapabilityOverrides, ModelInfo};

fn as_u32(value: &Value) -> Option<u32> {
    value.as_u64().and_then(|n| u32::try_from(n).ok())
}

fn first_u32(raw: &Value, keys: &[&str]) -> Option<u32> {
    keys.iter().find_map(|key| raw.get(*key).and_then(as_u32))
}

fn capability_bool(raw: &Value, keys: &[&str]) -> Option<bool> {
    keys.iter()
        .find_map(|key| raw.get(*key).and_then(Value::as_bool))
}

fn capability_list_has(raw: &Value, needles: &[&str]) -> Option<bool> {
    let cap = raw.get("capabilities")?;
    match cap {
        // A list only proves presence: absence may mean the server
        // lists capabilities partially, so it stays unknown.
        Value::Array(items) => items
            .iter()
            .filter_map(Value::as_str)
            .any(|item| needles.contains(&item))
            .then_some(true),
        Value::Object(map) => needles
            .iter()
            .find_map(|needle| map.get(*needle).and_then(Value::as_bool)),
        _ => None,
    }
}

fn or(first: Option<bool>, second: Option<bool>) -> Option<bool> {
    first.or(second)
}

/// Infer capabilities from one raw `/models` entry.
#[must_use]
pub fn infer_capabilities(raw: &Value) -> ModelCapabilities {
    ModelCapabilities {
        context_window: first_u32(
            raw,
            &[
                "context_window",
                "context_length",
                "max_model_len",
                "max_context_length",
            ],
        ),
        max_output_tokens: first_u32(
            raw,
            &["max_output_tokens", "max_tokens", "max_completion_tokens"],
        ),
        supports_tools: or(
            capability_bool(raw, &["supports_tools", "tools"]),
            capability_list_has(raw, &["tools", "function_calling"]),
        ),
        supports_reasoning: or(
            capability_bool(raw, &["supports_reasoning", "reasoning", "thinking"]),
            capability_list_has(raw, &["reasoning", "thinking"]),
        ),
        supports_vision: or(
            capability_bool(raw, &["supports_vision", "vision"]),
            capability_list_has(raw, &["vision", "image"]),
        ),
    }
}

/// Apply user overrides: every `Some` override wins over the
/// inferred/probed value, field by field.
#[must_use]
pub fn apply_overrides(info: &ModelInfo, overrides: &ModelCapabilityOverrides) -> ModelInfo {
    let mut capabilities = info.capabilities.clone();
    if let Some(v) = overrides.context_window {
        capabilities.context_window = Some(v);
    }
    if let Some(v) = overrides.max_output_tokens {
        capabilities.max_output_tokens = Some(v);
    }
    if let Some(v) = overrides.supports_tools {
        capabilities.supports_tools = Some(v);
    }
    if let Some(v) = overrides.supports_reasoning {
        capabilities.supports_reasoning = Some(v);
    }
    if let Some(v) = overrides.supports_vision {
        capabilities.supports_vision = Some(v);
    }
    let mut out = info.clone();
    out.context_window = capabilities.context_window;
    out.capabilities = capabilities;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn ollama_shape_is_all_unknown() {
        let raw = json!({"id": "qwen2.5:0.5b", "object": "model", "created": 1_798_445_129, "owned_by": "library"});
        let caps = infer_capabilities(&raw);
        assert_eq!(caps, ModelCapabilities::default());
    }

    #[test]
    fn infers_openai_style_fields() {
        let raw = json!({"id": "m", "context_window": 128_000, "max_output_tokens": 4096, "supports_tools": true});
        let caps = infer_capabilities(&raw);
        assert_eq!(caps.context_window, Some(128_000));
        assert_eq!(caps.max_output_tokens, Some(4096));
        assert_eq!(caps.supports_tools, Some(true));
        assert_eq!(caps.supports_reasoning, None);
    }

    #[test]
    fn infers_vllm_and_openrouter_field_names() {
        assert_eq!(
            infer_capabilities(&json!({"max_model_len": 32768})).context_window,
            Some(32768)
        );
        assert_eq!(
            infer_capabilities(&json!({"context_length": 200_000})).context_window,
            Some(200_000)
        );
    }

    #[test]
    fn infers_capabilities_list_and_object_forms() {
        let listed = infer_capabilities(&json!({"capabilities": ["tools", "vision", "reasoning"]}));
        assert_eq!(listed.supports_tools, Some(true));
        assert_eq!(listed.supports_vision, Some(true));
        assert_eq!(listed.supports_reasoning, Some(true));

        let object = infer_capabilities(&json!({"capabilities": {"tools": true, "vision": false}}));
        assert_eq!(object.supports_tools, Some(true));
        assert_eq!(object.supports_vision, Some(false));
        assert_eq!(object.supports_reasoning, None);
    }

    #[test]
    fn overrides_win_field_by_field() {
        let mut info = ModelInfo::new("m");
        info.capabilities.context_window = Some(128_000);
        info.capabilities.supports_tools = Some(true);
        info.context_window = Some(128_000);
        let out = apply_overrides(
            &info,
            &ModelCapabilityOverrides {
                context_window: Some(32_000),
                supports_reasoning: Some(true),
                ..Default::default()
            },
        );
        assert_eq!(out.context_window, Some(32_000));
        assert_eq!(out.capabilities.context_window, Some(32_000));
        assert_eq!(
            out.capabilities.supports_tools,
            Some(true),
            "untouched field kept"
        );
        assert_eq!(out.capabilities.supports_reasoning, Some(true));
    }
}
