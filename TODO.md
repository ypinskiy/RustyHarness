# RustyHarness — TODO

Ordered build checklist. Work top to bottom; each phase gates the next
unless noted. Check items off as they land. `PLAN.md` is the design
reference; this file is the execution order.

**Conventions**

- Every feature: implementation + tests + a manual QA pass (listed at
  the end of its phase).
- Prefer small commits per item; run `cargo fmt` + `cargo clippy
  --all-targets -- -D warnings` + `cargo test` before moving on.
- Record every decision gate outcome as an ADR in `docs/adr/`.
- Environment facts at kickoff (2025/2026-12-26, Windows host):
  `git` 2.47 and Node 26 + npm present; **no `cargo`/`rustc` installed
  yet** — Phase 0 installs it.

---

## Phase 0 — Environment & investigation (spikes before real code)

- [x] Install Rust via rustup (stable); verify `rustc --version`,
      `cargo --version`. Install `git` hooks / set `core.autocrlf`
      expectations for Windows.
- [x] Install Node toolchain pin: add `frontend/.nvmrc` / `package.json`
      `engines`; verify `node --version` / `npm --version`.
- [x] `git init` the repo; add `.gitignore` (`target/`, `node_modules/`,
      `dist/`, OS junk); first commit of `PLAN.md` + `TODO.md`.
- [x] **Spike: Tauri 2 vs egui.** Build a minimal Tauri app (window +
      one invoke round-trip) and, only if time permits, an egui hello
      world. Decide the shell; write `docs/adr/0001-shell.md`.
- [x] **Spike: OpenAI-compatible streaming.** Against a local server
      (LM Studio or Ollama) and, if available, one cloud endpoint, capture
      raw SSE for: plain text, `reasoning_content`/`reasoning` deltas,
      `tool_calls` deltas, finish reasons, and error bodies. Save fixtures
      under `crates/provider/tests/fixtures/`.
- [x] **Spike: thinking-level parameters.** Confirm which request fields
      each endpoint accepts (`reasoning_effort`, `reasoning.effort`,
      `think`, `enable_thinking`, …) and which are rejected when unknown.
      Record the per-provider mapping table in `docs/adr/0002-thinking-levels.md`.
- [x] **Spike: git2 vs git CLI.** Try building a crate using `git2`
      (vendored libgit2) on this Windows host; if it fails or is painful,
      default to shelling out to `git`. Write `docs/adr/0003-git-backend.md`.
- [x] **Spike: API key storage.** Test the `keyring` crate against
      Windows Credential Manager (add/read/delete, app restart). Fallback
      plan: config file with restricted ACLs. Write `docs/adr/0004-secrets.md`.
- [x] **Spike: skill activation.** Decide `load_skill` on-demand vs
      always-inject vs keyword triggers (PLAN §9.1). Write ADR.
- [x] **Spike: extensions.** Confirm v1 = declarative manifests only;
      evaluate `wasmtime`/`extism` for the v2 WASM direction. Write
      `docs/adr/0005-extensions.md`. Lock the `extension.json` schema.
- [x] **Spike: tools (all folder-based).** Decide the execution model
      for tools in the global tools folder (PLAN §3.16/§4.9):
      subprocess with stdin-JSON (recommended) vs WASM components vs
      script runtimes (PLAN §9.10). Decide how seeded built-ins are
      built (native Rust helper binaries from `builtin-tools/` vs
      scripts, PLAN §9.11) and the seeding scheme (installer + first
      launch, `.seeded.json`, never overwrite, restore). Lock the
      `tool.json` schema (fields in PLAN §5.5), the stdin/stdout
      protocol, and Windows interpreter handling for `.bat`/`.cmd`/
      `.ps1`. Confirm launch-only scan (no watcher) and the single
      exception: `load_skill` stays harness-internal. Write
      `docs/adr/0008-tools.md`.
- [x] **Spike: compaction.** Decide: token-counting approach (provider
      `usage` vs `chars / 4` estimate vs real tokenizer — PLAN §9.8),
      where context-window size comes from when `/models` omits it, what
      the summary must preserve (PLAN §9.7), and archive-vs-delete
      (default: archive in `archived_messages`, PLAN §4.7). Write
      `docs/adr/0006-compaction.md` and draft the versioned compaction
      prompt (preservation sections + output cap).
- [x] **Decision: elapsed-time timing.** Confirm backend is the single
      source of truth: `started_at`/`finished_at` (UTC) + `duration_ms`
      stamped server-side per block; frontend only ticks live from
      `started_at`. Record in `docs/adr/0007-elapsed-times.md`.
- [x] **Spike: MCP.** Decide `rmcp` crate vs hand-rolled JSON-RPC and
      stdio vs Streamable HTTP priority (PLAN §9.14). Write
      `docs/adr/0009-mcp.md`.
- [x] **Spike: checkpoints.** Decide capture format for undo (PLAN
      §3.34/§4.10): git patch + untracked copies vs pre-images only;
      conflict-detection approach for non-git workspaces (PLAN §9.13).
      Write `docs/adr/0010-checkpoints.md`.
- [x] **Spike: diagnostics auto-detection.** Decide check commands per
      project type (`cargo check`, `npm run build`/`tsc`, `pytest`, …)
      and timing (after each mutating batch vs turn end, PLAN §9.12).
      Write `docs/adr/0011-diagnostics.md`.
- [x] **Decision: project files.** Confirm seeding/ownership rules
      (PLAN §3.17): `.rustyharness/` location, `.gitignore` contents,
      PROJECT.md seeding from README, and approval exemption for
      harness-owned files. Write `docs/adr/0012-project-files.md`.
- [x] Confirm global-dir resolution strategy with the `directories`
      crate on Windows/macOS/Linux (PLAN §5.1); note it in an ADR.
- [x] Set up local dev providers for manual QA: LM Studio or Ollama
      running an OpenAI-compatible endpoint; record URLs/models in
      `docs/dev-setup.md` (no keys committed).

## Phase 1 — Workspace skeleton (M1)

- [x] Create Cargo workspace (`Cargo.toml`) with crates: `harness-core`,
      `provider`, `tools`, `store`, `skills`, `git`, `extensions`,
      `mcp` (PLAN §2). Use workspace-level `lints` and shared deps.
- [x] Create `src-tauri/` Tauri 2 shell: window, one health-check
      command, `cargo tauri dev` runs and shows a placeholder UI.
- [x] Create `frontend/` React 19 + Vite + TypeScript + Tailwind v4;
      `npm run dev` + `npm run build` pass.
- [x] Shared error type + `thiserror`; structured logging (`tracing` +
      file subscriber under `<global-dir>/logs/`).
- [x] Path helpers: resolve global dir, workspace `.rustyharness/`,
      sessions dir, and the global `tools/` dir; create dirs lazily
      with correct error messages.
- [x] CI: GitHub Actions job — `cargo fmt --check`, `clippy -D
      warnings`, `cargo test`, frontend lint + tests + build on
      Windows/macOS/Linux.
- [ ] **QA:** `cargo tauri dev` launches; CI green on all three OSes.

## Phase 2 — Provider layer (headless, no UI yet)

- [x] Define `provider` types: `ProviderConfig`, `ModelInfo`,
      `ChatRequest`, `ChatChunk` (text / reasoning / tool-call deltas /
      finish / error), `ThinkingLevel` enum (`Off/Low/Medium/High/Max`).
- [x] `ChatProvider` trait: `list_models`, `test_connection`,
      `chat_stream` (async, `reqwest` + SSE parsing).
- [x] Implement `OpenAiCompatibleProvider`: `GET /models`,
      `POST /chat/completions` with `stream: true`, tool definitions,
      header injection.
- [x] Thinking-level → request-param translation table (from ADR 0002);
      **omit** unknown fields. Unit tests per mapping.
- [x] Capture context-window size on `ModelInfo` (`context_window`,
      from `/models` when reported, else `None`) and provider usage
      (`prompt_tokens`/`completion_tokens`) on the stream-finish chunk —
      both feed compaction's estimate (PLAN §4.7). Tests with fixtures
      that do and do not include them.
- [x] Capability probing at select time (PLAN §3.26):
      `ModelCapabilities { context_window, max_output_tokens,
      supports_tools, supports_reasoning, supports_vision }` on
      `ModelInfo`; infer from `/models` metadata, cache in config,
      optional lightweight probe request when unknown; failures never
      block selection and Settings overrides always win. Aggregate
      usage per request into per-turn token records (§3.24). Tests
      with fixtures that do/don't report capabilities.
- [x] Handle: partial JSON tool-call deltas (reassemble by `index`),
      `reasoning_content` and `reasoning` delta shapes, non-2xx errors,
      mid-stream disconnects (surface as typed error, keep partial text).
- [x] Mock HTTP server tests (wiremock or similar) using Phase 0
      fixtures: text, reasoning, tool calls, malformed chunks, HTTP 401.
- [x] **QA:** integration test drives a full streamed completion with a
      tool call against the mock server.

## Phase 3 — Harness core: agent loop + tool registry interface

> Completed 2026-12-28. Loop is headless-testable via `run_turn` with a
> scripted provider; QA example: `cargo run -p harness-core --example headless_demo`.
> Approval UX decision recorded in ADR 0014. Compaction hook, checkpoint/
> diagnostics/steer/ask_user hooks are in place with no-op defaults;
> real implementations land in Phases 6/8/9.5. Arg validation is a
> `Tool::validate_args` hook (JSON Schema enforcement in Phase 3.5).


- [x] Define message/block model in `harness-core` (PLAN §5.3):
      `Message { role, blocks }`, blocks: `text`, `thinking`,
      `tool_call`, `tool_result`. Serialize/deserialize tests.
- [x] Tool registry + trait: name, JSON-schema description, execute
      returning text result + status + duration. The registry holds
      whatever the launch-time folder scan found — the harness has no
      hard-coded tool list. Only exception: `load_skill`, implemented
      in `harness-core` because it reads the in-memory skills registry
      (PLAN §3.16). All file/shell tools are folder tools (Phase 3.5).
- [x] Path safety is each tool's responsibility: the harness passes
      the workspace as cwd + `RUSTYHARNESS_WORKSPACE` and does not
      special-case any tool; every tool (seeded or user-added) must
      resolve paths against it and reject `..` traversal (PLAN §4.5).
      Tests use a fake tool to prove the harness itself adds no
      special-casing.
- [x] Permission model is manifest-driven: `side_effects:
      "read-only"` tools auto-run; `mutating` (the default) tools
      require approval (once / session / deny); denials recorded as
      tool results. Decision on inline approve/deny vs modal
      (PLAN §9.5).
- [x] Agent loop (PLAN §4.2): build context (skills/context +
      PROJECT.md/SCRATCH.md + attachments) → stream → validate args →
      approve → execute read-only batch in parallel / mutating calls
      sequentially → diagnostics pass → append `role: "tool"` results →
      repeat until stop or turn cap → verification gate → final answer.
      Cancellation token checked between chunks and tool batches.
- [x] Loop hooks (implemented here, wired to real subsystems later):
      checkpoint before the first mutating call of a turn (§3.34);
      `ask_user` internal tool that pauses the run and resumes with
      the answer as a tool result (§3.18, one pending at a time, pause
      time counts as idle); steer injection between batches (§3.33);
      system-prompt instructions to maintain TODO.md / SCRATCH.md /
      PROJECT.md (§3.17).
- [x] Elapsed-time instrumentation (PLAN §4.8): stamp `started_at` /
      `finished_at` / `duration_ms` on every timed block — thinking,
      text, and tool calls — measured with `Instant`, persisted with
      the block. Streaming events carry `started_at` so the frontend
      can tick live; the final event carries the authoritative
      `duration_ms`. Tests: durations are set on success, failure, and
      cancellation.
- [x] Compaction hook point: check before each model request whether
      the context estimate crosses the configured threshold; no-op
      (return "not needed") until the engine lands in Phase 9.5, but
      the check must already be in the loop, not bolted on later.
- [x] System-prompt builder: base instructions + context files +
      always-on skills + PROJECT.md/SCRATCH.md + harness-file duties
      (plumbing for Phase 4; stub sources now).
- [x] Tests: loop with mock provider + temp workspace — read file,
      edit file, run shell, tool error recovery, cancellation mid-stream.
- [x] **QA:** headless example binary runs a scripted task end-to-end.

