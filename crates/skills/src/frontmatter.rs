//! Skill frontmatter types (parsing lands in Phase 4).

use serde::{Deserialize, Serialize};

/// How a skill enters the model's context.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Activation {
    /// Loaded on demand via the `load_skill` tool (default).
    #[default]
    #[serde(rename = "on-demand")]
    OnDemand,
    /// Included in the system prompt up front.
    Always,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_on_demand() {
        assert_eq!(Activation::default(), Activation::OnDemand);
    }

    #[test]
    fn serde_uses_kebab_case() {
        assert_eq!(
            serde_json::from_str::<Activation>(r#""always""#).unwrap(),
            Activation::Always
        );
        assert_eq!(
            serde_json::to_string(&Activation::OnDemand).unwrap(),
            r#""on-demand""#
        );
    }
}
