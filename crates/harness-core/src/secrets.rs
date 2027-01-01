//! Secret detection and redaction for tool results (PLAN §3.29).
//!
//! Detects key/token pairs and well-known credential prefixes in
//! tool output; matching values are replaced with `[REDACTED]`
//! and the result is flagged. Detection is conservative: it
//! prefers a false positive over leaking a credential, but never
//! touches plain prose.

use serde_json::Value;

/// Marker inserted where a secret value was removed.
pub const REDACTION: &str = "[REDACTED]";

const PREFIXES: &[&str] = &[
    "sk-proj-",
    "sk-",
    "ghp_",
    "gho_",
    "ghu_",
    "ghs_",
    "github_pat_",
    "xoxb-",
    "xoxp-",
    "xoxa-",
    "xoxr-",
    "AKIA",
    "AIza",
];

const SENSITIVE_KEYS: &[&str] = &[
    "api_key",
    "api-key",
    "apikey",
    "secret",
    "token",
    "password",
    "passwd",
    "access_key",
    "private_key",
];

/// Scan `content` for secrets. Returns the redacted text and
/// whether anything was redacted.
#[must_use]
pub fn detect_and_redact(content: &str) -> (String, bool) {
    let mut out = String::with_capacity(content.len());
    let mut changed = false;
    for line in content.split_inclusive('\n') {
        let owned;
        let line = match redact_prefixes(line) {
            Some(redacted) => {
                changed = true;
                owned = redacted;
                owned.as_str()
            }
            None => line,
        };
        match redact_key_value(line) {
            Some(redacted) => {
                changed = true;
                out.push_str(&redacted);
            }
            None => out.push_str(line),
        }
    }
    (out, changed)
}

/// Redact secrets in every string within a structured JSON value.
/// This is used for persisted tool-result details as well as visible text.
#[must_use]
pub fn redact_json_secrets(value: &Value) -> Value {
    match value {
        Value::String(text) => Value::String(detect_and_redact(text).0),
        Value::Array(items) => {
            Value::Array(items.iter().map(redact_json_secrets).collect::<Vec<_>>())
        }
        Value::Object(entries) => Value::Object(
            entries
                .iter()
                .map(|(key, value)| (key.clone(), redact_json_secrets(value)))
                .collect(),
        ),
        _ => value.clone(),
    }
}

fn redact_prefixes(line: &str) -> Option<String> {
    let mut result = line.to_string();
    let mut changed = false;
    for prefix in PREFIXES {
        let mut search_from = 0;
        while let Some(relative) = result[search_from..].find(prefix) {
            let start = search_from + relative;
            let after = &result[start + prefix.len()..];
            let token_len = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/'))
                .count();
            let token_end = start + prefix.len() + token_len;
            if token_len >= 6 {
                result.replace_range(start..token_end, REDACTION);
                changed = true;
                search_from = start + REDACTION.len();
            } else {
                // Advance past the short candidate without slicing past
                // the end of the string (ordinary IDs can contain `sk-`).
                search_from = token_end;
            }
        }
    }
    changed.then_some(result)
}

fn redact_key_value(line: &str) -> Option<String> {
    let lowered = line.to_lowercase();
    let key_pos = SENSITIVE_KEYS
        .iter()
        .filter_map(|key| lowered.find(key).map(|pos| (pos, *key)))
        .min_by_key(|(pos, _)| *pos)?;
    let after_key = &line[key_pos.0 + key_pos.1.len()..];
    let separator = after_key.find(['=', ':'])?;
    let rest = &after_key[separator + 1..];
    let value_start = rest
        .find(|c: char| !c.is_whitespace())
        .unwrap_or(rest.len());
    let value = &rest[value_start..];
    // Skip an opening quote; the value runs to the closing quote
    // or the next delimiter.
    let quote_offset = usize::from(value.starts_with(['"', '\'']));
    let inner = &value[quote_offset..];
    let value_end = quote_offset
        + inner
            .find(|c: char| ['"', '\'', ' ', ',', ';', '\r', '\n', '}'].contains(&c))
            .unwrap_or(inner.len());
    let token = &value[..value_end];
    let bare = token.trim_matches(|c| matches!(c, '"' | '\''));
    if bare.len() < 6 || bare.eq_ignore_ascii_case("redacted") {
        return None;
    }
    let absolute_start = line.len() - after_key.len() + separator + 1 + value_start;
    let mut result = line.to_string();
    result.replace_range(absolute_start..absolute_start + value_end, REDACTION);
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_openai_and_github_tokens() {
        let (out, changed) =
            detect_and_redact("key is sk-abc123def456ghi789 and ghp_ABCDEFGHIJKLMNOP123456");
        assert!(changed);
        assert!(!out.contains("sk-abc"));
        assert!(!out.contains("ghp_"));
        assert!(out.contains(REDACTION));
    }

    #[test]
    fn redacts_key_value_pairs_but_not_plain_prose() {
        let (out, changed) =
            detect_and_redact("api_key = \"super-secret-value\"\nthe token economy grows");
        assert!(changed);
        assert!(!out.contains("super-secret-value"));
        assert!(out.contains("the token economy grows"));
        let (out, changed) = detect_and_redact("nothing sensitive here");
        assert!(!changed);
        assert_eq!(out, "nothing sensitive here");
    }

    #[test]
    fn short_prefixes_inside_plain_ids_do_not_panic() {
        let (out, changed) = detect_and_redact("task-1");
        assert!(!changed);
        assert_eq!(out, "task-1");
        let (out, changed) = detect_and_redact("sk-a");
        assert!(!changed);
        assert_eq!(out, "sk-a");
        let (out, changed) = detect_and_redact("task-1 sk-abc123def456ghi789");
        assert!(changed);
        assert!(!out.contains("sk-abc"));
    }

    #[test]
    fn redacts_nested_json_secrets() {
        let value = serde_json::json!({
            "todos": [{"content": "key is sk-abc123def456ghi789"}],
            "message": "api_key = \"super-secret-value\""
        });
        let redacted = redact_json_secrets(&value);
        let encoded = redacted.to_string();
        assert!(!encoded.contains("sk-abc"));
        assert!(!encoded.contains("super-secret-value"));
        assert!(encoded.contains(REDACTION));
    }

    #[test]
    fn short_values_are_not_redacted() {
        let (out, changed) = detect_and_redact("token: abc");
        assert!(!changed);
        assert_eq!(out, "token: abc");
    }
}
