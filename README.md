# RustyHarness

A local-first AI coding assistant for the terminal-adjacent crowd:
a Tauri desktop app (Rust backend + React frontend) that talks to any
OpenAI-compatible provider — OpenAI, OpenRouter, LM Studio, Ollama,
vLLM, LocalAI — and drives your codebase through a folder of
subprocess tools.

Everything lives on your machine: sessions, config, skills, tools,
and extensions are plain files under one global directory (ADR 0013).
No account, no telemetry, no cloud sync.

## Install

Download the installer for your platform from the latest GitHub
Release (NSIS on Windows, `.dmg` on macOS, AppImage/`.deb` on Linux).
Build from source instead — see [docs/dev-setup.md](docs/dev-setup.md).

## Quick start

1. Launch RustyHarness and open **Settings → Providers**.
2. Pick a preset (OpenAI, LM Studio, Ollama, …), enter your API key
   (masked after entry; stored in the OS keyring, ADR 0004), and hit
   **Fetch models** / **Test connection**.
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
                               settings, [mcp.servers.*]
  workspaces.json              registered workspaces
  tools/                       every tool is a folder here (ADR 0008)
  skills/                      global skills (SKILL.md)
  context/                     global context files
  extensions/                  global declarative extensions (Phase 10)
  sessions/<workspace-id>/     session JSON files
  checkpoints/<session-id>/    last 5 checkpoints per session (ADR 0010)

<workspace>/.rustyharness/     PROJECT.md, TODO.md, SCRATCH.md,
                               skills/, context/ (git-excluded)
```

## Features

- **Sessions** — new/resume/fork/export (Markdown, JSON, JSONL),
  per-turn token footers, session stats (in/out, active time
  excluding approval waits).
- **Skills & context** — global + per-project discovery, always-on
  and on-demand activation; harness-managed PROJECT.md / TODO.md /
  SCRATCH.md kept in the system prompt.
- **Tools** — folder-based, subprocess-executed, schema-validated,
  approval-gated; built-ins (read, write, edit, glob, grep, list_dir,
  shell) seeded at first launch and editable; drop-in custom tools
  after a restart. Read-only calls run in parallel.
- **Git** — sidebar status (branch, ahead/behind, staged/unstaged/
  untracked), expandable diffs, checkpoints before the first
  mutation of a turn, one-click undo.
- **Diagnostics** — auto-detected check commands (cargo, npm, tsc,
  pytest, go, maven, gradle) run after edits; failures are injected
  into the agent's next request.
- **Compaction** — estimate-first, archive-never-delete (ADR 0006):
  automatic at a configurable threshold, manual via "Compact now".
- **MCP** — stdio and Streamable HTTP servers surfaced as
  `mcp:<server>:<tool>`.
- **Themes** — bundled `default` and `Dark Frosted Glass` themes; drop your own JSON theme file into `<global-dir>/themes/` and switch it from Settings → General (design-token based, light/dark).
- **Thinking, approvals, ask-user, steer** — thinking cards with
  live elapsed times, collapsed approval cards with exact commands,
  pausing questions, and a Queue/Steer composer toggle.

## Documentation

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
cargo test --workspace                   # Rust gates
cd frontend && npm test                  # frontend tests
```

## License

MIT.
