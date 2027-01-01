//! `grep` — recursive regex search, capped results.

use builtin_tools::{MAX_TEXT_FILE_BYTES, confine, run, workspace_root};

use serde::Deserialize;

#[derive(Deserialize)]

struct Args {
    pattern: String,

    #[serde(default = "default_path")]
    path: String,

    #[serde(default = "default_max")]
    max_results: usize,
}

fn default_path() -> String {
    ".".to_string()
}

const fn default_max() -> usize {
    100
}

fn main() {
    run::<Args, _>(|args| {
        let workspace = workspace_root();

        let root = confine(&workspace, &args.path)?;

        let regex = regex::Regex::new(&args.pattern)
            .map_err(|e| format!("invalid regex {:?}: {e}", args.pattern))?;

        let mut hits: Vec<String> = Vec::new();

        collect(&root, &root, &regex, &mut hits, args.max_results);

        let capped = hits.len() >= args.max_results;

        let mut out = hits.join("\n");

        if capped {
            let _ = std::fmt::Write::write_fmt(
                &mut out,
                format_args!("\n\u{2026} [results capped at {}]", args.max_results),
            );
        }

        Ok((out, false))
    });
}

fn collect(
    root: &std::path::Path,

    dir: &std::path::Path,

    regex: &regex::Regex,

    hits: &mut Vec<String>,

    max: usize,
) {
    if hits.len() >= max {
        return;
    }

    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };

    let mut paths: Vec<std::path::PathBuf> =
        entries.filter_map(Result::ok).map(|e| e.path()).collect();

    paths.sort();

    for path in paths {
        if hits.len() >= max {
            return;
        }

        let name = path
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
        let Ok(metadata) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if metadata.file_type().is_symlink() {
            continue;
        }

        if metadata.is_dir() {
            if !name || path.file_name().is_some_and(|n| n == ".git") {
                collect(root, &path, regex, hits, max);
            }
        } else if metadata.is_file() && !name {
            search_file(root, &path, regex, hits, max);
        }
    }
}

fn search_file(
    root: &std::path::Path,

    path: &std::path::Path,

    regex: &regex::Regex,

    hits: &mut Vec<String>,

    max: usize,
) {
    let Ok(metadata) = std::fs::metadata(path) else {
        return;
    };
    if metadata.len() > MAX_TEXT_FILE_BYTES {
        return;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };

    if bytes.contains(&0) {
        return; // binary
    }

    let Ok(text) = std::str::from_utf8(&bytes) else {
        return;
    };

    let relative = path
        .strip_prefix(root)
        .map_or_else(
            |_| path.to_string_lossy().into_owned(),
            |p| p.to_string_lossy().into_owned(),
        )
        .replace('\\', "/");

    for (index, line) in text.lines().enumerate() {
        if hits.len() >= max {
            return;
        }

        if regex.is_match(line) {
            hits.push(format!("{relative}:{}: {line}", index + 1));
        }
    }
}
