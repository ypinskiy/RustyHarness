//! `glob` — match files against a glob pattern inside the workspace.

use std::path::{Component, Path};

use builtin_tools::{confine, run, workspace_root};

use serde::Deserialize;

#[derive(Deserialize)]

struct Args {
    pattern: String,

    #[serde(default = "default_path")]
    path: String,
}

fn default_path() -> String {
    ".".to_string()
}

const MAX_RESULTS: usize = 500;

fn main() {
    run::<Args, _>(|args| {
        let workspace = workspace_root();

        let base = confine(&workspace, &args.path)?;
        let pattern_path = Path::new(&args.pattern);
        if pattern_path.is_absolute()
            || pattern_path.components().any(|component| {
                matches!(
                    component,
                    Component::ParentDir | Component::RootDir | Component::Prefix(_)
                )
            })
        {
            return Err("glob pattern must be relative and contain no `..`".to_string());
        }

        let full_pattern = base.join(&args.pattern);

        let pattern_str = full_pattern.to_string_lossy().into_owned();

        let mut matches: Vec<String> = Vec::new();
        let canonical_workspace = workspace.canonicalize().unwrap_or(workspace.clone());

        for entry in glob::glob(&pattern_str).map_err(|e| format!("invalid glob: {e}"))? {
            let Ok(path) = entry else { continue };
            let Ok(canonical_path) = path.canonicalize() else {
                continue;
            };
            if !canonical_path.starts_with(&canonical_workspace) {
                continue;
            }

            let relative = path
                .strip_prefix(&workspace)
                .map_or_else(
                    |_| path.to_string_lossy().into_owned(),
                    |p| p.to_string_lossy().into_owned(),
                )
                .replace('\\', "/");

            matches.push(relative);

            if matches.len() >= MAX_RESULTS {
                break;
            }
        }

        matches.sort();

        let mut out = matches.join("\n");

        if matches.len() >= MAX_RESULTS {
            let _ = std::fmt::Write::write_fmt(
                &mut out,
                format_args!("\n\u{2026} [results capped at {MAX_RESULTS}]"),
            );
        }

        Ok((out, false))
    });
}
