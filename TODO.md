# RustyHarness — TODO

Ordered build checklist. Work top to bottom; each phase gates the next
unless noted. Check items off as they land. `PLAN.md` is the design
reference; this file is the execution order.

## Commit and push — current

- [x] Review and stage the completed review fixes and Pi-compatible todo tool.
- [x] Create a commit on `main`.
- [x] Push `main` to `origin` and verify the working tree is clean.

## Todo tool — current

- [x] Inspect Pi's `extensions/todo.ts` and RustyHarness's tool/session architecture.
- [x] Add the Pi-compatible `todo` read/write tool, schema, defaults, and validation.
- [x] Persist todo snapshots in tool-result details and restore them across reloads, compaction, and forks.
- [x] Add unit and agent-loop regression tests for todo behavior and persistence.
- [x] Update `PLAN.md`/`README.md` and run formatting, lint, tests, and builds.

  Todo validation passed: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test --workspace`, frontend lint/tests/build, and `git diff --check`.

## Code review — current pass

- [x] Inventory the workspace, source layout, and available validation commands.
- [x] Review the Rust backend for correctness, security, and reliability bugs.
- [x] Review the React/TypeScript frontend for correctness, accessibility, and performance issues.
- [x] Run available formatting, lint, test, and build checks; record results.

  Validation on this host: `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test --workspace` passed; frontend `npm test` (18 files/56 tests), `npm run lint`, and `npm run build` passed. Initial npm invocations from the repository root were corrected by running them in `frontend/`.
- [x] Consolidate findings into prioritized bugs, improvements, and feature opportunities with file/line references (see `PLAN.md` §10).
- [x] Synchronize `PLAN.md`, `README.md`, and this checklist with the review outcome.

## Bug-fix pass — current

- [x] Fix workspace routing in `send_message` and add regression coverage.
- [x] Harden project/context/skill and recursive-grep path confinement; add symlink tests.
- [x] Surface incomplete streamed tool calls instead of dropping them; add provider/loop tests.
- [x] Correct checkpoint timing and mutation accounting; add agent-loop tests.
- [x] Persist and validate `ask_user` tool calls; add loop/UI coverage.
- [x] Make session forks point-in-time and preserve transcript statistics; add store tests.
- [x] Fix MCP health reporting, child cleanup, and workspace context; add tests.
- [x] Correct context precedence and surface context overflow; add skills/prompt tests.
- [x] Harden provider finish handling, timeouts, and request compatibility; add provider tests.
- [x] Protect credentials/config and clean up provider/session resources; add tests.
- [x] Fix empty reads, initial staged diffs, checkpoint deletion, approval timers, and session/UI state; add tests.
- [x] Run formatting, lint, tests, and builds; synchronize `PLAN.md`, `README.md`, and `TODO.md`.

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

## Phase 3.5 — Tool folders: seeded built-ins, discovery & execution

> Implementation complete 2026-12-28: builtin-tools/ (7 native binaries +
> staged dist/ via stage.py), tools discovery/seeding/subprocess
> executor, sample word_count tool. QA automated equivalents pass
> (seed/discover/subprocess/loop tests); the QA bullet's Settings-UI
> steps (restore from Settings -> Tools) remain for Phase 9.


- [x] Build `builtin-tools/`: one small native binary + `tool.json`
      per seeded tool — `read` (line ranges), `list_dir`, `grep`
      (regex, capped results), `glob`, `write` (create/overwrite),
      `edit` (exact-match, error if not unique), `shell` (workspace
      cwd, captured stdout/stderr caps) — all enforcing workspace-root
      confinement via `RUSTYHARNESS_WORKSPACE`. Seeded manifests carry
      `"builtin": true` (provenance only). Stage the folders for
      bundling with the app.
- [x] Seeding (PLAN §4.9): installer copies bundled folders into
      `<global-dir>/tools/` when it can resolve the global directory;
      the app seeds on first launch if not already done. Write
      `<global-dir>/tools/.seeded.json` (seeded version + ids); never
      overwrite an existing folder, only add ids not yet recorded on
      update; deleting a folder never triggers a re-seed. Provide a
      "restore built-in" action that re-copies a single seeded folder.
- [x] Launch-time discovery (PLAN §3.16, §4.9): scan
      `<global-dir>/tools/*/` once at startup, before the first agent
      run; sorted order; seeded and user-added tools through exactly
      the same code path; one in-memory registry snapshot for the
      process lifetime — no watcher, no re-scan. Expose a startup
      report (loaded tools + per-tool errors) for the Settings → Tools
      tab and logs.
- [x] `tool.json` validation: required fields, `id` matches folder
      name, `args_schema` parses as JSON Schema, `executable` exists
      and stays inside its tool folder (no absolute paths / `..`).
      Invalid tools are skipped with a recorded error — launch never
      fails because of a bad tool.
- [x] Registry merge: no built-in priority — if two folders declare
      the same `id` or `name`, the first in sorted order wins and the
      later one is rejected and reported; the model never sees a
      duplicate name.
- [x] Subprocess execution implementing the `Tool` trait: workspace as
      cwd, arguments as JSON on stdin, stdout JSON
      `{ "content", "is_error" }` or plain text; non-zero exit or bad
      output becomes a tool error result, not a crash. `.bat`/`.cmd` /
      `.ps1` run via their platform interpreter; other files must be
      directly executable.
- [x] Isolation & permissions: `env_clear()` + fixed allowlist +
      `RUSTYHARNESS_WORKSPACE` / `RUSTYHARNESS_TOOL_ID` (never inherit
      provider API keys); `timeout_seconds` (default 60) kills the
      child; `side_effects` defaults to `mutating` (approval required),
      `read-only` opts out.
- [x] Execution correctness (PLAN §3.25): validate tool-call
      arguments against `args_schema` (JSON Schema) before spawning —
      invalid args return a structured error naming the failing field
      and the tool never runs; truncate oversized output head-and-tail
      with a `… [N lines omitted] …` marker (default 200 lines / 32 KiB,
      configurable); record `tool_version` from the manifest on every
      `tool_call` block (§3.32). Tests: invalid args, truncation
      counts, version recording.
- [x] Ship a sample custom tool under `docs/examples/tools/` (e.g. a
      read-only `word_count` script) and document it.
- [x] Tests: seeding (first launch, no overwrite of edited folders,
      new ids only on update, restore), valid load, invalid manifest
      skipped, duplicate id/name (first sorted wins), stdin/stdout
      protocol, env sanitization, timeout, approval tier by
      `side_effects`; unit tests for each seeded tool binary against
      a temp workspace.
- [ ] **QA:** fresh profile gets all seeded tools on first launch;
      edit a seeded tool's folder and confirm the change applies after
      restart; delete one and restore it from Settings → Tools; drop
      the sample custom tool in and drive it from a mock provider
      through the agent loop; confirm nothing is picked up without a
      restart and that a deliberately broken manifest only produces a
      warning.

## Phase 3.6 — MCP servers as tools

> Implementation complete 2026-12-28: hand-rolled JSON-RPC 2.0 client
> behind `McpClient` (stdio + Streamable HTTP; ADR 0009 addendum records
> why `rmcp` was set aside). QA partially automated: the agent-loop test
> drives an HTTP MCP server end-to-end; stdio is covered at client level
> via the mock server binary. QA bullet remains for a stdio loop run.


- [x] `mcp` crate: client per ADR 0009 (stdio + Streamable HTTP),
      `initialize` handshake, `list_tools`, `tools/call` over JSON-RPC.
- [x] Launch-time connection: initialize each enabled server from
      `config.toml` `[mcp.servers.*]` (PLAN §5.6) before the first
      agent run; merge discovered tools into the registry as
      `mcp:<server>:<tool>` through the same validation, approval,
      truncation, elapsed, and version-recording pipeline as folder
      tools (§3.31). Connection failure disables only that server and
      is reported — the app still launches.
- [x] Tests against a mock MCP server: tool discovery, call + result
      mapping, invalid args, server failure at launch, enable/disable.
- [ ] **QA:** register a local stdio MCP server and drive one of its
      tools from a mock provider through the agent loop.

## Phase 4 — Skills & context loading

> Implementation complete 2026-12-28: skills crate (frontmatter
> parsing, project-over-global discovery, context loader with
> budget overflow reporting, project-file seeding, notify
> watcher, enable/disable persistence); harness-core glue
> (load_prompt_sources, SkillsProvider, ADR 0012 approval
> exemption in the loop). QA bullet's UI steps (Skills view,
> loaded-context chips, visible reload) remain for Phase 6.


- [x] `skills` crate: scan `<global-dir>/skills/` and
      `<workspace>/.rustyharness/skills/`; parse YAML frontmatter;
      validate (missing name → skip + warn, not crash).
- [x] Precedence: project overrides global by `name`; record source of
      each skill. Duplicate-name reporting in UI.
- [x] Enable/disable per skill, persisted in config; disabled skills
      never injected.
- [x] Context loader: scan `context/` dirs (`.md`/`.txt`), sort by
      filename, global then project, project filename replaces global;
      configurable size cap with overflow reporting.
- [x] Inject into system prompt per Phase 0 activation decision
      (on-demand `load_skill` tool vs always-include vs triggers).
- [x] File watching: reload skills/context on directory change
      (`notify` crate); emit event so UI refreshes "loaded context".
- [x] Harness-managed project files (PLAN §3.17, ADR 0012): seed
      `.rustyharness/TODO.md`, `SCRATCH.md`, `PROJECT.md` on first
      workspace open (PROJECT.md from `README.md` if present, else a
      template; never overwrite existing files) and write
      `.rustyharness/.gitignore` listing exactly the three; watch the
      three files and emit events for live UI updates; parse TODO.md
      checkboxes for strikethrough rendering; inject SCRATCH.md and
      PROJECT.md into the system prompt (size-capped); harness-owned
      edits bypass approval.
- [x] Tests: precedence, frontmatter parsing edge cases, size cap,
      watcher reload, project-file seeding (no overwrite, gitignore
      contents), TODO.md checkbox parsing.
- [ ] **QA:** add a global + a project skill/context; confirm project
      wins and UI shows loaded items; edit a file and see reload.

## Phase 5 — Sessions, persistence & export

> Implementation complete 2026-12-28: store crate (workspace
> registry with stable UUIDs, atomic JSON session files,
> compaction blocks + archived_messages, per-turn records
> with estimated fallback, active/idle stats, tool-version
> snapshots + resume warnings, fork, config.toml + keyring
> with file fallback, Markdown/JSON/JSONL export). QA
> bullet's app-restart and open-the-export exercise
> remains for Phase 6.


- [x] `store` crate: workspace registry (add/remove/rename, last-opened
      persistence) with stable `workspace_id` (UUID stored in registry,
      not derived from path so renames keep sessions).
- [x] Session store: one JSON file per session under
      `<global-dir>/sessions/<workspace_id>/`; atomic write
      (temp + rename); list/new/resume/delete/rename; title auto-
      generation from first user message.
- [x] Compaction state in the session file (PLAN §5.3): `compaction`
      blocks (summary, counts, model, token before/after, timing) and
      `archived_messages` for compacted turns. Persisting/resuming a
      compacted session must restore the summary in-context and the
      archive untouched. Tests: round-trip a compacted session.
- [x] Session stats & versioning (PLAN §3.23/§3.24/§3.32):
      `schema_version` on every session file; persist per-turn token
      usage (provider usage, else labelled estimate) and session
      `active_ms` / `idle_ms` (active = send → turn end minus
      approval/question pause time); record `tool_version` per call and
      a snapshot of versions used, computing resume warnings when a
      tool has changed version / been disabled / removed.
- [x] Fork session (PLAN §3.30): copy messages up to a chosen point
      plus compaction state as of that point into a new session id
      ("Fork of …"); forked session independent thereafter.
- [x] Provider/settings persistence: `config.toml` via `directories`
      crate; API keys via keyring (ADR 0004) with file fallback.
- [x] Export: Markdown (thinking/tool calls and compaction summaries
      as `<details>`, elapsed times underneath each action), JSON
      (full structured, incl. `archived_messages` and block timing),
      JSONL (one message per line); all include workspace, provider/
      model, timestamps. Export is read-only.
- [x] Tests: round-trip save/load, atomic write, export format
      snapshots, title generation.
- [ ] **QA:** create a session with tool calls, restart app, resume it
      intact; export each format and open the files.

## Phase 6 — Tauri shell + chat UI (M3)

> Implementation complete 2026-12-28: Tauri command surface
> (workspaces/sessions/providers/tools/skills/settings/export),
> StreamReporter hook in the loop streaming Channel events with
> started_at/duration_ms, Queue/Steer composer with persisted
> toggle, attachment chips + @ picker, pinned ask_user panel,
> context meter, session switching that cancels the run.
> `cargo tauri build` verified. QA bullet's live LM Studio /
> GUI cancel/switch exercise remains manual.


- [x] Tauri commands: workspaces CRUD, sessions CRUD, provider/model
      switching, send message, cancel run, export, settings get/set;
      list loaded tools (with `builtin` provenance and validation
      errors), toggle any loaded tool's enabled state, and restore a
      deleted built-in.
- [x] Streaming events: backend emits typed events (text/reasoning/
      tool-call deltas, tool status, done, error) via Tauri `Channel`/
      `emit`; frontend appends blocks incrementally. Every event for a
      timed block carries `started_at` (and the final event carries
      `duration_ms`) so the frontend can show live elapsed times
      (PLAN §3.15).
- [x] Layout per PLAN §6: sidebar (workspaces + sessions), chat pane,
      composer with provider/model + thinking pickers, status footer.
- [x] Sidebar: add workspace via folder dialog, switch workspace,
      new/resume/delete/rename sessions, git dirty indicator (stub until
      Phase 8).
- [x] Composer: send, stop/cancel button while streaming, Enter to send
      / Shift+Enter newline. The composer stays usable while a run is
      active via the steer toggle (PLAN §3.33): default **Queue**
      shows queued chips (cancellable), sent in order after the turn;
      **Steer** injects between tool batches and marks the message
      "steered". Persist the toggle.
- [x] Attachments (PLAN §3.22): `@` file picker (fuzzy,
      `.gitignore`-aware) and drag-and-drop produce attachment chips
      with token estimates; attached text files are sent with that turn
      only; binary files refused in v1; over-budget sends refused with
      a clear message.
- [x] Ask-user UI (PLAN §3.18): separate pinned panel above the
      composer for freeform / multiple-choice questions; answering
      resumes the paused run; cancel discards the pending question.
- [x] Context meter (PLAN §3.21): header shows current / total
      context (`42k / 128k (33%)`), labelled "(est.)" when estimated,
      amber ≥75% / red ≥90%, breakdown popover on click.
- [x] Model/thinking switching applies to next turn only; active
      selection recorded on session + each message.
- [x] Switching sessions cancels the current run cleanly and persists
      what streamed so far (or decided alternative from Phase 6 spike).
- [x] Frontend component tests: sidebar selection, composer states,
      event-to-block reduction, queue/steer behaviour, attachment chips.
- [ ] **QA:** full chat against local OpenAI-compatible server (LM
      Studio/Ollama); cancel mid-stream; switch workspace mid-session.

## Phase 7 — Rendering: markdown, thinking & tool cards

> Implementation complete 2026-12-28: DOMPurify-sanitized marked
> renderer (highlight.js + copy buttons, incremental during
> streaming), thinking/tool cards with collapse semantics and
> provenance badges, shared formatElapsed + 200 ms live ticking,
> ApprovalCard with exact-args expansion, Project Summary / TODO
> panels refreshed on watcher events, per-turn token footers and
> session stats, lazy file tree, inline error banner with retry.
> QA bullet (live reasoning + tool-call prompt) remains manual.


- [x] Markdown renderer: headings, lists, tables, task lists, code
      blocks with syntax highlighting + copy button; **DOMPurify
      sanitization** before render; incremental render during streaming.
- [x] Thinking cards: distinct styling, "Thinking…" + elapsed while
      streaming; expanded during streaming, collapsed when answer starts
      (configurable); persisted `collapsed` state.
- [x] Tool-call cards: name + one-line summary, status icon;
      expandable to full args + raw result; collapsed by default when
      done. Show a small "built-in" / "custom" provenance badge (§3.16).
      Approval cards are collapsed by default with Approve/Deny and an
      expanded view showing the exact command/arguments (§3.20).
      Results flagged by secret detection get a red border and a
      "Possible secret detected — redacted" badge (§3.29).
- [x] Elapsed time underneath every action (PLAN §3.15): small muted
      line below thinking, text, tool-call, and compaction blocks —
      live ticking (~200 ms) from `started_at` while running, frozen at
      the persisted `duration_ms` on completion, restored as-is on
      resume. One shared `formatElapsed(ms)` helper (`0.8s`, `12.4s`,
      `1m 23s`); user messages get no timer. Frontend tests for the
      formatter and for ticking stopping on the final event.
- [x] Project files UI (PLAN §3.17): collapsed "Project Summary"
      panel from PROJECT.md; live TODO.md panel with completed steps
      struck through, refreshed on watcher events.
- [x] Per-turn token footer (§3.24) and session stats panel (§3.23)
      — total tokens in/out, turns, files changed, active elapsed time.
- [x] File tree UI (PLAN §3.28): expandable/collapsible sidebar
      tree, lazy-loaded, `.gitignore`-aware, collapse state persisted;
      edited-file marks land in Phase 8.
- [x] Error blocks: provider/tool errors rendered inline with a retry
      affordance where safe.
- [x] Frontend tests: markdown sanitization (script injection blocked),
      thinking/tool card collapse behavior, streaming render.
- [ ] **QA:** prompt that produces reasoning + tool calls; verify cards
      expand/collapse, resume preserves collapse state, export matches.

## Phase 8 — Git integration

> Implementation complete 2026-12-28: git crate on git2
> (vendored, ADR 0003) behind the GitRepo trait — status
> with staged/unstaged/untracked grouping and ahead/behind,
> unified diffs; diagnostics runner with ADR 0011 detection
> and failure injection via the loop hook; checkpoints
> (patch + pre-images, last-5 retention) and undo. UI:
> Git section, diff view, edited-file marks, undo button.
> QA bullet (hand/agent edits vs `git diff`) remains manual.


- [x] `git` crate behind a trait: `status` (branch, ahead/behind,
      staged/unstaged/untracked), `diff(path, staged)`, `is_repo`.
      Implement per ADR 0003 (git2 or CLI wrapper).
- [x] Sidebar Git section: branch, ahead/behind counts, changed files
      grouped by state; refresh on demand and after mutating tool calls.
- [x] Diff view: click a file → expandable unified diff with +/-/context
      highlighting, staged vs unstaged toggle; non-repo workspace shows
      empty state.
- [x] File-tree edited marks (PLAN §3.28): session-edited vs
      git-modified indicators, refreshed after mutating tool calls.
- [x] Diagnostics runner (PLAN §3.27, ADR 0011): auto-detect check
      command (cargo/npm/pytest, …), run after mutating batches with
      a timeout, inject failures into the agent's next request, card UI
      for results.
- [x] Checkpoints & undo (PLAN §3.34, ADR 0010): capture before the
      first mutating call of a turn (git patch + untracked copies;
      pre-images in non-git workspaces), "Undo last turn" command and
      header button, conflict refusal, retention of last 5 checkpoints
      under `<global-dir>/checkpoints/<session-id>/`.
- [x] Tests against temp git repos: clean/dirty/staged/untracked,
      diff content, ahead/behind, checkpoint capture/restore, undo
      conflict refusal, diagnostics injection.
- [ ] **QA:** make changes by hand and via the agent; diffs match
      `git diff` output; non-repo folder shows empty state.

## Phase 9 — Settings: providers, models & thinking

> Implementation complete 2026-12-28: config schema
> ([compaction] per PLAN §5.4 with clamping on load,
> diagnostics include_warnings, general extensions,
> model_overrides); provider CRUD + duplicate,
> fetch/test against unsaved input, capability overrides;
> Settings UI with six tabs (Providers w/ presets,
> Tools, Compaction, MCP, Diagnostics, General).
> QA bullet (live LM Studio + cloud provider) remains manual.


- [x] Settings view: Providers tab — add/edit/delete/duplicate,
      base URL, API key (masked after entry), custom headers, default
      model; "Fetch models" populates list (manual add also allowed);
      "Test connection" with clear success/failure feedback.
- [x] Presets: OpenAI, OpenRouter, LM Studio, Ollama, vLLM, LocalAI —
      prefill base URL only; user can edit everything.
- [x] Per-model capability flags: probed values (§3.26) shown with
      badges, user overrides win; default unknown → no thinking sent.
      Thinking picker hides/disables levels for non-reasoning models
      with an explanatory hint.
- [x] Tools tab (PLAN §3.16): list every loaded tool — seeded and
      user-added — with version, `builtin` provenance, and validation
      errors; enable/disable any tool (persisted, effective immediately
      for the already-loaded set); "Restore built-in" for deleted
      seeded folders; "Open tools folder" button; prominent notice
      that adding/editing/removing tool folders requires a restart.
- [x] Compaction tab (PLAN §3.14, schema in PLAN §5.4): enable/disable,
      trigger threshold (50–95%), keep-last-N turns (1–20), max summary
      length, compaction model ("use active model" or dedicated
      provider/model picker), preserve-in-summary toggles. Persist in
      `config.toml` under `[compaction]`; clamp invalid values on load
      and show the effective value. Tests: persistence, clamping,
      dedicated-model selection.
- [x] MCP tab (PLAN §3.31, schema in PLAN §5.6): add/edit/delete
      servers (stdio / Streamable HTTP), enable/disable, health status
      from the launch-time connection, restart-required notice.
- [x] Diagnostics settings (PLAN §3.27): auto-run toggle, check-command
      override, include-warnings toggle.
- [x] General tab: auto-approve tools, context size cap, thinking-card
      default, steer default (Queue/Steer), checkpoint retention,
      output truncation cap, secret detection toggle, theme (if time).
      Persisted in `config.toml`.
- [x] Tests: provider CRUD, model fetch parsing, thinking mapping
      integration with Phase 2 table.
- [ ] **QA:** add LM Studio + one cloud provider; fetch models, switch
      model/thinking live, verify next turn uses the new settings.

## Phase 9.5 — Compaction engine

> Implementation complete 2026-12-28: compaction engine
> in harness-core (v1 prompt ported from
> docs/compaction-prompt-v1.md, toggle-driven sections,
> validation, planner guards, window resolution) wired
> through the async CompactionHook; src-tauri
> attempt_compaction (threshold + keep-last guards,
> dedicated model, failure recording, archive
> accumulator persisted with the session) and a manual
> compact_now command (PLAN §9.9). Compaction blocks
> now reach the model via to_provider_message. UI:
> card with token delta, header indicator + Compact
> button. QA bullet (long local session) remains manual.


- [x] Summarization request: non-tool-calling `ChatProvider` call with
      the versioned compaction prompt from ADR 0006 (preservation
      sections driven by the §3.14 toggles); thinking off by default;
      uses active model or the dedicated compaction model. Validate the
      summary (non-empty, within max-summary cap) before touching history.
- [x] Context estimate: provider `usage` from the previous response
      when available, else `chars / 4` over the serialized in-context
      history; context window from `ModelInfo.context_window`, else
      user-set override, else conservative default. Label estimates in
      the UI.
- [x] Threshold check (wired into the Phase 3 hook): before each
      request, if estimate ≥ `trigger_percent` of the window, compact
      first. Loop guards: never re-compact the summary block; require
      at least `keep_last_turns` new turns since the last compaction;
      only one compaction at a time; never run mid-stream.
- [x] Apply compaction transactionally: move all but the last N turns
      to `archived_messages`, insert a `compaction` block (summary,
      counts, model, tokens before/after, timing), persist atomically.
      On failure: keep history untouched, record a failed-compaction
      event, warn in the UI, and proceed with the uncompacted request.
- [x] Manual "Compact now": Tauri command + composer/session-header
      button; disabled while a run is active or nothing is compactable;
      reports "nothing to compact" instead of erroring (PLAN §9.9).
- [x] UI: compaction block as a collapsible card with elapsed time
      underneath (PLAN §3.15); session-header indicator showing last
      compaction and current estimated context usage.
- [x] Tests with mock provider: threshold triggers / does not trigger,
      recent turns preserved verbatim, archive retains full history,
      failure fallback, loop prevention, dedicated-model routing,
      settings toggles change the prompt.
- [ ] **QA:** long session against a local model — verify automatic
      compaction at the threshold, manual compaction, resume after
      compaction, and that a failed compaction still lets the chat
      continue.

## Phase 10 — Extensions (global)

> Implementation complete 2026-12-28: `extensions` crate
> scanning `<global-dir>/extensions/*/extension.json`
> with manifest validation, persisted enable/disable
> (`extensions.json`, wins over manifest default);
> enabled extensions' skills/context merged into
> Phase 4 discovery via SkillSource::Extension(id) /
> ContextSource::Extension(id) with user skills taking
> precedence; contributed tool definitions surfaced
> (never executed). Extensions tab in Settings with
> warnings. QA bullet (hand-written sample extension)
> remains manual.


- [x] `extensions` crate: scan `<global-dir>/extensions/*/extension.json`;
      validate manifest (id/name/version), list enabled/disabled.
- [x] Contributed skills/context merged into Phase 4 discovery with
      source = extension id; contributed tool definitions surfaced
      (execution only if declarative-safe, per ADR 0005).
- [x] Extensions tab in Settings: list, enable/disable (persisted),
      invalid-manifest warnings.
- [x] Tests: valid/invalid manifests, enable/disable persistence,
      contribution merging and precedence vs user skills.
- [ ] **QA:** hand-write a sample extension with a skill; confirm it
      loads, disables cleanly, and survives restart.

## Phase 11 — Polish, packaging & docs

> Implementation complete 2026-12-28: a11y pass
> (focus-visible rings, reduced-motion, aria-labels
> on collapsible cards), empty states (workspaces,
> sessions, providers, chat, non-git), packaging
> (NSIS/dmg/AppImage/deb targets + tag-driven CI
> release workflow), docs (README + dev-setup +
> skills/tools/extensions/project-files/MCP/
> steer/checkpoints guides), and closing gaps found
> during the acceptance audit: secret detection +
> redaction in the loop, resume-warning banner,
> verified/'Tests not confirmed' turn badge, Fork
> button per message, Skills tab. All 34 features
> verified present in code/tests; live-model GUI QA
> remains the owner's pass.


- [x] Accessibility pass: keyboard navigation, focus rings, aria-labels
      on collapsible cards, sufficient contrast; test with keyboard only.
- [x] Empty/loading/error states everywhere (no workspace, no sessions,
      no providers, provider unreachable, non-git workspace).
- [x] Packaging: Tauri bundles for Windows (NSIS), macOS, Linux; CI
      release workflow on tags; versioning via workspace `version`.
- [x] Docs: `README.md` (install, quick start, directory layout),
      `docs/dev-setup.md`, skill/context authoring guide, extension
      authoring guide, tool authoring guide (built-ins are editable
      folders too, with the sample custom tool from Phase 3.5),
      project-files, MCP, steer/ask-user, and checkpoints/undo guides.
- [x] Final acceptance run against PLAN §3 — all 34 requested features
      demonstrable end-to-end (see checklist below).

## Final acceptance checklist (all 34 requested features)

- [x] Sidebar with projects/workspaces — add, switch, remove
- [x] Skills read from global + per-project folders
- [x] Context files read from global + per-project folders
- [x] Extensions folder (global)
- [x] Thinking sections expand/collapse
- [x] AI output rendered as Markdown (sanitized, highlighted code)
- [x] Tool calls shown, expandable/collapsible
- [x] Chat history exportable (Markdown / JSON / JSONL)
- [x] New / resume sessions per project/workspace
- [x] Git integration: changed files + expandable diffs
- [x] Settings: add OpenAI-compatible providers
- [x] Switch model + thinking level
- [x] Compaction enabled and automatic at threshold, plus manual "Compact now"
- [x] Settings for controlling compaction (enable, threshold, keep-last-N, summary cap, model, preservation toggles)
- [x] Time elapsed shown underneath each action (thinking, text, tool calls, compaction) — live while running, persisted after
- [x] All tools are folders in the global `tools/` folder: built-ins seeded at install/first launch, editable/deletable/restorable, and a drop-in custom tool is callable after restart
- [x] Harness-managed project files: TODO.md shown live with completed steps struck through, SCRATCH.md kept in context, PROJECT.md as collapsed Project Summary; system prompt maintains all three; files excluded from git
- [x] Agent can ask the user a question (freeform or multiple choice) in a separate UI element that pauses the run
- [x] Turn completion requires test confirmation (verification gate; "Tests not confirmed" badge when still unverified)
- [x] Approval prompts are collapsed cards (summary default) with the exact tool command in the expanded view
- [x] Context usage shown as current vs total in the UI
- [x] Users can add/reference files from the chat box (@-mention, drag-and-drop)
- [x] Tool arguments validated against args_schema before execution; huge outputs truncated with "N lines omitted"; consecutive read-only calls run in parallel
- [x] Session stats: total tokens split into in/out, active elapsed time excluding time waiting for user input
- [x] Model capabilities probed at select time (context window, tools, reasoning, vision)
- [x] Failures surfaced to the agent automatically via post-edit diagnostics checks
- [x] Expandable/collapsible workspace file tree with edited files marked
- [x] Token usage shown per turn (in/out/total)
- [x] Tool results containing a detected key/token pair get distinct red-border UI and are redacted
- [x] "Fork session at this point" from any message
- [x] MCP servers appear as tools (stdio + Streamable HTTP)
- [x] Tool versions recorded; resuming a session warns when a tool's version changed, was disabled, or was removed
- [x] Steer mid-run via composer toggle (default: queue next message)
- [x] Undo last turn via checkpoint taken before the first mutation of the turn

## Phase 12 — Themes & settings completeness

> Implementation complete 2026-12-28: themes crate +
> themes/default.json (DESIGN.md-structured), CSS-token
> migration, Settings theme dropdown; settings audit
> wired all stored-but-unhonoured fields and exposed
> turn_cap / verification_tools / thinking_style / full
> model overrides. QA bullet (custom theme drop-in +
> restart persistence) remains manual.


- [x] `themes` crate: scan `<global-dir>/themes/*.json`, validate
      theme manifests (id/name/version + token groups), seed
      `default.json` on first launch; `list_themes` command.
- [x] Theme file for the current design in `themes/default.json`,
      structured on the DESIGN.md model (colors light/dark,
      typography, spacing, radius, components).
- [x] Frontend: apply selected theme via CSS custom properties +
      semantic Tailwind tokens; migrate components off hard-coded
      neutral/status classes; theme dropdown in Settings → General
      populated from the startup scan, plus light/dark/system mode.
- [x] Settings completeness audit: honour `auto_approve_tools`,
      `thinking_card_default`, `steer_default`,
      `checkpoint_retention`, `output_truncation_cap`; expose
      `default_model`/`default_thinking`, new `turn_cap` and
      `verification_tool_names` settings, provider
      `thinking_style` override, and full model-capability
      overrides (context window, output cap, tools, reasoning,
      vision). Everything persisted to `config.toml` and read at
      startup; test that every GeneralSettings field round-trips.
- [ ] **QA:** drop a custom theme file into the folder, restart,
      switch to it in Settings; change every setting, restart, and
      confirm values persist.
