//! YAML frontmatter for skill files: parsing and splitting a
//! Markdown skill into metadata + body (PLAN §3.2).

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
mod activation_tests {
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

/// Metadata from a skill file's YAML frontmatter. `triggers` /
/// `tags` are parsed and displayed but never auto-inject
/// content (skill-activation ADR).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillFrontmatter {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub triggers: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub activation: Activation,
}

/// A skill document split into frontmatter and body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedSkill {
    pub frontmatter: SkillFrontmatter,
    pub body: String,
}

/// Parse a Markdown skill file. Files without a `---` fence
/// are treated as body-only (frontmatter defaults apply, so
/// discovery will reject them for a missing `name`). An
/// unclosed fence or malformed YAML is an error the caller
/// turns into a skip-and-warn.
///
/// # Errors
///
/// Returns a message describing the frontmatter problem.
pub fn parse_skill(text: &str) -> std::result::Result<ParsedSkill, String> {
    let mut lines = text.lines();
    if lines.next().is_some_and(|first| first.trim() == "---") {
        let mut yaml = String::new();
        let mut found_fence = false;
        for line in lines.by_ref() {
            if line.trim() == "---" {
                found_fence = true;
                break;
            }
            yaml.push_str(line);
            yaml.push('\n');
        }
        if !found_fence {
            return Err("unclosed YAML frontmatter fence".to_string());
        }
        let frontmatter: SkillFrontmatter =
            serde_yaml::from_str(&yaml).map_err(|e| format!("invalid YAML frontmatter: {e}"))?;
        let body = lines.collect::<Vec<_>>().join("\n");
        Ok(ParsedSkill { frontmatter, body })
    } else {
        Ok(ParsedSkill {
            frontmatter: SkillFrontmatter::default(),
            body: text.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_frontmatter() {
        let parsed = parse_skill(
            "---\nname: rust-tests\ndescription: Write tests.\ntriggers: [test, tdd]\ntags: [rust]\nactivation: always\n---\n# Body\nDo it.",
        )
        .unwrap();
        assert_eq!(parsed.frontmatter.name.as_deref(), Some("rust-tests"));
        assert_eq!(parsed.frontmatter.activation, Activation::Always);
        assert_eq!(parsed.frontmatter.triggers, vec!["test", "tdd"]);
        assert_eq!(parsed.body, "# Body\nDo it.");
    }

    #[test]
    fn no_frontmatter_is_body_only() {
        let parsed = parse_skill("# Just markdown").unwrap();
        assert_eq!(parsed.frontmatter, SkillFrontmatter::default());
        assert_eq!(parsed.body, "# Just markdown");
    }

    #[test]
    fn unclosed_fence_and_bad_yaml_are_errors() {
        assert!(parse_skill("---\nname: x\nno fence").is_err());
        assert!(parse_skill("---\nname: [unclosed\n---\nbody").is_err());
    }

    #[test]
    fn unknown_fields_are_ignored_and_defaults_apply() {
        let parsed = parse_skill("---\nname: x\nfuture_field: 1\n---\nbody").unwrap();
        assert_eq!(parsed.frontmatter.name.as_deref(), Some("x"));
        assert_eq!(parsed.frontmatter.activation, Activation::OnDemand);
    }
}
