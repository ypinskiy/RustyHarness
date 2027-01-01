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
    "authorization",
    "client_secret",
    "refresh_token",
    "access_token",
    "id_token",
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
                .map(|(key, value)| {
                    let sensitive = SENSITIVE_KEYS
                        .iter()
                        .any(|candidate| key.eq_ignore_ascii_case(candidate));
                    let redacted = if sensitive
                        && let Value::String(text) = value
                        && !text.is_empty()
                        && !text.eq_ignore_ascii_case(REDACTION)
                    {
                        Value::String(REDACTION.to_string())
                    } else {
                        redact_json_secrets(value)
                    };
                    (key.clone(), redacted)
                })
                .collect(),
        ),
        _ => value.clone(),
    }
}

fn redact_bearer(line: &str) -> Option<String> {
    let mut result = line.to_string();
    let mut changed = false;
    let mut search_from = 0;
    loop {
        let lowered = result.to_ascii_lowercase();
        let Some(relative) = lowered
            .get(search_from..)
            .and_then(|tail| tail.find("bearer"))
        else {
            break;
        };
        let start = search_from + relative;
        let scheme_end = start + "bearer".len();
        let boundary_before = start == 0
            || result[..start]
                .chars()
                .next_back()
                .is_some_and(|c| !(c.is_alphanumeric() || matches!(c, '_' | '-')));
        let boundary_after = result
            .get(scheme_end..)
            .and_then(|tail| tail.chars().next())
            .is_some_and(char::is_whitespace);
        if !boundary_before || !boundary_after {
            search_from = scheme_end;
            continue;
        }
        let mut value_start = scheme_end;
        while let Some(c) = result
            .get(value_start..)
            .and_then(|tail| tail.chars().next())
        {
            if !matches!(c, ' ' | '\t') {
                break;
            }
            value_start += c.len_utf8();
        }
        let value_end = result
            .get(value_start..)
            .and_then(|tail| {
                tail.char_indices()
                    .find(|(_, c)| c.is_whitespace() || matches!(c, ',' | ';' | '}' | ']'))
                    .map(|(offset, _)| value_start + offset)
                    .or(Some(result.len()))
            })
            .unwrap_or(result.len());
        if value_end > value_start {
            let value = &result[value_start..value_end];
            if !value.eq_ignore_ascii_case(REDACTION) {
                result.replace_range(value_start..value_end, REDACTION);
                changed = true;
                search_from = value_start + REDACTION.len();
                continue;
            }
        }
        search_from = value_end.max(scheme_end);
    }
    changed.then_some(result)
}

fn redact_prefixes(line: &str) -> Option<String> {
    let mut result = redact_bearer(line).unwrap_or_else(|| line.to_string());
    let mut changed = result != line;
    for prefix in PREFIXES {
        let mut search_from = 0;
        while let Some(relative) = result.get(search_from..).and_then(|tail| tail.find(prefix)) {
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

fn skip_inline_whitespace(text: &str, mut position: usize) -> usize {
    while let Some(c) = text.get(position..).and_then(|tail| tail.chars().next()) {
        if !matches!(c, ' ' | '\t') {
            break;
        }
        position += c.len_utf8();
    }
    position
}

fn assignment_value_range(line: &str, from: usize) -> Option<(usize, usize)> {
    let lowered = line.to_ascii_lowercase();
    let mut earliest = None;
    for key in SENSITIVE_KEYS {
        for (relative, _) in lowered.get(from..)?.match_indices(key) {
            let key_start = from + relative;
            let key_end = key_start + key.len();
            let boundary_before = key_start == 0
                || line[..key_start]
                    .chars()
                    .next_back()
                    .is_some_and(|c| !(c.is_alphanumeric() || matches!(c, '_' | '-')));
            if !boundary_before {
                continue;
            }
            let mut cursor = skip_inline_whitespace(line, key_end);
            // JSON object keys have a closing quote before the colon.
            if line
                .get(cursor..)
                .and_then(|tail| tail.chars().next())
                .is_some_and(|c| matches!(c, '"' | '\''))
            {
                cursor += 1;
                cursor = skip_inline_whitespace(line, cursor);
            }
            if !line
                .get(cursor..)
                .and_then(|tail| tail.chars().next())
                .is_some_and(|c| matches!(c, '=' | ':'))
            {
                continue;
            }
            cursor = skip_inline_whitespace(line, cursor + 1);
            if cursor >= line.len() {
                continue;
            }
            let content_end = line
                .char_indices()
                .find(|(_, c)| matches!(c, '\r' | '\n'))
                .map_or(line.len(), |(offset, _)| offset);
            let quote = line[cursor..]
                .chars()
                .next()
                .filter(|c| matches!(c, '"' | '\''));
            let (value_start, value_end, quoted) = if let Some(quote) = quote {
                let inner_start = cursor + quote.len_utf8();
                let mut escaped = false;
                let mut end = content_end;
                for (offset, c) in line[inner_start..content_end].char_indices() {
                    if escaped {
                        escaped = false;
                        continue;
                    }
                    if c == '\\' {
                        escaped = true;
                        continue;
                    }
                    if c == quote {
                        end = inner_start + offset;
                        break;
                    }
                }
                (inner_start, end, true)
            } else {
                let end = line[cursor..content_end]
                    .char_indices()
                    .find(|(_, c)| c.is_whitespace() || matches!(c, ',' | ';' | '}' | ']'))
                    .map_or(content_end, |(offset, _)| cursor + offset);
                (cursor, end, false)
            };
            if value_end <= value_start {
                continue;
            }
            let value = &line[value_start..value_end];
            if value.eq_ignore_ascii_case(REDACTION)
                || (!quoted && (value.len() < 6 || value.eq_ignore_ascii_case("bearer")))
            {
                continue;
            }
            if earliest.is_none_or(|(earliest_start, _)| value_start < earliest_start) {
                earliest = Some((value_start, value_end));
            }
        }
    }
    earliest
}

fn redact_key_value(line: &str) -> Option<String> {
    let mut result = line.to_string();
    let mut changed = false;
    let mut search_from = 0;
    while let Some((start, end)) = assignment_value_range(&result, search_from) {
        result.replace_range(start..end, REDACTION);
        changed = true;
        search_from = start + REDACTION.len();
    }
    changed.then_some(result)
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

    #[test]
    fn redacts_bearer_and_quoted_values_with_spaces() {
        let (out, changed) =
            detect_and_redact("Authorization: Bearer abcdef123456\npassword = \"my secret value\"");
        assert!(changed);
        assert!(!out.contains("abcdef123456"));
        assert!(!out.contains("my secret value"));
        assert!(out.contains("Bearer [REDACTED]"));
        assert!(out.contains("password = \"[REDACTED]\""));
    }

    #[test]
    fn redacts_multiple_assignments_and_json_keys() {
        let (out, changed) = detect_and_redact(
            "api_key=abcdef123456 password=\"another secret\" token: ghijkl123456",
        );
        assert!(changed);
        assert!(!out.contains("abcdef123456"));
        assert!(!out.contains("another secret"));
        assert!(!out.contains("ghijkl123456"));

        let value = serde_json::json!({
            "password": "my secret value",
            "headers": {"Authorization": "Bearer abcdef123456"},
            "command": "echo api_key=abcdef123456"
        });
        let encoded = redact_json_secrets(&value).to_string();
        assert!(!encoded.contains("my secret value"));
        assert!(!encoded.contains("abcdef123456"));
    }

    #[test]
    fn quoted_parser_handles_escaped_quotes_without_panicking() {
        let (out, changed) = detect_and_redact("password = \"a \\\"quoted\\\" secret\"");
        assert!(changed);
        assert!(!out.contains("quoted"));
        assert!(out.contains(REDACTION));
    }
}
