# Authoring tools

Every tool is a folder in the global `tools/` directory (ADR 0008).
There is no plugin API and no build step: a tool is a manifest plus
an executable. Built-ins (read, write, edit, glob, grep, list_dir,
shell) are seeded there on first launch and are just as editable,
deletable, and restorable as custom tools.

## Manifest: `tool.json`

```json
{
  "id": "word-count",
  "name": "word_count",
  "version": "1.0.0",
  "description": "Count lines, words, and bytes in a text file.",
  "executable": "./word-count.py",
  "args_schema": {
    "type": "object",
    "properties": { "path": { "type": "string" } },
    "required": ["path"]
  },
  "side_effects": "read-only",
  "timeout_seconds": 30,
  "builtin": false
}
```

- `side_effects`: `read-only` (no approval, parallel batching) or
  `mutating` (approval prompt before execution).
- Arguments are validated against `args_schema` (JSON Schema
  subset) before execution; invalid calls never reach the tool.

## Protocol

The harness runs the executable with the workspace as CWD, passing
arguments as a JSON object on **stdin** and reading a JSON object
on **stdout**:

```json
{ "content": "output text", "is_error": false }
```

Environment: `RUSTYHARNESS_WORKSPACE` (the workspace root),
`RUSTYHARNESS_TOOL_TIMEOUT` (seconds). Tools must stay inside the
workspace: absolute paths and `..` traversal are the harness's
responsibility to reject, but well-behaved tools check too (see the
sample below).

`.py` tools run via `python`; `.sh` via `sh`; other files are
executed directly (make them executable on Unix).

## Sample: `word_count`

See `docs/examples/tools/word-count/` — install with:

```sh
cp -r docs/examples/tools/word-count <global-dir>/tools/
# restart RustyHarness; discovery picks it up at launch
```

Then ask the agent: "How many words are in README.md?"

## Lifecycle

- Discovery happens **only at launch** — adding, editing, or
  removing a tool folder requires a restart (Settings → Tools
  shows the restart notice and validation errors).
- Enable/disable toggles take effect immediately.
- **Restore built-in** re-seeds a deleted or modified built-in.
- Tool versions are recorded per call; resuming a session warns
  when a tool changed version, was disabled, or was removed.
