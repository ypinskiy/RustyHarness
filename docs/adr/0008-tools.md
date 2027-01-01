# ADR 0008 — Tools: folder-based subprocesses with stdin-JSON

- Status: Accepted (Phase 0)
- Date: 2026-12-28
- Supersedes: none

## Context

PLAN §3.16 / §4.9 / §5.5: every tool — including `read`, `edit`,
`write`, `shell` — is a folder in the global `tools/` directory,
loaded the same way. Phase 0 decides the execution model
(subprocess stdin-JSON vs WASM components vs script runtimes),
how seeded built-ins are built, the seeding scheme, the locked
`tool.json` schema, the stdin/stdout protocol, Windows
interpreter handling, scan timing, and the one harness-internal
exception.

## Decision

**Execution: subprocess with JSON on stdin** (PLAN §4.9 default).
WASM-component tools are a future drop-in replacement behind the
same registry/protocol, not a v1 concern. The harness binary
contains no tool implementations.

**Seeded built-ins: native Rust helper binaries** built from
`builtin-tools/` (one binary + `tool.json` per tool: `read`,
`list_dir`, `grep`, `glob`, `write`, `edit`, `shell`). No
Python/Node runtime dependency for shipped tools. User-added
tools may be scripts (see interpreter table below).

**Seeding:** installer copies bundled folders into
`<global-dir>/tools/` when it can resolve the global directory;
the app seeds on first launch if not already done. A
`<global-dir>/tools/.seeded.json` record (`seeded_version`,
`ids`) makes it idempotent: existing folders are never
overwritten, updates add only ids not yet recorded, deleting a
folder never triggers a re-seed. "Restore built-in" re-copies a
single seeded folder explicitly.

**Launch-only scan.** The folder is scanned and validated once
at startup, before the first agent run, in sorted order. No
watcher, no re-scan. Settings → Tools states this explicitly.

**Internal exceptions:** `load_skill`, `ask_user`, and `todo` stay
harness-internal Rust tools — they use in-memory registries, UI channels,
or session-branch state and cannot be folders. The `todo` tool ports Pi's
`extensions/todo.ts` read/write interface and persists snapshots in
tool-result details.

## Locked `tool.json` schema

```json
{
  "id": "word-count",
  "name": "word_count",
  "version": "1.0.0",
  "description": "Count words and lines in a text file.",
  "executable": "./word-count.py",
  "args_schema": { "type": "object",
                   "properties": { "path": { "type": "string" } },
                   "required": ["path"] },
  "side_effects": "read-only",
  "timeout_seconds": 30,
  "builtin": false
}
```

- Required: `id`, `name`, `version`, `description`,
  `executable`, `args_schema`. `id` must match the folder name;
  `executable` must be relative and stay inside its tool folder
  (no absolute paths, no `..`).
- Optional: `side_effects` (`"read-only"` | `"mutating"`,
  **default `"mutating"`** — approval required), `timeout_seconds`
  (default 60), `builtin` (provenance only, default `false`).
- `args_schema` must parse as JSON Schema; invalid manifests are
  skipped with a recorded error, never a launch failure.
- Duplicate `id` or `name`: first in sorted order wins; later
  ones are rejected and reported.

## Protocol

- Harness → tool: the tool-call arguments as a JSON object on
  stdin.
- Tool → harness: stdout JSON `{ "content": "…", "is_error":
  false }` or plain text (treated as successful content).
  Non-zero exit or unparseable output becomes a tool error
  result, never a harness crash.
- Environment: `env_clear()` + fixed allowlist (`PATH`,
  `HOME`/`USERPROFILE`, `SYSTEMROOT`, `TEMP`/`TMP`, `LANG`,
  …) plus `RUSTYHARNESS_WORKSPACE` and `RUSTYHARNESS_TOOL_ID`.
  Provider API keys are never inherited. Workspace is cwd.
  Timeout kills the child.
- Arguments are validated against `args_schema` before spawning;
  output is truncated head-and-tail (default 200 lines / 32 KiB).

## Windows interpreter handling

| Extension | How it is launched |
|---|---|
| `.exe` (and extensionless Unix executables) | Directly |
| `.bat`, `.cmd` | `cmd /C <file>` |
| `.ps1` | `powershell -NoProfile -ExecutionPolicy Bypass -File <file>` |
| `.py` | `python <file>` (resolved via `PATH`) — needed for the PLAN §5.5 `word-count.py` example; script tools must not assume a shebang on Windows |
| `.sh` | Unix only: via the file's shebang / `sh` if executable bit set |

## Consequences

- Phase 3.5 builds `builtin-tools/`, the seeding/discovery/
  validation layer, and the subprocess executor. Every tool,
  seeded or custom, goes through identical validation,
  approval, truncation, elapsed-time, and version-recording.
- Path safety is each tool's responsibility: resolve against
  `RUSTYHARNESS_WORKSPACE`, reject `..` traversal (PLAN §4.5).
