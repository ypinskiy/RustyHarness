//! `edit` — exact-match replacement; errors when the pattern is
//! missing or not unique.

use builtin_tools::{confine, read_text_file, run, workspace_root};
use serde::Deserialize;

#[derive(Deserialize)]
struct Args {
    path: String,
    old_text: String,
    new_text: String,
}

fn main() {
    run::<Args, _>(|args| {
        let workspace = workspace_root();
        let full = confine(&workspace, &args.path)?;
        let mut content =
            read_text_file(&full).map_err(|e| format!("cannot read {}: {e}", args.path))?;
        let occurrences = content.matches(&args.old_text).count();
        match occurrences {
            0 => Err(format!("pattern not found in {}", args.path)),
            1 => {
                content = content.replacen(&args.old_text, &args.new_text, 1);
                std::fs::write(&full, content)
                    .map_err(|e| format!("cannot write {}: {e}", args.path))?;
                Ok((format!("Edited {}", args.path), false))
            }
            n => Err(format!(
                "pattern occurs {n} times in {}; edit requires a unique match",
                args.path
            )),
        }
    });
}
