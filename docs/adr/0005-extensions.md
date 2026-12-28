# ADR 0005 — Extensions: declarative manifests only in v1

- Status: Accepted (Phase 0)
- Date: 2026-12-28
- Supersedes: none

## Context

PLAN §3.4 / §4.6: extensions are global, declarative-only in v1
(`extension.json` + contributed skills/context/tool *definitions*),
with sandboxed WASM as the v2 direction. Phase 0 must lock the
`extension.json` schema and evaluate `wasmtime`/`extism` for v2.

## Decision

**v1: declarative manifests only.** Locked `extension.json` schema:

```json
{
  "id": "example-extension",
  "name": "Example Extension",
  "version": "1.0.0",
  "description": "Human-readable description.",
  "enabled": true,
  "contributes": {
    "skills": ["skills/*.md"],
    "context": ["context/*.md"],
    "tools": []
  }
}
```

- `id` (kebab-case, unique, required), `name`, `version`
  (semver), `description` required; `enabled` defaults to `true`.
- `contributes.skills` / `contributes.context` are glob paths
  relative to the extension folder, merged into Phase 4 discovery
  with `source = extension:<id>`. Project skills/context still
  override global by name.
- `contributes.tools` in v1 may only **reference** existing folder
  tools by id (discovery aid); it cannot define executable tools.
  Extensions never execute code — all executable tools live in
  `<global-dir>/tools/` (PLAN §3.16). Invalid manifests are
  skipped with a warning, never a launch failure.
- The schema is forward-compatible: v2 adds an optional
  `"runtime": { "kind": "wasm", "component": "…", "abi": 1 }`
  block without breaking v1 manifests.

## WASM evaluation (v2 direction)

- `wasmtime` directly: full control, but the harness owns the
  WASI/host-function surface — more code, more edge cases.
- `extism`: PDK-style host SDK + prebuilt runtimes, faster to
  prototype, but adds a runtime dependency and a narrower host API.
- **Recommendation (not decided for v1):** evaluate `extism`
  first for v2 because it shortens time-to-first-sandboxed-tool,
  falling back to raw `wasmtime` if its host-function model
  cannot express the tool stdin/stdout protocol. Native dynamic
  libraries remain rejected outright (PLAN §4.6).
- No WASM dependency is taken in Phase 1–9; the manifest schema
  above is the only Phase 0 commitment.

## Consequences

- Phase 10 `extensions` crate is small: scan, validate, list,
  enable/disable (persisted), contribution merging.
- Extension authors can ship skills/context today without any
  Rust or WASM toolchain.
