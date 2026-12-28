//! Head-and-tail output truncation (PLAN §3.25). Oversized
//! output keeps the first and last chunks with a
//! `… [N lines omitted] …` marker in between, so a `grep` or
//! `shell` flood cannot blow the context window.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TruncationConfig {
    pub max_lines: usize,
    pub max_bytes: usize,
}

impl Default for TruncationConfig {
    fn default() -> Self {
        Self {
            max_lines: 200,
            max_bytes: 32 * 1024,
        }
    }
}

/// Truncate `content` to `config` limits. Line cap is applied
/// first (marker counts omitted lines), then the byte cap
/// (marker counts omitted bytes). Untouched content is returned
/// unchanged.
#[must_use]
pub fn truncate_output(content: &str, config: TruncationConfig) -> String {
    let lines: Vec<&str> = content.lines().collect();
    let mut truncated = if lines.len() > config.max_lines {
        let keep = config.max_lines / 2;
        let omitted = lines.len() - 2 * keep;
        let mut out = lines[..keep].join("\n");
        let _ = std::fmt::Write::write_fmt(
            &mut out,
            format_args!("\n\u{2026} [{omitted} lines omitted] \u{2026}\n"),
        );
        out.push_str(&lines[lines.len() - keep..].join("\n"));
        out
    } else {
        content.to_string()
    };

    if truncated.len() > config.max_bytes {
        let keep_bytes = config.max_bytes / 2;
        let head_end = truncated
            .char_indices()
            .take_while(|(i, _)| *i < keep_bytes)
            .last()
            .map_or(0, |(i, _)| i);
        let tail_start = truncated
            .char_indices()
            .rev()
            .take_while(|(i, _)| truncated.len() - i <= keep_bytes)
            .last()
            .map_or(truncated.len(), |(i, _)| i);
        let omitted = truncated
            .len()
            .saturating_sub(head_end)
            .saturating_sub(truncated.len() - tail_start);
        truncated = format!(
            "{}\n… [{omitted} bytes omitted] …\n{}",
            &truncated[..head_end],
            &truncated[tail_start..]
        );
    }
    truncated
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn small_output_untouched() {
        assert_eq!(
            truncate_output("hello", TruncationConfig::default()),
            "hello"
        );
    }

    #[test]
    fn line_cap_keeps_head_and_tail_with_counts() {
        let content: String = (1..=10)
            .map(|n| format!("line{n}"))
            .collect::<Vec<_>>()
            .join("\n");
        let out = truncate_output(
            &content,
            TruncationConfig {
                max_lines: 4,
                max_bytes: 1024,
            },
        );
        assert!(out.starts_with("line1\nline2\n"), "{out}");
        assert!(out.contains("… [6 lines omitted] …"), "{out}");
        assert!(out.ends_with("line9\nline10"), "{out}");
    }

    #[test]
    fn byte_cap_applies_after_line_cap() {
        let content = "x".repeat(1000);
        let out = truncate_output(
            &content,
            TruncationConfig {
                max_lines: 200,
                max_bytes: 100,
            },
        );
        assert!(
            out.len() < 200,
            "byte cap must shrink output: {} bytes",
            out.len()
        );
        assert!(out.contains("bytes omitted"));
    }
}
