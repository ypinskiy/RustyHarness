# RustyHarness — Plan

> Status: **v1 implemented; current release v0.2.0; latest security, lifecycle, and frontend UI remediation passes complete.**
> The repository now contains the Tauri/Rust backend and React frontend
> described below. This document records both the design and the current
> behavior; `TODO.md` tracks implementation and manual QA. Future work and
> non-goals are labeled explicitly. Live provider/GUI QA remains a manual
> release step.

## 1. Overview

**RustyHarness** is a desktop **AI agent harness for coding**, written in
Rust. It gives a developer a chat interface to an LLM that can read, edit,
and run commands in a local project, while keeping everything
project-scoped: workspaces, sessions, skills, and context.

Core ideas:

- **The harness owns the loop.** RustyHarness builds the system prompt,
  calls the model, executes tool calls, feeds results back, and persists
  the transcript. The model never talks to the filesystem directly.
- **Provider-agnostic by default.** Any **OpenAI-compatible** endpoint
  (OpenAI, OpenRouter, LM Studio, Ollama, vLLM, LocalAI, …) can be added
  in Settings; switching models and thinking levels is a first-class UI
  action, not a config edit.
- **Everything is local and inspectable.** Skills, context, tools,
  sessions, extensions, and provider config live in plain
  files/directories that the user can edit by hand. Sessions can be
  exported to Markdown/JSON.
- **Coding is the job.** Every tool — including `read`, `edit`,
  `write`, `grep`/`glob`, and `shell` — is a folder in the global tools
  directory, pre-seeded at install time and fully editable by the user
  (§3.16); per-workspace git status + diffs and project-level
  skills/context make it a coding tool first, a generic chat client
  second.

### Non-goals (v1)

- Native/non-OpenAI provider APIs (Anthropic, Gemini, …) — later, behind
  the same provider trait.
- Multiplayer / cloud sync of sessions or workspaces.
- Executable extension runtimes (native or WASM) are outside the current
  v1 scope; extensions are declarative manifests only (see §4.6). Tools
  are executed from the tools folder (§3.16) — built-ins are pre-seeded
  folders there, and the user can add or edit any of them.
- IDE integration (LSP, debugger, inline completions).
- Mobile / web deployment.

### Primary use cases

1. Open a project, start a session, ask for a change; the agent reads
   files, proposes edits, runs tests, and shows every step.
2. Resume a previous session on the same project days later.
3. Reuse a skill (e.g. "write idiomatic Rust tests") across projects via
   the global skills folder, or override it per project.
4. Point at a local model (LM Studio / Ollama) and a cloud model
   interchangeably, with thinking on/off.
5. See what changed in git during a session and inspect diffs without
   leaving the app.
6. Run a session for hours without hitting the context window: older
   turns are compacted into a summary automatically, recent work stays
   verbatim, and the user can see exactly what was compacted and why.

## 2. Architecture

**Decision: Tauri 2 desktop app — Rust backend + TypeScript/React
frontend (implemented).**

| Layer | Choice | Why |
|---|---|---|
| Shell | Tauri 2 | Small binary, real OS dialogs (open folder / save file), secure IPC, Rust-first. |
| Backend | Rust workspace of crates | Agent loop, providers, tools, git, storage — all testable headlessly, no UI needed. |
| Frontend | React 19 + Vite + TypeScript + Tailwind CSS v4 | Mature markdown / syntax-highlighting ecosystem; streaming UI is easier in a DOM than in a canvas GUI. |
| Streaming transport | Tauri events / `Channel` from backend → frontend | Text, reasoning, and tool-call deltas stream incrementally. |

Alternatives considered:

- **egui / Iced (pure Rust GUI)** — one binary, no webview. Rejected as
  default because markdown + code highlighting + collapsible rich cards
  cost much more effort; kept as fallback if the Tauri spike fails.
- **TUI (ratatui)** — excellent for terminals, wrong shape for a sidebar +
  rich markdown + diff UI. Non-goal.
- **Electron** — heavier than Tauri for no functional gain here.

```
┌─────────────────────────────────────────────────────────────┐
│  Frontend (React/TS)                                        │
│  Sidebar · Chat · Markdown · Thinking/tool cards · Settings │
└──────────────┬───────────────────────────────┬──────────────┘
               │ Tauri invoke / events          │
┌──────────────▼───────────────────────────────▼──────────────┐
│  Tauri app crate (commands, event emission, dialogs)        │
├─────────────────────────────────────────────────────────────┤
│  harness-core: agent loop, message/tool-call model, prompts, compaction │
│  provider:     OpenAI-compatible client, streaming, models  │
│  tools:        folder discovery/refresh + subprocess registry │
│  skills/context: discovery, precedence, injection           │
│  store:        workspaces, sessions, config, search, export │
│  git:          status + diff + verified checkpoints (git2)  │
│  mcp:          stdio + Streamable HTTP tool clients         │
│  themes:       manifest discovery + seeded design tokens    │
│  extensions:   global declarative manifest handling         │
└─────────────────────────────────────────────────────────────┘
```

Current Cargo workspace layout:

```
Cargo.toml                    # workspace root
crates/
  harness-core/   # types, agent loop, prompts, BPE token estimation
  provider/       # OpenAI-compatible client + streaming
  tools/          # tool discovery, registry & subprocess execution
  win-process/    # isolated safe Windows job-object wrapper
  store/          # workspaces, sessions, config, search, import, export
  skills/         # skills + context discovery (global/project)
  git/            # git status/diff/checkpoints (git2)
  mcp/            # stdio + Streamable HTTP JSON-RPC clients
  themes/         # theme discovery + embedded default themes
  extensions/     # declarative extension manifest discovery
  builtin-tools/  # seed tool folders: one binary + tool.json per tool
themes/           # default.json and frosted-glass.json design tokens
src-tauri/        # Tauri shell, commands, event plumbing
frontend/         # React + Vite app
docs/adr/         # Architecture Decision Records from Phase 0
```

## 3. Feature set

### 3.1 Sidebar with projects / workspaces

- A **workspace** is a local folder (project root). Add via OS folder
  dialog; remove from the list (never deletes files on disk).
- Sidebar lists workspaces; selecting one switches the active workspace,
  its sessions, git status, and loaded skills/context. Below the
  sessions is the expandable workspace file tree (§3.28), and above
  the chat the collapsed Project Summary (§3.17).
- Each workspace shows a renameable display name. The active workspace's
  git branch + dirty indicator is shown in the Git section.
- Last-opened workspace is restored on launch.

### 3.2 Skills — global + per-project

- Discovery folders:
  - Global: `<global-dir>/skills/`
  - Project: `<workspace>/.rustyharness/skills/`
- Format: Markdown files with YAML frontmatter (`name`, `description`,
  `triggers`/`tags`, `activation`). Body is the instruction text.
- Precedence: **project skill with the same `name` overrides global**.
- Loading: discovered on workspace switch and on folder change (watcher);
  shown in a Skills view with source (global/project) and enable/disable.
- Injection: default `activation: on-demand` — the agent loads a skill's
  body via a `load_skill` tool (a harness-internal exception to the
  all-tools-are-folders rule, §3.16); `activation: always` skills are
  included in the system prompt up front. Keyword/`triggers` matching
  is a Phase-0 decision (see TODO).

### 3.3 Context files — global + per-project

- Discovery folders:
  - Global: `<global-dir>/context/`
  - Project: `<workspace>/.rustyharness/context/`
- Plain `.md`/`.txt` files, concatenated into the system prompt:
  **global first, then project**; sorted by filename for determinism.
  A project file with the same filename replaces the global one.
- Shown in the UI as "loaded context" chips so the user can see exactly
  what the model was told. Size-capped (configurable) to avoid blowing
  the context window; overflow is reported, not silently truncated.

### 3.4 Extensions — global only

- Folder: `<global-dir>/extensions/`, one directory per extension.
- v1: declarative only — `extension.json` manifest (`id`, `name`,
  `version`, `description`, `enabled`) plus optional contributed skills /
  context files and tool *definitions*. No arbitrary native code.
  Extensions never execute code: all executable tools live in the
  tools folder (§3.16), not in extensions.
- Extensions are listed, enable/disable-able, and contribute to the same
  skills/context discovery as user files. Native and WASM extension
  execution are outside the current v1 scope; no executable extension
  runtime is included.

### 3.5 Expand / collapse thinking sections

- Reasoning/thinking content from the model (e.g. `reasoning_content` /
  `reasoning` deltas on OpenAI-compatible endpoints) is rendered as a
  distinct, collapsible card above the visible answer, with a live
  elapsed indicator while streaming and the final elapsed time shown
  underneath it once done (see §3.15).
- Default state: expanded while streaming, collapsed once the final
  answer starts (configurable). Persisted in the session so resumed
  sessions render identically.
- Models without thinking support simply never produce these blocks.

### 3.6 Rendered Markdown output

- Assistant messages render as Markdown: headings, lists, tables, task
  lists, blockquotes, links, and fenced code blocks with syntax
  highlighting and a copy button.
- Output is **sanitized** (DOMPurify or equivalent) — model output is
  untrusted input and must not execute scripts.
- Streaming renders incrementally; the composer area stays usable while
  a response streams.

### 3.7 Tool calls — shown and expandable

- Every tool call renders as a card: tool name, one-line summary
  (e.g. `edit src/main.rs` / `bash: cargo test`), status
  (running / succeeded / failed / denied), and the elapsed time shown
  underneath the card (see §3.15).
- Expanding shows full arguments and the raw result/output; collapsing
  is the default for completed calls. Pending approvals use the same
  collapsed-card pattern with the exact command in the expanded view
  (§3.20); results containing a detected secret get red-border styling
  (§3.29).
- All tools are the same kind of thing (§3.16) — seeded or user-added
  folder tools render identically; a small "built-in" / "custom" badge
  (from the manifest's `builtin` flag) shows provenance only.
- Tool calls and their results are part of the persisted transcript and
  are included on export.

### 3.8 Export chat history to files

- Per-session export via save dialog, in three formats:
  - **Markdown** — human-readable transcript (thinking, tool calls, and
    compaction summaries as collapsible `<details>` sections, with elapsed
    times shown underneath each action), plus an archived-messages section.
  - **JSON** — full structured session (messages, blocks, model,
    timestamps, workspace, and `archived_messages`).
  - **JSONL** — one message per line, including archived messages with an
    `archived` flag, for scripting / analysis.
- Export includes session title, workspace, provider/model, and
  timestamps. Exporting is read-only; it never mutates the session.

### 3.9 Sessions — new / resume, per workspace

- Sessions belong to exactly one workspace. New session starts empty
  (with that workspace's skills/context loaded); resume restores the
  full transcript, including thinking blocks, tool calls, and any
  compaction state (summary + archived turns, §3.13).
- Sidebar session list per workspace: title (auto-generated from the
  first prompt, renameable). Search covers titles and message/tool
  content, including archived messages; JSON imports receive a fresh
  session ID and are scoped to the active workspace.
- Delete / rename / fork (§3.30). Switching sessions mid-stream cancels
  the current run cleanly and persists what streamed so far. Resuming
  warns if tools used by the session have since changed version
  (§3.32).

### 3.10 Git integration

- Shows current branch, ahead/behind, and changed files grouped by
  state: staged / unstaged / untracked.
- Clicking a changed file expands an inline **diff view** (unified diff
  with +/- highlighting; staged vs. unstaged selectable).
- Status refreshes on demand and after agent tool calls that touch
  files; a workspace that is not a git repo shows a clear empty state.
- Read-only in v1: no commit/stash/checkout actions. Undo of the
  agent's work is via turn checkpoints instead (§3.34).

### 3.11 Settings — add OpenAI-compatible providers

- Add / edit / delete providers: display name, **base URL**, **API key**,
  optional custom headers, default model.
- "Fetch models" calls `GET {base_url}/models` and populates the model
  list; models can also be added manually.
- **Test connection** button (simple authenticated `GET /models`).
- One-click presets that prefill the base URL (OpenAI, OpenRouter,
  LM Studio, Ollama, vLLM, LocalAI) — presets are just starting points;
  the endpoint remains user-editable.
- API keys stored via the OS keyring where available, falling back to a
  restricted-permissions config file (see §5). Never shown in plaintext
  in the UI after entry.

### 3.12 Switch model and thinking level

- App header shows the active provider + model and a **thinking
  level** control, switchable at any time; the new setting applies to
  the next turn (never mid-stream).
- Thinking levels (normalized): `Off`, `Low`, `Medium`, `High`, `Max`.
  Mapping is provider-aware: `reasoning_effort` / `reasoning.effort`
  for reasoning models, `think` for Ollama-style endpoints, ignored (with
  a UI hint) for models flagged non-reasoning.
- Capabilities are probed when a model is selected (§3.26) and shown
  as badges; per-model overrides live in Settings and always win over
  the probe (a model fetched from `/models` defaults to "unknown →
  assume no thinking").
- The active provider/model/thinking level is recorded on each session
  and each message, so exports and resumes show what produced them.

### 3.13 Compaction (context-window management)

Long sessions eventually overflow the model's context window.
**Compaction** replaces older turns in the *in-context* history with a
single model-generated summary, keeping only the most recent turns
verbatim, so the session can continue without starting over.

- **When:** checked **before each model request** (never mid-stream or
  mid tool-call loop). If the estimated context size crosses the
  configured threshold, compaction runs first and the request is then
  built from the compacted history. The estimate uses the configured
  model-aware BPE tokenizer (or the `char` fallback) over the system
  prompt plus history; provider usage is recorded for per-turn/session
  statistics. Also available **manually** from the app header / session
  menu ("Compact now"), regardless of the threshold or the automatic
  compaction enable toggle.
- **What is preserved:** the most recent N turns verbatim (configurable,
  §3.14), plus whatever the summary is instructed to retain — see §4.7.
  The summary itself is inserted as a visible, collapsible
  **compaction block** in the transcript ("Context compacted — N turns
  summarized"), with its elapsed time underneath (§3.15).
- **What is archived, not deleted:** compacted turns are moved out of
  the in-context history into the session file's `archived_messages`
  (PLAN §5.3). They are no longer sent to the model, but remain
  inspectable in the session data and in exports. Nothing is silently
  destroyed.
- **How:** a dedicated summarization request to the configured
  compaction model (default: the active model) with a fixed compaction
  prompt that names what must survive (open tasks, files touched,
  decisions, errors, pending tool results). The summary is capped by
  the configured max length. If compaction fails (provider error,
  empty summary), the run proceeds with the uncompacted history and a
  warning is shown — compaction must never lose work or block the user.
- **Loop safety:** the summary block itself is never re-compacted, and
  compaction is skipped until at least `keep_last_turns` new turns have
  accumulated since the last compaction. Only one compaction runs at a
  time.
- **Enabled by default** (threshold-based), but the master toggle can
  turn it off entirely — then sessions grow until the provider rejects
  them, with a clear error instead of silent truncation.

### 3.14 Settings for controlling compaction

A dedicated **Compaction tab** in Settings (persisted in `config.toml`,
PLAN §5.4). All values apply to the next compaction; changing them never
interrupts a run in progress.

- **Enable compaction** — master on/off switch.
- **Trigger threshold** — compact when the estimated context reaches
  this percentage of the model's context window (default 80%; range
  50–95%). The estimate uses the configured BPE tokenizer or `char`
  estimate (§4.7); provider-reported usage is used for token statistics.
- **Keep last N turns verbatim** — default 4 (range 1–20). These are
  never summarized.
- **Maximum summary length** — cap on the generated summary (default
  2,000 tokens, entered as tokens; hard char cap as backstop).
- **Compaction model** — "Use active model" (default) or a dedicated
  provider + model picker, for cheaper/faster summarization.
- **Preserve in summary** — toggles for what the compaction prompt must
  retain: open tasks, files changed, decisions, errors / failed tool
  calls, pending tool results (all on by default).
- **Manual compaction** — "Compact now" button in the app header
  (disabled when there is nothing to compact or a run is active).
- **Visibility:** the app header shows the last compaction
  ("Compacted 12 turns · 42s ago · 38k → 2k tokens (est.)") and the
  current estimated context usage, so compaction is never a surprise.

### 3.15 Time elapsed for each action, underneath the action

Every action that takes time shows how long it took, in a small muted
line **underneath** the action's card (not buried in a tooltip or only
in expanded details):

- **Thinking blocks** — live "Thinking… 3.2s" while streaming; final
  "Took 12.4s" underneath once the block completes.
- **Model responses (text generation)** — elapsed time underneath each
  assistant text block, measured from request start to stream end.
- **Tool calls** — live ticking timer while running; final elapsed
  time underneath the card when it finishes (succeeded / failed /
  denied all show their elapsed time).
- **Compaction** — elapsed time underneath the compaction summary
  block (§3.13), measured from summarization request to summary stored.
- **Formatting:** `< 1s` shown as `0.8s`; seconds with one decimal up
  to 60s (`12.4s`); above that `1m 23s` (no decimals). User messages
  are not actions and show no timer.
- **Live vs frozen:** while running, the frontend ticks every ~200 ms
  from the backend-supplied start timestamp; once finished, the
  persisted `duration_ms` is shown and the timer stops. Resume renders
  the stored elapsed times exactly as they were.
- **Source of truth:** the backend stamps `started_at` / `finished_at`
  (UTC) and `duration_ms` on every timed block at completion (§4.8).
  The frontend never invents durations from its own clock. Session
  elapsed time (§3.23) is computed from these same timestamps minus
  time spent waiting for the user.

### 3.16 Tools — global tools folder ("built-ins" are pre-seeded folders)

**There is no built-in vs. custom distinction in the code.** Every tool
is a folder in one global tools directory, in exactly the same format,
loaded the same way. The tools that ship with the app (`read`,
`list_dir`, `grep`, `glob`, `write`, `edit`, `shell`) are simply tool
folders that are **pre-added to the global tools folder at install
time**; from then on they are ordinary tools the user can edit,
disable, or delete like any other. The harness binary contains no
tool implementations at all — only discovery, validation, and the
subprocess executor (§4.9).

- **Folder:** `<global-dir>/tools/`, one subfolder per tool, e.g.
  `<global-dir>/tools/read/` containing a `tool.json` manifest and
  the tool's executable (§5.5). There is deliberately **no per-project
  tools folder** — tools are global, like extensions, unlike skills
  and context which are global + per-project.
- **Seeding at install time:** the installer copies the bundled
  built-in tool folders into `<global-dir>/tools/`; the app
  guarantees the same on first launch if the installer did not (see
  §4.9 for the seeding record). Seeding never overwrites a folder
  that already exists, so user edits survive reinstalls and updates;
  an update only adds built-in tools that did not exist before. A
  deleted built-in can be brought back from Settings → Tools with
  "Restore built-in" — deleting a folder is never silently undone.
- **Discovery and explicit refresh:** the folder is scanned at startup
  before the first agent run and is scanned again when Settings → Tools
  is opened. There is no filesystem watcher or live reload; after an
  external folder change, refresh Tools settings or restart to load it.
  Each agent run builds a fresh registry from the loaded snapshot, so
  enable/disable and workspace policy changes apply to the next run.
- **Adding a tool = adding a folder.** Drop a new `<id>/` folder with a
  valid `tool.json` and its executable into `<global-dir>/tools/` and
  refresh Tools settings or restart. No code changes, no rebuild, no
  config editing.
- **One registry, one behaviour:** a valid tool is advertised to the
  model with its manifest description and argument schema and called
  exactly like any other (same cards, approvals, elapsed times, and
  export — §3.7). MCP servers join the same registry (§3.31). The
  tool set is a snapshot for each run; a run never picks up a
  half-edited tool mid-session.
- **Safety (see §4.9):** every tool is code executed as a subprocess,
  so by default it requires approval unless its manifest declares
  `side_effects: "read-only"`; it runs with the workspace as cwd, a
  timeout, and a sanitized environment (no provider API keys). An
  invalid tool is skipped with a warning, never a crash.
- **Visibility:** Settings → Tools lists every loaded tool — seeded
  and user-added, with version, `builtin` provenance, and any
  validation errors — and lets the user enable/disable any tool
  (persisted; changes take effect on the next run). Global and
  per-workspace enabled/auto-approve overrides are shown with inherit
  options, and deleted built-ins remain visible for explicit restore.
- **Internal exceptions:** `load_skill`, `ask_user`, and `todo` stay
  harness-internal Rust tools because they use in-memory registries, UI
  channels, or session-branch state; they are not folders and cannot be
  edited. All file/shell tools are folders.
- **Session todo tool:** `todo` ports Pi's `extensions/todo.ts` interface:
  `action: "read"` returns the current list and `action: "write"` replaces
  the complete array. Items have stable unique IDs, content, status
  (`pending`, `in_progress`, `completed`, `cancelled`), and priority
  (`low`, `medium`, `high`), with defaults `pending`/`medium`. Writes are
  limited to 100 items and reject duplicate IDs before changing state.
  Snapshots are stored in todo tool-result `details` and reconstructed
  from the active session branch, including archived messages after
  compaction, so reloads and forks retain the correct list. This is
  session state, not the workspace's `.rustyharness/TODO.md` file.

### 3.17 Harness-managed project files: TODO.md, SCRATCH.md, PROJECT.md

Three files in the workspace that the harness owns, maintains, and
shows in the UI — kept **inside `.rustyharness/`** so they can never
clobber a user's own root-level files:

- `<workspace>/.rustyharness/TODO.md` — the agent's live work plan as
  Markdown checkboxes. Shown in the UI in real time (file watcher)
  with **completed steps struck through**. The agent checks steps off
  and adds/removes them as it works; the file, not the transcript, is
  the source of truth. This project file is distinct from the
  session-branch `todo` tool described in §3.16.
- `<workspace>/.rustyharness/SCRATCH.md` — the agent's working memory:
  findings from web searches and tool calls it wants to keep in context.
  The harness injects it into the system prompt each turn (size-capped
  like context files), so the agent doesn't have to re-read it.
- `<workspace>/.rustyharness/PROJECT.md` — project overview and feature
  list. Visible to the user as a collapsed **"Project Summary"** panel
  above the chat, and injected into the system prompt as project
  context (distinct from hand-authored `context/` files).
- **Git-excluded:** on first open the harness seeds all three
  (PROJECT.md from the workspace `README.md` if present, else a
  template) and writes `.rustyharness/.gitignore` listing exactly
  these three — the rest of `.rustyharness/` (skills/context) may
  still be committed. Seeding never overwrites existing files.
- **System prompt contract:** the agent is instructed to keep all
  three accurate — update TODO.md before and while working, maintain
  SCRATCH.md, and update PROJECT.md when scope/features change.
  Edits to these three files are harness-owned, so they bypass
  approval prompts (they are gitignored and reversible).

### 3.18 Asking the user a question

The agent can ask the user a question via the harness-internal
`ask_user` tool (same exception class as `load_skill`): the run pauses
immediately and a **separate UI element** — a pinned panel above the
composer, not a chat bubble — appears:

- **Freeform** (open text input) or **multiple choice** (2–4 options
  plus an optional "Other" freeform field).
- The answer is recorded as the tool result and shown as a Q&A card in
  the transcript. One pending question at a time; pausing the run for a
  question counts as idle time, not session active time (§3.23).
- "Cancel run" discards a pending question. The system prompt instructs
  the agent to ask rather than guess when ambiguity would change the
  outcome, and not to ask trivia it can resolve by reading files.

### 3.19 Turn completion: test confirmation gate

When the agent signals it is done and would return control to the
user, the harness runs a verification gate before the final answer is
accepted:

- If the turn mutated files and no build/test/verification tool call
  ran and passed during the turn (also considering diagnostics,
  §3.27), the harness sends one follow-up prompt requiring the agent
  to either run the appropriate tests/build or state explicitly that
  tests were not run, and why.
- The agent's confirmation is recorded as a structured `verification`
  block under the final message. If still unverified after the
  follow-up, the answer is still delivered — but with a visible
  **"Tests not confirmed"** badge. The gate fires at most once per turn
  and never blocks the user forever. Pure Q&A turns are exempt.
- Toggleable in Settings (default on).

### 3.20 Approval prompts: collapsed summary, expanded exact command

Approvals are **collapsed cards**, not modals:

- **Collapsed (default):** tool name, one-line summary, side-effects
  tier, and Approve / Deny buttons — same card style as tool calls.
- **Expanded:** the exact execution detail — full argument JSON, the
  exact shell command string, resolved paths, cwd, and timeout.
  Nothing abbreviated; the user approves precisely what will run.
- For `write` and `edit`, the expanded card can include a unified diff
  preview computed from the workspace file, when the path is safe and
  the before/after content is available.
- Pending cards show elapsed waiting time. "Allow for session" applies
  only to that tool name. Denial returns a `denied` tool result and the
  loop continues. Auto-approve (Settings) bypasses the card but still
  logs the decision. An explicit workspace **Ask** policy overrides
  global auto-approve; an explicit workspace **Enabled** policy overrides
  the global enabled setting.

### 3.21 Context usage: total vs. current

The app header shows `42k / 128k (33%)` — current estimated
context used against the model's total window, updated after every
model request. Source: the configured model-aware BPE tokenizer or `char`
estimate (§4.7), labelled "(est.)" when estimated. Provider-reported
usage is used for per-turn/session statistics. Amber at ≥75%, red at ≥90%;
clicking opens a breakdown (system prompt, skills/context, history,
attachments). The total comes from capability probing (§3.26), a user override in
Settings, or a conservative default when unknown.

### 3.22 Attach / reference files from the chat box

- Typing `@` in the composer opens a fuzzy file picker
  (workspace-relative, respects `.gitignore`); selected files become
  attachment chips in the composer. Drag-and-drop onto the composer
  also attaches. Chips can be removed with ×.
- Attached files are sent with that turn only, as a separate context
  block (contents inlined for text files), with a token estimate shown
  on the chip. Exceeding the attachment budget refuses the send with a
  clear message rather than silently dropping files. Binary/image
  attachments are refused in v1 (vision support follows capability
  probing, §3.26).
- Distinct from persistent `context/` files and from the agent's own
  SCRATCH.md (§3.17).

### 3.23 Session stats

A compact stats line in the sidebar and composer footer shows turn
count, total tokens split into **in** and **out**, and **session elapsed
time — active time only**, excluding time spent waiting for the user
(between turn end and the next message, plus approval/question pause
time during a run). The backend tracks active/idle intervals and
persists `active_ms` / `idle_ms` and token totals in the session file
(§5.3); the line is live while a run is active and final afterwards.
Stats are included in exports.

### 3.24 Token usage per turn

Every completed turn gets a footer: `↑ 18.2k · ↓ 1.4k · 19.6k total
· model · Took 42s` (in / out / total, model, duration). Source:
provider usage on the stream-finish chunk when present, else an
estimate labelled "(est.)". Persisted per turn so resume and export
show it. This is the per-turn counterpart to §3.23's session aggregate.

### 3.25 Tool execution correctness: validate, truncate, parallelise

- **Validate arguments before execution:** tool-call arguments are
  validated against the tool's `args_schema` (JSON Schema) in the
  harness before anything is spawned. Invalid arguments return a
  structured error result to the model (naming the failing field) and
  the tool never runs. (Previously only the schema itself was
  validated.)
- **Truncate huge outputs:** tool output is capped (default 200 lines
  / 32 KiB, configurable). Oversized output keeps head and tail with a
  clear marker in the middle: `… [N lines omitted] …`. Applies to all
  tools — a `grep` or `shell` flood must not blow the context window
  and defeat compaction.
- **Parallel read-only calls:** consecutive `read-only` tool calls in
  one model response execute concurrently (bounded, e.g. 4 at a time)
  and their results are appended in the model's original order.
  Mutating and approval-gated calls stay sequential.

### 3.26 Capability probing at select time

When the user picks a provider + model, the harness probes its
capabilities before the next turn: context window, max output tokens,
and support for tools, reasoning/thinking, and vision — inferred
from `/models` metadata where present and cached in config. When
metadata is insufficient, a lightweight probe request is made (or the
capability stays "unknown" rather than guessed); probe failures never
block selection, and user overrides in Settings always win.

The model picker shows capability badges (Tools / Thinking / Vision /
context size); the thinking control is disabled with a hint when
reasoning is unsupported, and tool-less models get a clear warning.
This populates the per-model flags of §3.12 instead of relying on
manual entry alone.

### 3.27 Automatic failure surfacing (diagnostics)

After a batch of mutating tool calls, the harness runs a configured
diagnostics check — auto-detected from the project (`cargo check`,
`npm run build` / `tsc`, `pytest`, …) or user-overridden in Settings —
with a timeout. Failures are injected as system-level feedback to the
agent before its next request, so the agent sees compiler/test errors
without having to re-run anything itself. Diagnostics appear as a
card (command, exit code, key errors, elapsed underneath, §3.15);
passes are silent. Settings: auto-run on/off, command override,
include warnings. Only failures and timeouts enter the model's
context, truncated per §3.25.

### 3.28 Workspace file tree

The sidebar shows an expandable/collapsible file tree of the active
workspace (lazy-loaded, respects `.gitignore`, collapse state
persisted per workspace). Edited files are marked: an indicator for
files changed by the agent this session (from the session's tool-call
record) distinct from plain git-modified files (§3.10). Clicking a
file previews it or attaches it to the chat (§3.22); v1 has no
built-in editor.

### 3.29 Secret detection in tool results

Before a tool result reaches the model, the harness scans it for key/
token patterns (`sk-…` keys, `Bearer …`, `*_KEY=` / `*_TOKEN=`
assignments, private-key blocks). Matched values are replaced with
`[REDACTED]` in the result sent to the model, its structured details,
tool-call arguments, approval payloads/diffs, and what is persisted or
shown, so secrets never leak into exports. The result card
gets a **red border and a "Possible secret detected — redacted"
** badge, and the agent is told a redaction happened so it doesn't
retry the same call in a loop. Detection is on by default (Settings
toggle) and recorded without storing the secret value itself.

### 3.30 Fork session at this point

Every message has a **"Fork session here"** action: a new session in
the same workspace containing the transcript up to and including that
message (plus compaction state as of that point), titled "Fork of
<original>". The fork is independent thereafter. Fork is
transcript-only — the working tree is shared, so it does not rewind
files (use undo, §3.34, for that); the UI says so.

### 3.31 MCP servers as tools

Settings → MCP tab: add servers as **stdio** (command + args + env)
or **Streamable HTTP** (URL + headers), persisted in `config.toml`
under `[mcp.servers.*]`. At launch (MCP connections are not refreshed
by the Tools settings refresh), the harness initializes each enabled
server, discovers its
tools via `list_tools`, and merges them into the registry as
`mcp:<server>:<tool>`, going through the same pipeline as folder
tools: approval (default mutating), argument validation, truncation,
elapsed times, and version recording. A server that fails to connect
at launch is disabled with an error shown in the MCP tab; the app
still launches. Global only (no per-project MCP in v1); MCP connection
changes require a restart. The MCP editor supports stdio environment
variables and HTTP headers.

### 3.32 Tool versioning & resume warnings

Every `tool_call` block records the `tool_version` used at call time
(manifest `version`, or MCP server version), and each session stores
a snapshot of the versions it used. On resume, the harness compares
the snapshot with currently loaded tools: if a tool's version changed,
was disabled, or was removed, a banner lists the affected tools
("`read` was v1.0.0 when this session ran; it is now v1.1.0 — history
shows what it did then"). History is never rewritten; the run
continues with current tools.

### 3.34 Themes

The app's visual design is data, not code. A theme is a JSON file
in `<global-dir>/themes/` (seeded with `default.json` and
`frosted-glass.json` on first launch; users may drop in their own),
structured like a DESIGN.md
design system: `name`, `version`, `description`, and token groups
`colors` (light + dark palettes), `typography`, `spacing`,
`radius`, and `components`. The backend scans the folder at
startup (`list_themes`), validates manifests, and reports invalid
files as warnings. Settings → General populates the theme
dropdown from that scan; selecting a theme persists
`general.theme` (theme id) and `general.theme_mode`
(`system`/`light`/`dark`) to `config.toml`. The frontend applies
the selected theme by setting CSS custom properties consumed via
semantic Tailwind tokens (`surface`, `ink`, `muted`, `line`,
`accent`, status colors), so no component hard-codes palette
classes. Built-in `default` reproduces the pre-themes design.

### 3.35 Settings completeness (audit)

Every user-facing behaviour that can be configured must be
editable in Settings and persisted to `config.toml`, read at
startup — the portability principle: copying the global
directory moves the whole installation. The current settings include
provider custom headers and thinking-style overrides, full model
capability overrides, compaction controls, diagnostics, themes,
`turn_cap`, `verification_tools`, and the `tokenizer` setting
(`auto`, `cl100k_base`, `o200k_base`, or `char`). Workspace tool
policies are stored in `workspaces.json`; global tool state is stored
in `tools-disabled.json`. Settings round-trip tests cover the general
configuration fields.

### 3.33 Steer mid-run

A **steer toggle** in the composer (default **Queue**) lets the user
send while a run is active:

- **Queue (default):** messages become queued chips above the composer
  (cancellable) and are sent in order after the current turn finishes.
- **Steer (toggle on):** the message is injected at the next safe
  point in the loop — between tool batches or before the next model
  request, never mid-stream — and appears in the transcript marked
  "steered", so the agent redirects without losing work.

The toggle is a persisted global setting. During approval/question
pauses, steered messages wait until the pause resolves.

### 3.34 Undo last turn (checkpoints)

Before the **first mutating tool call** of a turn, the harness takes
a checkpoint (see §4.10): verified pre-turn and post-turn filesystem
snapshots, with the legacy git patch/pre-image data retained for
compatibility. "Undo last turn" (app header) restores the snapshot
and appends an "Undid turn N" note to the transcript. Undo is disabled
when there is no checkpoint, or refused with a conflict warning when
the working tree has unrelated changes since the checkpoint, rather
than clobbering them. Symlinks, unreadable directories, and non-UTF-8
paths make a snapshot incomplete instead of being silently omitted.
Checkpoints are kept for the last 5 turns per session and stored
outside the workspace, never committed. Read-only-only turns create
no checkpoint.

## 4. Key design decisions

### 4.1 Provider abstraction

One trait (`ChatProvider`) with a single OpenAI-compatible
implementation in v1. All requests go through it, so a second provider
family (Anthropic, etc.) later is a new impl, not a refactor. Streaming
is SSE over `reqwest`, parsed incrementally.

### 4.2 Agent loop

`user turn → build context (skills/context + PROJECT.md/SCRATCH.md +
attachments) → [checkpoint before first mutation, §3.34] → stream
completion → validate args (§3.25) → approve (§3.20) → execute
read-only batch in parallel / mutating calls sequentially → diagnostics
pass (§3.27) → append results → [ask_user pause / steer injection,
§3.18/§3.33] → repeat until the model stops or a turn cap is hit →
verification gate (§3.19) → final answer`. Cancellation via a token
checked between stream chunks and tool batches. Tool-call results are
returned to the model as `role: "tool"` messages; the loop must be
robust to malformed tool-call JSON (record an error result, continue,
don't crash).

### 4.3 Session storage

**v1: one JSON file per session** under `<global-dir>/sessions/`,
written atomically (temp file + rename) after each turn. Human-readable,
trivially portable, matches the export format. Every session file
carries `schema_version` for migrations, per-turn token usage,
session stats (`active_ms` / `idle_ms`, §3.23), and the tool versions
used (§3.32). Search scans titles and both current and archived message
content; JSON import assigns a fresh ID. SQLite remains a future option
only if very large transcripts or scale require it.

### 4.4 Thinking-level mapping

The normalized enum (§3.12) is translated per provider at request-build
time. Unknown/missing fields must be *omitted*, not sent as defaults —
many compatible servers reject unknown params. Each mapping is unit
tested against recorded request fixtures.

### 4.5 Security / permissions

- Read-only tools (manifest `side_effects: "read-only"`, e.g. the
  seeded `read`/`grep`/`list_dir`) run freely.
- Mutating tools (default `side_effects: "mutating"`, e.g. the seeded
  `write`/`edit`/`shell`) require approval the first time per session
  (allow once / allow for session / deny), unless the user has enabled
  "auto-approve" in Settings. Denials are recorded in the transcript.
- Approval is decided by the tool's own manifest, not by a hard-coded
  list of names. The harness-owned project-file exemption is an explicit
  opt-in manifest capability (`harness_file_bypass`), never inherited by
  `shell` or another tool with an extra `path` argument.
- Every tool runs with the workspace as cwd, a timeout, and captured
  stdout/stderr capped in size. No sandboxing in v1 (documented risk);
  a sandboxed executor is a v2 item.
- Bundled file tools resolve paths against the
  `RUSTYHARNESS_WORKSPACE` environment variable / working directory
  and reject absolute paths and `..` traversal outside that root.
  Custom subprocess tools remain responsible for their own confinement;
  the harness passes the root and does not claim a general sandbox.
- Markdown output is sanitized; file paths from tool calls are resolved
  against the workspace root and path-traversal outside it is blocked
  unless explicitly allowed.
- All tools (§3.16), seeded and user-added alike, run as subprocesses
  with a sanitized environment (`env_clear` + a fixed allowlist —
  never provider API keys), cwd set to the workspace, and a per-tool
  timeout; they require approval unless declared read-only. See §4.9.
- Approval is a collapsed card whose expanded view shows the exact
  command/arguments (§3.20) — inline card, not a modal.
- Tool results are scanned for secrets before reaching the model and
  are redacted + flagged when matched (§3.29).

### 4.6 Extensions execution model

Current v1 is declarative-only (manifest + contributed skills/context/
tool references). Native and WASM extension execution are outside the
current scope; no executable extension runtime is included. The manifest
format remains forward-compatible if a sandboxed runtime is considered
later.

### 4.7 Compaction design

- **Trigger check lives in the agent loop**, before building the
  request (PLAN §4.2), using the active model's context window
  (`ModelInfo.context_window`, from `/models` when the server reports
  it, else user-set in Settings, else a conservative default).
  Token estimate: the configured tokenizer over the serialized
  in-context history (system prompt + skills/context + messages).
  `auto` selects `o200k_base` for recognized newer GPT models and
  `cl100k_base` otherwise; `char` retains the legacy chars/4 fallback.
  BPE initialization failure also falls back to chars/4. Provider
  `usage` is recorded for per-turn/session statistics, while current
  context and compaction estimates remain tokenizer-based. Estimates
  are labelled as estimates in the UI.
- **Summarization is a separate, non-tool-calling request** using the
  same `ChatProvider` trait, with a versioned compaction prompt
  (kept in `harness-core`, unit-tested for required preservation
  sections). It uses the configured compaction model/thinking
  (default: active model, thinking off for speed).
- **Compaction is transactional:** the summary is validated (non-empty,
  within cap) before any history is replaced. On failure the original
  history is untouched and the attempt is recorded as a failed
  compaction event, not a summary block.
- **Archive, don't delete** (PLAN §3.13): compacted messages move to
  `archived_messages` in the session file, so exports and debugging
  still see the full history. The in-context history becomes
  `[compaction summary] + [kept recent turns]`.

### 4.8 Elapsed-time measurement

- Timed blocks (`thinking`, text, `tool_call`, `compaction`) carry
  `started_at`, `finished_at`, and `duration_ms` (PLAN §5.3). The
  backend records wall-clock timestamps with `Instant` for duration
  and `SystemTime`→UTC for the stamps; durations are computed
  server-side and persisted with the block.
- Streaming events carry `started_at` so the frontend can tick a live
  timer; the final event carries the authoritative `duration_ms` and
  the frontend stops ticking. A single shared `formatElapsed(ms)`
  helper is used everywhere so formatting cannot drift between cards.

### 4.9 Tools — global folder design

- **Seeding:** built-in tool folders are bundled with the app (built
  from `builtin-tools/`, one small binary + `tool.json` per tool —
  native binaries, so no Python/Node runtime dependency). The
  installer copies them into `<global-dir>/tools/` when it can resolve
  the global directory, and the app seeds on first launch if they are
  not already there. A `<global-dir>/tools/.seeded.json` record
  (seeded version + tool ids) makes this idempotent: existing folders
  are never overwritten, updates only add ids not yet recorded, and
  deleting a folder never triggers a re-seed — restoring is an
  explicit Settings → Tools action.
- **Discovery:** at startup, before any agent run, scan
  `<global-dir>/tools/*/` in sorted order — seeded and user-added
  tools are discovered by exactly the same code path. Each subfolder
  must contain `tool.json` whose `id` matches the folder name. Opening
  Settings → Tools refreshes folder discovery and missing built-ins;
  there is no watcher. Each run builds a fresh registry from that loaded
  snapshot (PLAN §3.16).
- **Validation (fail soft):** parse the manifest, check required
  fields, validate `args_schema` as JSON Schema, and check the
  `executable` exists and stays inside its tool folder (no absolute
  paths, no `..`). Any failure → skip that tool, record the error for
  the Settings → Tools list, log a warning, and keep launching.
- **Registry merge:** there is no built-in priority. If two folders
  declare the same `id` or `name`, the first in sorted order wins and
  the later one is rejected and reported; the model never sees two
  tools with the same name. (In practice this is how a user shadows a
  built-in: edit or replace its folder.)
- **Internal tools:** `todo` is also injected directly into provider
  requests by the agent loop. It is sequential, does not execute a
  subprocess, and does not trigger filesystem approvals, checkpoints,
  diagnostics, or mutation counters. Its snapshots persist in tool-result
  details for session-branch reconstruction.
- **Execution protocol (§5.5):** the harness spawns the executable
  with the workspace as cwd, writes the tool-call arguments as JSON on
  stdin, and reads the result from stdout — JSON
  `{ "content": "…", "is_error": false }` or plain text (treated as
  successful content). Non-zero exit or unparseable output becomes a
  tool error result, never a harness crash. `.bat`/`.cmd`/`.ps1`
  executables are run via their platform interpreter; other files must
  be directly executable (executable bit on Unix).
- **Isolation:** `env_clear()` plus a fixed allowlist (`PATH`,
  `HOME`/`USERPROFILE`, `SYSTEMROOT`, `TEMP`/`TMP`, `LANG`, …) and two
  harness-set variables, `RUSTYHARNESS_WORKSPACE` and
  `RUSTYHARNESS_TOOL_ID`. Provider API keys are never inherited.
  `timeout_seconds` (default 60) terminates the whole process tree and
  reports a timeout error. Unix uses process groups; Windows uses an
  isolated job-object wrapper with a tree-kill fallback, and inherited
  pipes are closed on failure paths.
- **Permissions:** `side_effects` defaults to `mutating`, so approval
  applies exactly as for the seeded `write`/`edit`/`shell` (§4.5).
  Only an explicit `side_effects: "read-only"` declaration opts out.
- **Before spawning:** the harness validates the call's arguments
  against `args_schema` (JSON Schema); invalid arguments return a
  structured error to the model and the tool never runs (§3.25).
  Output is truncated head-and-tail with a `… [N lines omitted] …`
  marker (§3.25), and each call records its `tool_version` (§3.32).
- **Future (not current scope):** WASM-component tools (sandboxed, same
  manifest shape) could replace subprocess execution later without
  changing the registry or model-facing interface. This is separate
  from the excluded native/WASM extension runtimes.

### 4.10 Checkpoints & undo

- **Trigger:** the first mutating tool call of a turn, after approval
  and before execution. Read-only-only turns take no checkpoint.
- **Capture:** in git workspaces, a `git diff` patch against HEAD plus
  copies of untracked and deleted files; in non-git workspaces, pre-image
  copies. Every checkpoint also stores complete pre-turn and post-turn
  filesystem snapshots for verified restore.
- **Restore:** compare the current workspace with the post-turn snapshot
  first; on conflict or an incomplete/unreadable snapshot, abort and list
  the conflicting files. Otherwise restore the pre-turn snapshot. Undo
  never rewrites the transcript — it appends an "Undid turn N" note.
- **Retention:** last 5 checkpoints per session, stored under
  `<global-dir>/checkpoints/<session-id>/` (outside the workspace, so
  undo never pollutes the tree), pruned as new checkpoints are taken
  and deleted with the session.

## 5. Layout & data

### 5.1 Global directory

Resolved with the `directories` crate as
`ProjectDirs::from("", "", "RustyHarness").data_dir()` (ADR 0013):

- Windows: `%APPDATA%\RustyHarness\data\`
- macOS: `~/Library/Application Support/RustyHarness/`
- Linux: `~/.local/share/RustyHarness/`

```
<global-dir>/
  config.toml            # providers (keys redacted), settings, tokenizer, MCP
  workspaces.json        # stable workspace IDs + per-workspace tool policies
  tools-disabled.json    # global tool enable/disable state
  skills/                # global skills
  context/               # global context files
  extensions/            # global declarative extensions
  extensions.json        # extension enable/disable state
  disabled-skills.json   # skill enable/disable state
  themes/                # default + user theme manifests
  tools/                 # all tools: seeded built-ins + user tools (§3.16)
  sessions/              # <workspace-id>/<session-id>.json
  checkpoints/           # <session-id>/ verified checkpoints
  logs/                  # structured application logs
```

### 5.2 Project directory

```
<workspace>/
  .rustyharness/
    skills/              # project skills (override global by name)
    context/             # project context files
    TODO.md              # harness-managed, gitignored (§3.17)
    SCRATCH.md           # harness-managed, gitignored (§3.17)
    PROJECT.md           # harness-managed, gitignored (§3.17)
    .gitignore           # lists exactly the three files above
```

### 5.3 Session file (sketch)

```json
{
  "id": "…uuid…",
  "workspace_id": "…uuid…",
  "title": "Fix flaky test in auth module",
  "created_at": "…", "updated_at": "…",
  "schema_version": 1,
  "provider_id": "…", "model": "…", "thinking_level": "high",
  "stats": { "prompt_tokens": 84100, "completion_tokens": 12300,
             "active_ms": 2460000, "idle_ms": 10800000 },
  "messages": [
    { "id": "…", "role": "user", "created_at": "…", "blocks": [
        { "type": "text", "text": "…" } ] },
    { "id": "…", "role": "assistant", "created_at": "…", "blocks": [
        { "type": "thinking", "text": "…", "collapsed": true,
          "started_at": "…", "finished_at": "…", "duration_ms": 12400 },
        { "type": "text", "text": "…",
          "started_at": "…", "finished_at": "…", "duration_ms": 8310 },
        { "type": "tool_call", "tool": "read", "tool_version": "1.2.0",
          "args": { "path": "…" },
          "status": "succeeded", "result": "…", "duration_ms": 42,
          "started_at": "…", "finished_at": "…", "collapsed": true },
        { "type": "compaction", "text": "<summary>",
          "compacted_turn_count": 12, "kept_turn_count": 4,
          "model": "…", "tokens_before": 38000, "tokens_after": 2000,
          "started_at": "…", "finished_at": "…", "duration_ms": 6100 }
    ] }
  ],
  "archived_messages": [ /* turns removed by compaction, kept for audit/export */ ]
}
```

Block-based messages (not flat strings) are what make thinking/tool
cards, resume, and export all fall out naturally. Every timed block
(`thinking`, `text`, `tool_call`, `compaction`) carries
`started_at`/`finished_at`/`duration_ms` (§4.8), and `archived_messages`
holds turns removed by compaction (§3.13) without deleting history.
Turn records also carry per-turn token usage (§3.24) and any
`verification` (§3.19) / `question` (§3.18) blocks; `stats` holds the
session aggregates (§3.23).

### 5.4 Compaction settings schema

Stored under `[compaction]` in `config.toml` (PLAN §3.14):

```toml
[compaction]
enabled = true
trigger_percent = 80        # 50–95% of context window
keep_last_turns = 4         # 1–20
max_summary_tokens = 2000
use_active_model = true     # false → use compaction_provider_id / _model
compaction_provider_id = "…"
compaction_model = "…"
preserve_open_tasks = true
preserve_files_changed = true
preserve_decisions = true
preserve_errors = true
preserve_pending_tool_results = true
```

Token estimation is a general setting rather than a compaction setting:

```toml
[general]
tokenizer = "auto"  # auto | cl100k_base | o200k_base | char
```

### 5.5 Tool layout & manifest

The seeded built-in tools (`read`, `list_dir`, `grep`, `glob`,
`write`, `edit`, `shell`) ship as folders in exactly this format;
they are built from `builtin-tools/` and copied into `<global-dir>/tools/`
at install/first launch (§4.9). Seeded manifests carry
`"builtin": true` for provenance only — format, protocol, permissions,
and execution are identical for every tool.

```
<global-dir>/tools/
  word-count/
    tool.json          # manifest (required)
    word-count.py      # executable / script (path given by manifest)
  docker-ls/
    tool.json
    docker-ls.sh
```

`tool.json` sketch:

```json
{
  "id": "word-count",            // must match the folder name
  "name": "word_count",          // name the model calls (snake_case)
  "version": "1.0.0",
  "description": "Count words and lines in a text file.",
  "executable": "./word-count.py", // relative to the tool folder
  "args_schema": {
    "type": "object",
    "additionalProperties": false,
    "properties": { "path": { "type": "string" } },
    "required": ["path"]
  },
  "side_effects": "read-only",   // or "mutating" (the default)
  "timeout_seconds": 30,
  "builtin": false,              // true only on pre-seeded built-ins
  "harness_file_bypass": false   // optional explicit project-file exemption
}
```

Protocol: harness → tool is the argument JSON object on stdin; tool →
harness is stdout JSON `{ "content": "…", "is_error": false }` or plain
text. The tool sees the workspace as its working directory and the
`RUSTYHARNESS_WORKSPACE` / `RUSTYHARNESS_TOOL_ID` environment variables.
A sample tool ships in `docs/examples/tools/`. The internal `todo` tool
is not a seeded folder; its Pi-compatible schema and implementation live
in `crates/harness-core/src/todo.rs`.

### 5.6 MCP server configuration

Stored under `[mcp.servers.<id>]` in `config.toml` (§3.31):

```toml
[mcp.servers.github]
transport = "stdio"            # or "http"
command = "npx"                # stdio only
env = { TOKEN = "…" }
url = "https://…/mcp"          # http only
headers = { Authorization = "Bearer …" }
enabled = true
```

## 6. UX layout

```
┌────────────┬───────────────────────────────────────────────────┐
│ Sidebar    │  Provider · Model ▾   Thinking: High ▾ · 42k/128k │
│            │───────────────────────────────────────────────────│
│  + Add     │  ▸ Project Summary (collapsed)                    │
│  workspace │───────────────────────────────────────────────────│
│            │  ┌─ user message ─────────────────────────────┐   │
│  ▸ proj-a  │  └────────────────────────────────────────────┘   │
│     sess 1 │  ┌─ assistant ─────────────────────────────────┐   │
│     sess 2 │  │ ▸ Thinking (collapsed)                       │   │
│            │  │   Took 12.4s                                │   │
│  ▾ src/    │  │ rendered markdown …                         │   │
│  ▸ tests/  │  │   Took 8.3s · ↑18.2k ↓1.4k                 │   │
│            │  │ ▸ tool: edit src/main.rs — succeeded         │   │
│  Git       │  │   Took 1.1s                                 │   │
│  branch    │  └────────────────────────────────────────────┘   │
│  ● file.rs │───────────────────────────────────────────────────│
│            │  ┌─ composer ─────────────────────────────────┐   │
│            │  │ @file · Type a message…        [ Queue ▾ ]   │   │
│            │  └────────────────────────────────────────────┘   │
│            │  42k/128k · 12 turns · 84k tokens · 41m active    │
└────────────┴───────────────────────────────────────────────────┘
│  Settings — Providers · Tools · MCP · Compaction · General · Ext. │
└───────────────────────────────────────────────────────────────┘
```

## 7. Phasing (implementation roadmap)

The current tree is beyond the original greenfield milestones: the v1
backend, frontend, tools, persistence, compaction, and polish work are
present. The table remains useful as a historical roadmap; `TODO.md`
contains the detailed checklist and remaining manual QA items.

| Milestone | Contents | Exit criteria |
|---|---|---|
| **M0 — Investigate** | Toolchain, Tauri-vs-egui spike, provider streaming spike, git2-vs-CLI spike, extension model decision | ADRs written; TODO Phase 0 complete |
| **M1 — Skeleton** | Cargo workspace, Tauri shell, empty sidebar + settings shell | App launches, `cargo test`/`npm run build` green in CI |
| **M2 — Harness core** | Provider client + streaming, agent loop, folder-based tools (seeded built-ins + user tools), session store; tool execution correctness (arg validation, truncation, parallel read-only) | Headless test drives a mock provider through a tool call end-to-end; a drop-in tool folder is callable after restart |
| **M3 — Chat UI** | Markdown, thinking/tool cards, composer, session new/resume, export | Full chat works against a local OpenAI-compatible server |
| **M4 — Workspace features** | Skills + context loading, git status/diffs, provider settings + model/thinking switching | Workspace features demonstrable |
| **M4.5 — Compaction & elapsed times** | Compaction engine (threshold + manual), compaction settings, elapsed-time display underneath every action | Long session compacts automatically and manually; every action shows its elapsed time |
| **M4.6 — Agent interaction & trust** | ask_user, verification gate, approval cards, steer mid-run, fork sessions, diagnostics surfacing, checkpoints/undo | Agent asks instead of guessing, confirms tests, work is undoable |
| **M4.7 — Visibility & safety** | Project files, context meter, per-turn + session stats, file tree, attachments, secret highlighting, MCP tools, tool versioning | User can see context, tokens, and changes; secrets stay out of the model |
| **M5 — Extensions & polish** | Extension manifests, settings polish, packaging, docs | Installable builds for Windows/macOS/Linux |

## 8. Testing strategy

- **Rust unit/integration tests** per crate; provider tests against a
  local mock HTTP server (recorded SSE fixtures incl. reasoning deltas
  and tool calls); git tests against temp repos; skills/context tests
  with fixture directories.
- **Frontend tests** for rendering components (markdown sanitization,
  collapsible cards, export formatting, `formatElapsed`, live-timer
  stop on completion) with Vitest/Testing Library.
- **Compaction tests** with a mock provider: threshold trigger,
  recent-turn preservation, archiving (no history loss), failure
  fallback, loop prevention, and settings clamping.
- **Tool tests** with fixture tool folders: seeding (first launch,
  no overwrite of edited folders, new ids only on update, restore),
  manifest validation, duplicate id/name (first sorted wins), invalid
  manifest skipped without crashing launch, stdin-JSON/stdout
  protocol, env sanitization, timeout, and approval tier by
  `side_effects`; plus unit tests for each seeded tool binary against
  a temp workspace.
- **Interaction tests** with a mock provider: ask_user pause/resume,
  verification gate (missing tests → follow-up; unverified badge),
  approval expansion and safe write/edit diff previews, steer queue vs
  inject, fork independence, checkpoint undo + conflict refusal,
  diagnostics injection, session search/import, and workspace policy
  precedence.
- **Tokenizer/checkpoint tests**: model-aware BPE selection and char
  fallback, provider-usage statistics, archived-message export, and
  snapshot rejection of symlinks, unreadable directories, and non-UTF-8
  paths.
- **Visibility/safety tests**: project-file seeding + live TODO
  strike-through, context-meter math, per-turn/session stats
  active-time accounting, capability probing (metadata + override),
  file-tree edited marks, secret detection/redaction, MCP mock-server
  tool discovery/call, tool-version resume warnings, argument
  validation, output truncation marker, parallel read-only ordering.
- **Manual QA checklist** per feature, kept in `TODO.md`, run against
  LM Studio/Ollama (local, no key) and one cloud endpoint.
- CI: `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`,
  frontend lint + tests + build on Windows/macOS/Linux.

## 9. Current decisions and remaining questions

The Phase 0 decision gates have been resolved and recorded in
`docs/adr/`. The current implementation uses:

1. **Shell:** Tauri 2 with a React/TypeScript frontend.
2. **Skills:** `activation: always` is injected up front; other skills
   are loaded on demand with the internal `load_skill` tool. Trigger
   metadata is retained, but keyword auto-injection is not used in v1.
3. **Secrets:** OS keyring first, with a clearly marked restricted-file
   fallback when the keyring is unavailable.
4. **Git:** `git2` for status, diffs, and checkpoint compatibility.
5. **Sessions:** atomic JSON files, with search and JSON import; SQLite
   is only a future scale option.
6. **Approvals:** inline collapsed cards with exact arguments and safe
   write/edit diff previews, not modals.
7. **Compaction:** a fixed versioned prompt with preservation toggles;
   manual compaction runs and reports "nothing to compact" when appropriate.
8. **Token estimation:** model-aware BPE (`auto`, `cl100k_base`,
   `o200k_base`) with a `char` fallback for context/compaction estimates;
   provider usage is recorded for token statistics.
9. **Tools:** native Rust built-ins and subprocess folder tools with
   stdin-JSON; discovery is refreshed explicitly from Tools settings.
10. **Diagnostics:** auto-detected project checks run after mutating
    batches, with a configurable command and timeout.
11. **Checkpoints:** verified pre/post snapshots plus legacy patch and
    pre-image data; conflicts refuse restore.
12. **MCP:** a hand-rolled JSON-RPC client supporting both stdio and
    Streamable HTTP (the `rmcp` fallback decision is recorded in ADR 0009).
13. **Steering:** injection between tool batches, never mid-tool.
14. **Extensions:** declarative manifests only. Native and WASM
    extension execution are outside the current scope.

### Remaining questions / future work

- Should root-level conventional files (`AGENTS.md`, `MUSE.md`) be
  auto-loaded in addition to `context/` folders?
- Should the compaction prompt template become user-editable?
- Should secret detection gain a per-workspace allowlist for legitimate
  test fixtures?
- Could WASM-component *tools* be added later behind the existing
  subprocess registry protocol? This is separate from the excluded
  native/WASM extension runtimes.
- Live provider and GUI QA remains a release checklist item; automated
  tests do not replace testing against real endpoints and the desktop
  shell.

## 10. Code review (current pass)

This section preserves the original static review of the Rust backend,
Tauri command layer, and React/TypeScript frontend for traceability. The
bug-fix pass subsequently remediated all 12 findings below. Automated
checks pass (`cargo fmt`, `cargo clippy -D warnings`,
`cargo test --workspace`, frontend tests/lint/build); live provider/GUI
QA remains a manual release step.

### Remediation status

| Original finding | Current state |
|---|---|
| 1. Workspace routing | Fixed: `send_message` uses the explicit workspace/session target. |
| 2. Symlink confinement | Fixed: discovery/project paths and recursive grep reject escapes. |
| 3. Incomplete streamed calls | Fixed: malformed calls produce protocol errors. |
| 4. Checkpoint/mutation timing | Fixed: validation/approval precedes checkpoints; failures are not counted as mutations. |
| 5. `ask_user` transcript/schema | Fixed: calls are persisted and arguments validated. |
| 6. Session fork archives/stats | Fixed: forks retain only prefix archives and transcript statistics. |
| 7. MCP lifecycle/health/context | Fixed: health is recorded, stdio children are cleaned up, and workspace context is passed. |
| 8. Context precedence/overflow | Fixed: user/project precedence and overflow reporting are preserved. |
| 9. Provider completion/transport | Fixed: incomplete finishes are surfaced, timeouts are configured, and usage options are compatibility-aware. |
| 10. Smaller correctness issues | Fixed: empty reads, initial staged diffs, checkpoint deletion, and approval timers. |
| 11. Sensitive configuration | Fixed: IPC values are redacted/merged safely, credentials are deleted, and temp files are restricted first. |
| 12. Stale frontend state/context meter | Fixed: run/selection guards, transcript rebuilds, session replacement, staged-file routing, and a backend context breakdown are used. |

### Original bugs and risks, in priority order (remediated)

1. **Critical — workspace routing in `send_message`.**
   `src-tauri/src/commands.rs` loads the session using
   `backend.active.workspace_id`, but `select_workspace` never sets that
   field and the frontend does not pass a workspace ID. The field is only
   set for an active run and cleared afterward. A fresh launch or a send
   after cancellation can therefore return `no workspace selected`, and
   workspace selection is not a reliable routing input.
2. **High — workspace confinement can be bypassed through symlinks.**
   Project-file seeding/reading and context/skill discovery use raw paths
   and `read_to_string`/`write` without canonical no-follow checks
   (`crates/skills/src/project.rs`, `context.rs`, and `skill.rs`). The
   built-in `grep` also recurses through `Path::is_dir()` without checking
   each entry with `symlink_metadata` (`builtin-tools/src/bin/grep.rs`).
   A crafted workspace can read outside files into prompt/tool output or
   make project-file seeding write through a symlink.
3. **High — incomplete streamed tool calls are silently discarded.**
   `ToolCallAccumulator::finish` filters out calls missing an ID or name
   (`crates/provider/src/chunk.rs`). The loop then treats an empty call
   list as a normal final response, or executes only the complete subset,
   instead of returning a structured tool/protocol error
   (`crates/harness-core/src/loop_.rs`).
4. **Medium — checkpoint and mutation accounting happen at the wrong
   time.** The checkpoint hook runs before argument validation and
   approval, so denied/invalid calls can create checkpoints. Failed
   mutating calls also unconditionally set `mutated_any`,
   `batch_mutated`, and `stats.mutations`, causing inaccurate stats and
   unnecessary verification/diagnostics work.
5. **Medium — `ask_user` is not represented as a tool call in the
   transcript.** Its branch records only the answer as a `ToolResult`; it
   never opens a `ToolCall` block or persists the question. Arguments are
   also not validated against the advertised schema.
6. **Medium — session forks are not point-in-time and lose statistics.**
   `Session::fork` clones *all* archived messages whenever the kept prefix
   contains any compaction block, including archives from later
   compactions, and resets `stats`/`turns` to empty despite retaining the
   transcript (`crates/store/src/session.rs`).
7. **Medium — MCP lifecycle and status are incomplete.** The Tauri loader
   never populates `Backend.mcp_health`, so the MCP UI can report healthy
   servers as unhealthy. Stdio clients do not use `kill_on_drop`, and the
   app never calls `shutdown`; failed handshakes or shutdown can leak
   server processes. Stdio MCP tools also do not receive the workspace
   cwd/environment through `ToolContext`.
8. **Medium — context precedence and overflow reporting are wrong.**
   Extension context roots are processed after global/project roots and
   unconditionally replace same-named entries, contrary to the documented
   user/project precedence. `ContextReport.overflow` is discarded when
   prompt sources are built, so overflow is not surfaced to the user.
9. **Medium — provider completion and transport handling need hardening.**
   `FinishReason::Length` and `ContentFilter` are treated like ordinary
   final responses, with no truncation/filter warning. The provider
   client has no HTTP timeout, and every request unconditionally includes
   OpenAI-specific `stream_options.include_usage`, which can reduce
   compatibility with other OpenAI-compatible servers.
10. **Smaller confirmed correctness issues.** Reading an empty file with
    the built-in `read` tool returns an invalid-range error; staged diffs
    in a repository with no HEAD use the wrong diff direction; deleting a
    session leaves its checkpoints behind; and `ApprovalCard` does not
    reset its waiting timestamp when the prompt ID changes.
11. **Security-sensitive configuration is exposed or retained.**
    Provider custom headers and MCP environment/header values are
    serialized back to the frontend verbatim, so credentials placed in
    those fields are not masked. Deleting a provider also leaves its
    keyring credential behind. Fallback-config permissions are applied
    only after the temporary file has been written.
12. **Frontend state can become stale.** Automatic compaction reloads the
    session but not the stream state, old run channels have no run ID
    check, and deleting the current session does not select a replacement.
    The context meter also omits system-prompt/tool-argument/compaction
    costs and hard-codes its breakdown values to zero.

### Original optimization ideas (audit history; some are now implemented)

- Pass an explicit workspace/run ID through IPC and ignore stale stream
  events; add command-level integration tests for first send, workspace
  switching, cancellation, and session deletion.
- Use canonical, no-follow path handling for every workspace read/write,
  reject symlink escapes in recursive tools, and kill process groups (or
  use platform job objects) on timeout/cancellation.
- Preserve raw tool-call arguments and return errors for incomplete or
  malformed calls; surface `length` and content-filter finish reasons.
- Add configurable provider connect/read/idle timeouts and make usage
  options provider-specific rather than unconditional.
- Make session persistence incremental and use unique temporary files;
  index session search instead of serializing every transcript on each
  query. Virtualize long transcripts/file trees and debounce the `@`
  picker.
- Mask sensitive headers/environment values in IPC and logs, delete
  credentials with their provider, and create sensitive temp files with
  restrictive permissions from the outset.
- Add focus trapping/restoration for Settings and context popovers,
  keyboard navigation for the file picker, live-region announcements for
  streaming/status, and a disabled thinking control for non-reasoning
  models.

### Feature opportunities

- Add sandboxed tool execution and per-workspace tool policy presets.
- Add native Anthropic/Gemini provider implementations behind the existing
  provider trait, plus vision/image attachments when capabilities allow.
- Add SQLite/indexed session storage and full-text search for very large
  histories, and associate compaction archives with individual fork
  points.
- Add live MCP/tool refresh without restart, commit/stash/checkout Git
  actions, custom compaction prompt templates, and per-workspace secret
  allowlists.
- Add WASM-component tools behind the existing registry protocol as a
  future sandboxed alternative to subprocess tools.

## 11. Latest review remediation

The follow-up review pass addressed the remaining security, protocol,
lifecycle, and UI findings:

- Harness-file approval bypass now requires the explicit
  `harness_file_bypass` manifest capability; built-in schemas reject
  additional properties, and a denying-approver shell regression test
  covers the original exploit.
- Secret redaction covers Bearer credentials, quoted/multiple assignments,
  structured JSON keys, tool arguments, approval payloads/diffs, and
  ask-user prompts. Provider headers make `config.toml` sensitive for
  permission/ACL restriction, and built-in path handling rejects dangling
  symlinks and confined README escapes. Glob patterns reject absolute or
  parent traversal, and matches are canonicalized before workspace checks.
- Subprocess timeout/cancellation terminates Unix process groups and
  Windows job-object trees (with a fallback for unassigned descendants),
  preserves spawn PIDs for exited-child cleanup, and closes pipes.
- Delete/undo/cancel coordinate through the run lock; stale tasks cannot
  save over a successor, and session-scoped approvals persist across runs.
- Queued turns stay on the frontend channel with stale-refresh protection;
  cancellation drains the backend queue. Git requires a workspace-root
  repository and includes untracked diffs.
- Unknown/malformed tool calls produce matched protocol errors; SSE
  buffering, MCP response IDs/cleanup, and startup tool loading are fixed.
- Compaction works manually when automatic compaction is disabled and
  includes the system prompt in estimates. Output cap zero again means
  the 32 KiB default; file reads and zero-valued robustness inputs are
  bounded/clamped.
- Settings preserves composer/queue state, asynchronous steer defaults
  apply, stale panels clear, internal verification messages do not count
  as turns, disabled verification gates hide the badge, Undo is disabled
  during runs, and MCP edits preserve the enabled flag.
- The Settings dialog now traps and restores focus, inertly disables the
  background, supports retryable load failures and keyboard tabs, and
  restores the saved theme when a preview is cancelled. System theme mode
  follows OS color-scheme changes and native controls use the effective
  palette. Null capability overrides remain “probed”; numeric and MCP
  mutations validate input and surface failures.
- Frontend requests use generation guards and debounced search/file
  pickers. Stop and approval/question answers wait for IPC confirmation,
  session lists refresh after creation/forking, and invalid actions are
  disabled. Transcript/status live regions, labelled question inputs,
  destructive confirmations, Git loading/error states, diff dismissal,
  and narrow-window wrapping are covered by regression tests.
- File-tree expansion is persisted per workspace with accessible status
  text. Live elapsed labels share one clock, syntax highlighting is
  lazy-loaded, large off-screen list/diff items use content visibility
  with intrinsic sizing, and clipboard failures no longer report success.
- Workspace watcher startup now uses Tauri's explicit async runtime
  handle for both event forwarding and debounce tasks. This avoids the
  Tokio “no reactor running” panic when synchronous workspace commands
  run on the main thread; a regression test covers watcher startup
  without ambient runtime context.

Automated Rust and frontend checks, including a real Windows job-object
integration test, pass. The frontend suite now has 74 passing tests and a
successful production build; the rendered browser fallback also passed
the Live Lighthouse accessibility audit (100). Cross-platform CI cleanup
also fixes the Linux-only underscore-binding lint and removes a duplicate
Unix test attribute, keeping the Rust gates green on Windows, macOS, and
Linux. Live provider/GUI QA remains a manual release step.
