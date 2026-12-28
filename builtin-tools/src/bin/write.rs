//! `write` — create or overwrite a workspace file.

use builtin_tools::{confine, run, workspace_root};
use serde::Deserialize;

#[derive(Deserialize)]
struct Args {
    path: String,
    content: String,
}

fn main() {
    run::<Args, _>(|args| {
        let workspace = workspace_root();
        let full = confine(&workspace, &args.path)?;
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create parent directory: {e}"))?;
        }
        std::fs::write(&full, &args.content)
            .map_err(|e| format!("cannot write {}: {e}", args.path))?;
        Ok((
            format!("Wrote {} ({} bytes)", args.path, args.content.len()),
            false,
        ))
    });
}
