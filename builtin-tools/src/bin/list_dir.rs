//! `list_dir` — sorted directory listing (directories suffixed `/`).

use builtin_tools::{confine, run, workspace_root};
use serde::Deserialize;

#[derive(Deserialize)]
struct Args {
    #[serde(default = "default_path")]
    path: String,
    #[serde(default)]
    include_hidden: bool,
}

fn default_path() -> String {
    ".".to_string()
}

fn main() {
    run::<Args, _>(|args| {
        let workspace = workspace_root();
        let full = confine(&workspace, &args.path)?;
        let mut entries: Vec<String> = Vec::new();
        for entry in
            std::fs::read_dir(&full).map_err(|e| format!("cannot list {}: {e}", args.path))?
        {
            let entry = entry.map_err(|e| format!("reading directory entry: {e}"))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if !args.include_hidden && name.starts_with('.') {
                continue;
            }
            let suffix = if entry.path().is_dir() { "/" } else { "" };
            entries.push(format!("{name}{suffix}"));
        }
        entries.sort();
        Ok((entries.join("\n"), false))
    });
}
