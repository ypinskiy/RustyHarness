# Example tools

Drop-in tools for the global tools folder (`<global-dir>/tools/`).
Copy a folder there and restart the app — launch-time discovery
picks it up (no watcher, no rebuild; see ADR 0008).

## word_count

Counts lines, words, and bytes in a text file. Read-only, so it
runs without approval. Requires `python` on PATH (`.py` tools run
via `python`).

```sh
cp -r docs/examples/tools/word-count "$APPDATA/RustyHarness/data/tools/"
# restart RustyHarness, then ask the agent to count words in a file
```

## Writing your own tool

A tool is a folder with a `tool.json` manifest and an executable:

- **Manifest** (`tool.json`): `id` (must match the folder name),
  `name` (snake_case, what the model calls), `version`,
  `description`, `executable` (relative, inside the folder),
  `args_schema` (JSON Schema), optional `side_effects`
  (`read-only` or `mutating`, default `mutating`), optional
  `timeout_seconds` (default 60).
- **Protocol**: the harness writes the call arguments as a JSON
  object to stdin and reads stdout — either JSON
  `{ "content": "...", "is_error": false }` or plain text
  (treated as successful content). Non-zero exit becomes a tool
  error.
- **Environment**: sanitized (`env_clear` + allowlist) plus
  `RUSTYHARNESS_WORKSPACE` and `RUSTYHARNESS_TOOL_ID`; the
  workspace is the working directory. Never inherit secrets.
- **Safety**: confine paths to `RUSTYHARNESS_WORKSPACE` and
  reject `..` traversal yourself — the harness passes the root,
  it does not police paths.
- **Interpreters**: `.bat`/`.cmd` via `cmd /C`, `.ps1` via
  PowerShell, `.py` via `python`, `.sh` via `sh`, anything else
  must be directly executable.
