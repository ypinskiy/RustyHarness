# Built-in tools

The seeded tools ship as **native Rust helper binaries**, one
`tool.json` manifest per tool (ADR 0008, PLAN §4.9). They are
ordinary folder tools once seeded into `<global-dir>/tools/` —
editable, deletable, and restorable like any user tool.

## Build + stage

```sh
cargo build -p builtin-tools --release
python builtin-tools/stage.py --release
```

This produces `builtin-tools/dist/<tool>/` containing the binary
and a platform-correct `tool.json` (the `executable` field is
rewritten to `./<tool>.exe` on Windows). The app seeds these
folders on first launch (see `tools::seed`); Phase 11 bundling
packages `dist/` with the installer.

## Tools

| Tool | Side effects | What it does |
|---|---|---|
| `read` | read-only | Read a file, optional 1-based line range |
| `list_dir` | read-only | Sorted directory listing (`/` suffix for dirs) |
| `grep` | read-only | Recursive regex search, capped results |
| `glob` | read-only | Glob matching inside the workspace |
| `write` | mutating | Create/overwrite a file |
| `edit` | mutating | Exact-match replace; errors if missing or not unique |
| `shell` | mutating | Run a command in the workspace, captured output |

All tools read JSON arguments on stdin, print
`{ "content", "is_error" }` JSON on stdout, and confine paths to
`RUSTYHARNESS_WORKSPACE` (absolute paths and `..` are rejected).
