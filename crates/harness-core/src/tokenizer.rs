//! Optional BPE token estimation. Provider usage remains authoritative;
//! these estimates are used for compaction and the context meter when no
//! usage report is available.

use std::{str::FromStr, sync::OnceLock};

use tiktoken_rs::{CoreBPE, cl100k_base, o200k_base};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TokenizerKind {
    /// Choose a BPE tokenizer from the model name, defaulting to
    /// `cl100k_base` when the model is unknown.
    #[default]
    Auto,
    Cl100kBase,
    O200kBase,
    /// Legacy chars/4 estimate, useful for non-OpenAI-compatible models.
    Char,
}

impl FromStr for TokenizerKind {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.trim().to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "cl100k_base" | "cl100k" => Ok(Self::Cl100kBase),
            "o200k_base" | "o200k" => Ok(Self::O200kBase),
            "char" | "characters" | "chars" => Ok(Self::Char),
            other => Err(format!("unknown tokenizer: {other}")),
        }
    }
}

impl TokenizerKind {
    /// Resolve a persisted setting and model name to a concrete
    /// estimator. Invalid settings safely fall back to automatic BPE.
    #[must_use]
    pub fn from_setting(setting: &str, model: &str) -> Self {
        let parsed = Self::from_str(setting).unwrap_or(Self::Auto);
        if parsed != Self::Auto {
            return parsed;
        }
        let model = model.to_ascii_lowercase();
        if model.contains("gpt-4o")
            || model.contains("gpt-4.1")
            || model.contains("o1")
            || model.contains("o3")
        {
            Self::O200kBase
        } else {
            Self::Cl100kBase
        }
    }
}

static CL100K: OnceLock<Result<CoreBPE, String>> = OnceLock::new();
static O200K: OnceLock<Result<CoreBPE, String>> = OnceLock::new();

/// Estimate the number of BPE tokens in one text fragment. If a BPE
/// rank file cannot be initialized, fall back to the legacy estimate
/// rather than making a turn fail.
#[must_use]
pub fn estimate_text_tokens(text: &str, kind: TokenizerKind) -> usize {
    let bpe = match kind {
        TokenizerKind::Char => return text.len().div_ceil(4),
        TokenizerKind::Auto | TokenizerKind::Cl100kBase => {
            CL100K.get_or_init(|| cl100k_base().map_err(|error| error.to_string()))
        }
        TokenizerKind::O200kBase => {
            O200K.get_or_init(|| o200k_base().map_err(|error| error.to_string()))
        }
    };
    match bpe {
        Ok(bpe) => bpe.encode_ordinary(text).len(),
        Err(_) => text.len().div_ceil(4),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_settings_and_model_defaults() {
        assert_eq!(
            TokenizerKind::from_str("o200k").unwrap(),
            TokenizerKind::O200kBase
        );
        assert_eq!(
            TokenizerKind::from_setting("auto", "gpt-4o-mini"),
            TokenizerKind::O200kBase
        );
        assert_eq!(
            TokenizerKind::from_setting("auto", "local-model"),
            TokenizerKind::Cl100kBase
        );
        assert_eq!(
            TokenizerKind::from_setting("char", "gpt-4o"),
            TokenizerKind::Char
        );
    }

    #[test]
    fn bpe_and_character_estimates_are_available() {
        assert!(estimate_text_tokens("hello world", TokenizerKind::Cl100kBase) > 0);
        assert_eq!(estimate_text_tokens("12345678", TokenizerKind::Char), 2);
    }
}
