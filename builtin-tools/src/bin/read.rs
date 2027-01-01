//! `read` — read a workspace file, optionally a 1-based line range.

use builtin_tools::{confine, read_text_file, run, workspace_root};
use serde::Deserialize;

#[derive(Deserialize)]
struct Args {
    path: String,
    start_line: Option<usize>,
    end_line: Option<usize>,
}

fn main() {
    run::<Args, _>(|args| {
        let workspace = workspace_root();
        let full = confine(&workspace, &args.path)?;
        let content =
            read_text_file(&full).map_err(|e| format!("cannot read {}: {e}", args.path))?;
        let lines: Vec<&str> = content.lines().collect();
        if lines.is_empty() && args.start_line.is_none() && args.end_line.is_none() {
            return Ok((String::new(), false));
        }
        let start = args.start_line.unwrap_or(1);
        let end = args.end_line.unwrap_or(lines.len());
        if start == 0 || start > lines.len() || end < start || end > lines.len() {
            return Err(format!(
                "invalid line range {start}..{end} for {} ({} lines)",
                args.path,
                lines.len()
            ));
        }
        Ok((lines[start - 1..end].join("\n"), false))
    });
}
