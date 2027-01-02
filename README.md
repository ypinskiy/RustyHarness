<p align="center">
  <img src="logo.png" alt="RustyHarness logo" width="256">
</p>

# RustyHarness

A local-first AI coding assistant: a Tauri desktop app (Rust backend +
React frontend) that talks to any OpenAI-compatible provider — OpenAI,
OpenRouter, LM Studio, Ollama, vLLM, LocalAI — and drives your codebase
through a folder of subprocess tools.

Everything lives on your machine: sessions, config, skills, tools,
extensions, and themes are plain files under one global directory
(ADR 0013). No account, no telemetry, no cloud sync — copying that
directory moves the whole installation.

> **Current state:** v0.2.0 is the current release; the v1 desktop workflow is implemented, including
> session search/import, approval diff previews, workspace tool policies,
> and model-aware token estimation. Automated Rust and frontend checks
> pass. The static code review (see [PLAN §10](PLAN.md#10-code-review-current-pass))
> and its bug-fix passes are complete, including workspace routing,
> confinement, streaming, persistence, MCP, provider, credential,
> process-tree, run-lifecycle, and frontend-state fixes. The latest pass
> also adds manifest-scoped approval exemptions, structured secret
> redaction, Windows job-object cleanup, and queued-turn lifecycle
> hardening. The frontend remediation pass adds guarded async state,
> confirmed stop/answer actions, accessible modal/tab behavior, responsive
> layout, destructive-action confirmations, and lazy rendering optimizations;
> 74 frontend tests and a production build pass. Rust CI gates pass on
> Windows, macOS, and Linux. The workspace watcher now uses Tauri's explicit
> async runtime handle, fixing the crash when adding or selecting a workspace
> folder from a synchronous command; a regression test covers startup without
> ambient Tokio runtime context. Live provider/GUI QA remains a manual release
> step.
> Executable native or WASM extension runtimes are not included in the
> current scope.

## Requirements

- Rust 1.92 or newer (the workspace declares `rust-version = "1.92"`).
- Node.js 26.x and npm 11 or newer for the frontend.
- The platform prerequisites for Tauri 2 and vendored `git2`.

## Install

Download the installer for your platform from the latest GitHub
Release (NSIS on Windows, `.dmg` on macOS, AppImage/`.deb` on Linux).
Build from source instead — see [docs/dev-setup.md](docs/dev-setup.md).

## Quick start

1. Launch RustyHarness and open **Settings → Providers**.
2. Pick a preset (OpenAI, OpenRouter, LM Studio, Ollama, vLLM,
   LocalAI), enter your API key (masked after entry; stored in the OS
   keyring, ADR 0004), and hit **Fetch models** / **Test connection**.
3. Add a workspace (a project folder) in the sidebar, start a session,
   and chat. The agent reads and edits files, runs tools, and asks
   for approval before anything mutating.

Local models need no key: Ollama at `http://localhost:11434/v1` and
LM Studio at `http://localhost:1234/v1` work out of the box.

## Directory layout

```
<global-dir>/                  (Windows: %APPDATA%\RustyHarness\data,
                                Linux: ~/.local/share/RustyHarness,
                                macOS: ~/Library/Application Support/RustyHarness)
  config.toml                  providers, general/diagnostics/compaction
                               settings, model overrides, tokenizer,
                               and [mcp.servers.*]
  workspaces.json              registered workspaces and per-workspace
                               tool policies
  tools/                       every tool is a folder here (ADR 0008)
  tools-disabled.json          global tool enable/disable state
  skills/                      global skills (SKILL.md)
  context/                     global context files
  extensions/                  global declarative extensions (PLAN §3.4)
  extensions.json              extension enable/disable state
  disabled-skills.json         skill enable/disable state
  themes/                      app theme files (default, frosted-glass, …)
  sessions/<workspace-id>/     session JSON files
  checkpoints/<session-id>/    last N verified checkpoints per session
                               (default 5, ADR 0010)

<workspace>/.rustyharness/     PROJECT.md, TODO.md, SCRATCH.md
                               (git-excluded), plus skills/ and context/
```

## Features

- **Sessions** — new/resume/rename/fork, title and transcript search,
  JSON import, and export (Markdown, JSON, JSONL). Exports retain
  archived compaction messages; the UI includes per-turn token
  footers, session stats (in/out, active time excluding approval
  waits), and resume warnings when a tool's version changed, was
  disabled, or was removed (§3.32).
- **Workspaces** — stable IDs, renameable display names, project files,
  and per-workspace tool enable/approval overrides that inherit global
  settings when left unset.
- **Skills & context** — global + per-project discovery, always-on
  and on-demand activation; harness-managed PROJECT.md / TODO.md /
  SCRATCH.md kept in the system prompt.
- **Tools** — folder-based, subprocess-executed, schema-validated,
  approval-gated tools with global and per-workspace policies. Built-ins
  (read, write, edit, glob, grep, list_dir, shell) are seeded at first
  launch and editable/restorable. Discovery runs at startup and is
  refreshed when Tools settings are opened; each run builds a fresh
  registry. Read-only calls run in parallel and huge outputs are
  truncated with an "N lines omitted" marker. Built-in schemas reject
  extra arguments, and timeout/cancellation terminates the complete
  process tree (Unix process groups / Windows job objects).
- **Todo tool** — a Pi-compatible internal `todo` tool with `read`/`write`
  actions, stable IDs, statuses, priorities, and a 100-item limit. Snapshots
  persist in session tool results and follow the active branch across reloads,
  compaction, and forks; it is separate from `.rustyharness/TODO.md`.
- **Approvals** — collapsed cards show the exact arguments and, for
  `write`/`edit`, a unified diff preview when it can be computed safely.
- **Verification gate** — a turn that mutates files must run a
  configured verification tool (e.g. a test runner); otherwise the
  turn footer shows a "Tests not confirmed" badge.
- **Git & undo** — sidebar status (branch, ahead/behind, staged/
  unstaged/untracked), expandable diffs including untracked files,
  checkpoints before the first mutation of a turn, verified pre/post
  snapshots, conflict-refusing restore, and run-safe one-click undo.
- **Diagnostics** — auto-detected check commands (cargo, npm run build,
  tsc, pytest, go, Maven, Gradle) run after edits; failures are
  injected into the agent's next request.
- **Context usage** — the header meter includes system prompt, skills/context,
  history (including tool arguments and compaction), draft text, and attachments;
  unavailable fallback breakdown values are shown as unknown rather than zero.
- **Compaction** — estimate-first, archive-never-delete (ADR 0006):
  automatic at a configurable threshold, manual via "Compact now".
  The configurable tokenizer uses model-aware BPE (`auto`,
  `cl100k_base`, `o200k_base`) with a `char` fallback for context and
  compaction estimates (system prompt included); provider usage is
  recorded for token statistics. Manual compaction also works when
  automatic compaction is disabled.
- **MCP** — stdio and Streamable HTTP servers surfaced as
  `mcp:<server>:<tool>`, with editable environment variables and headers.
- **Safety** — tool results, structured details, tool arguments, and
  approval payloads containing detected key/token pairs are redacted and
  shown with a red border; provider headers receive restricted config
  permissions, and bundled file tools enforce workspace confinement,
  including glob pattern and canonical-match checks.
- **Themes** — bundled `default` and `Dark Frosted Glass` themes
  (design-token JSON, light/dark); drop your own files into
  `themes/` and switch them from Settings → General. System mode follows
  OS changes, cancelled previews restore the saved theme, and native
  controls use the effective color scheme.
- **Accessible, responsive UI** — focus-trapped Settings with keyboard
  tabs and focus restoration, labelled prompts, live transcript/status
  regions, confirmed destructive actions, and a wrapping narrow-window
  layout. Large off-screen content is deferred and syntax highlighting is
  lazy-loaded.
- **Thinking, approvals, ask-user, steer** — thinking cards with
  live elapsed times, pausing questions, and a Queue/Steer composer
  toggle.

## Documentation

- [SETTINGS.md](SETTINGS.md) — every editable setting, where it lives, and what it does
- [docs/dev-setup.md](docs/dev-setup.md) — building from source
- [docs/authoring-skills.md](docs/authoring-skills.md) — skills & context
- [docs/authoring-tools.md](docs/authoring-tools.md) — tools (incl. the
  `word_count` sample)
- [docs/authoring-extensions.md](docs/authoring-extensions.md) — extensions
- [docs/project-files.md](docs/project-files.md) — PROJECT/TODO/SCRATCH
- [docs/mcp.md](docs/mcp.md) — MCP servers
- [docs/steer-and-ask-user.md](docs/steer-and-ask-user.md) — steering & questions
- [docs/checkpoints-and-undo.md](docs/checkpoints-and-undo.md) — git & undo
- [PLAN.md](PLAN.md) — the full design plan; [TODO.md](TODO.md) — phase checklist
- [docs/adr/](docs/adr/) — architecture decision records

## Development

```sh
cd frontend && npm ci && npm run dev     # frontend (vite)
cargo tauri dev                          # desktop app (Windows: spikes\run.cmd)
cargo test --workspace                   # Rust tests
cargo clippy --all-targets -- -D warnings
cargo fmt --all -- --check
cargo audit
cd frontend && npm test && npm run lint && npx tsc -b
cd frontend && npm audit
```

## License

MIT — see [LICENSE](LICENSE).
