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
                               settings, model overrides, [mcp.servers.*]
  workspaces.json              registered workspaces
  tools/                       every tool is a folder here (ADR 0008)
  skills/                      global skills (SKILL.md)
  context/                     global context files
  extensions/                  global declarative extensions (PLAN §3.4)
  extensions.json              extension enable/disable state
  disabled-skills.json         skill enable/disable state
  themes/                      app theme files (default, frosted-glass, …)
  sessions/<workspace-id>/     session JSON files
  checkpoints/<session-id>/    last N checkpoints per session (default 5, ADR 0010)

<workspace>/.rustyharness/     PROJECT.md, TODO.md, SCRATCH.md,
                               skills/, context/ (git-excluded)
```

## Features

- **Sessions** — new/resume/fork/export (Markdown, JSON, JSONL),
  per-turn token footers, session stats (in/out, active time
  excluding approval waits), and a resume banner when a tool's
  version changed, was disabled, or was removed (§3.32).
- **Skills & context** — global + per-project discovery, always-on
  and on-demand activation; harness-managed PROJECT.md / TODO.md /
  SCRATCH.md kept in the system prompt.
- **Tools** — folder-based, subprocess-executed, schema-validated,
  approval-gated (with an auto-approve setting); built-ins (read,
  write, edit, glob, grep, list_dir, shell) seeded at first launch
  and editable/restorable; drop-in custom tools after a restart.
  Read-only calls run in parallel; huge outputs are truncated with
  an "N lines omitted" marker.
- **Verification gate** — a turn that mutates files must run a
  configured verification tool (e.g. a test runner); otherwise the
  turn footer shows a "Tests not confirmed" badge.
- **Git** — sidebar status (branch, ahead/behind, staged/unstaged/
  untracked), expandable diffs, checkpoints before the first
  mutation of a turn, one-click undo.
- **Diagnostics** — auto-detected check commands (cargo, npm run build,
  tsc, pytest, go, Maven, Gradle) run after edits; failures are
  injected into the agent's next request.
- **Compaction** — estimate-first, archive-never-delete (ADR 0006):
  automatic at a configurable threshold, manual via "Compact now".
- **MCP** — stdio and Streamable HTTP servers surfaced as
  `mcp:<server>:<tool>`.
- **Safety** — tool results containing detected key/token pairs are
  redacted and shown with a red border.
- **Themes** — bundled `default` and `Dark Frosted Glass` themes
  (design-token JSON, light/dark); drop your own files into
  `themes/` and switch them from Settings → General.
- **Thinking, approvals, ask-user, steer** — thinking cards with
  live elapsed times, collapsed approval cards with exact commands,
  pausing questions, and a Queue/Steer composer toggle.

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
cd frontend && npm test && npm run lint && npx tsc -b
```

## License

MIT — see [LICENSE](LICENSE).
