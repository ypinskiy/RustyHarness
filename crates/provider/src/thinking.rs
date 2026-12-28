//! Normalized thinking levels (PLAN §3.12).
//!
//! Translation to provider-specific request fields is per-provider
//! and lives in Phase 2; see the mapping table in ADR 0002.
//! Unknown fields must be omitted, never defaulted.

use std::fmt;

use serde::{Deserialize, Serialize};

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serde_round_trips_lowercase() {
        for (level, json) in [
            (ThinkingLevel::Off, r#""off""#),
            (ThinkingLevel::Low, r#""low""#),
            (ThinkingLevel::Medium, r#""medium""#),
            (ThinkingLevel::High, r#""high""#),
            (ThinkingLevel::Max, r#""max""#),
        ] {
            assert_eq!(serde_json::to_string(&level).unwrap(), json);
            assert_eq!(serde_json::from_str::<ThinkingLevel>(json).unwrap(), level);
        }
    }

    #[test]
    fn default_is_medium() {
        assert_eq!(ThinkingLevel::default(), ThinkingLevel::Medium);
    }
}
