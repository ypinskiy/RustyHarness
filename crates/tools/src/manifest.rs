//! `tool.json` manifest types. Full schema and validation land in
//! Phase 3.5; only the approval-tier field is established now.

use serde::{Deserialize, Serialize};

/// Whether a tool can mutate the workspace (PLAN §4.5, ADR 0008).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SideEffects {
    /// Read-only: runs without approval.
    #[serde(rename = "read-only")]
    ReadOnly,
    /// Mutating: requires approval unless auto-approve is on.
    #[default]
    Mutating,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_mutating() {
        // Safety default: a manifest that omits side_effects must
        // require approval, never run freely.
        assert_eq!(SideEffects::default(), SideEffects::Mutating);
    }

    #[test]
    fn serde_uses_kebab_case() {
        assert_eq!(
            serde_json::to_string(&SideEffects::ReadOnly).unwrap(),
            r#""read-only""#
        );
        assert_eq!(
            serde_json::from_str::<SideEffects>(r#""mutating""#).unwrap(),
            SideEffects::Mutating
        );
    }
}
