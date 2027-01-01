# Settings

Every setting in RustyHarness is a plain file under the global
directory (see [README.md](README.md#directory-layout)) and is read
at startup. Copying the global directory moves the whole
installation — providers, keys aside, themes, tools, and every
toggle below. Most settings apply to the next turn; a few
explicitly require a restart (noted below).

This page documents every editable setting, where it lives, its
default, and what it does. The UI is **Settings** in the header,
organized into eight tabs. You can also edit `config.toml` by
hand; invalid values are clamped or ignored on load, never fatal.

> **API keys** are never stored in `config.toml` unless the OS
> keyring is unavailable (ADR 0004). When the keyring works, keys
> live there and the config only records that a key exists.

The Settings dialog traps and restores focus, disables the background,
and provides retryable load errors. Closing without saving restores the
previous theme preview. Destructive provider, MCP-server, and session
actions require confirmation; failed mutations remain visible as errors.

---

## General

`[general]` in `config.toml` — Settings → **General**.

| Setting | Default | What it does |
|---|---|---|
| **Default provider** | none | Provider preselected in the header. |
| **Default model** | none | Model id used as the initial model selection. |
| **Default thinking** | none | Initial thinking level (`off`, `low`, `medium`, `high`, `max`) for new turns. |
| **Auto-approve tools** | off | Mutating tool calls run without an approval prompt. Off = every mutating call asks first. |
| **Context size cap** | 0 (uncapped) | Caps the context window used for compaction estimates and the context meter. `0` = no explicit cap; prompt loading uses the bounded built-in budget. A positive value is a token/window cap, converted to an estimated byte budget for prompt loading. |
| **Thinking-card default** | Expanded | Whether thinking cards start expanded when a turn finishes. User toggles always win for the current view. |
| **Steer default** | Queue | Composer behavior while a run is active: **Queue** (messages wait as cancellable chips) or **Steer** (injected at the next safe point). |
| **Checkpoint retention** | 0 (= 5) | How many checkpoints per session to keep (ADR 0010). `0` uses the built-in default of 5. |
| **Output truncation cap** | 0 (default) | Byte cap for tool output before truncation with an "N lines omitted" marker. `0` uses the built-in default (32 KiB). Applies immediately to loaded tools. |
| **Secret detection (redact)** | on | Scans tool results, structured details, tool arguments, approval payloads/diffs, and ask-user prompts for key/token patterns (including Bearer and quoted assignments) and redacts them (red border + badge). |
| **Theme** | `default` | Theme file id from `<global-dir>/themes/` (see [Themes](#themes)). |
| **Theme mode** | System | `System`, `Light`, or `Dark` — which palette of the selected theme to use. System follows OS changes; native controls use the effective palette. |
| **Turn cap** | 25 | Maximum loop iterations (model requests) per turn before the turn stops. Minimum 1. |
| **Verification tools** | none | Comma-separated tool names whose successful run counts as verification for the §3.19 gate. A mutating turn that never runs one shows a "Tests not confirmed" badge. Empty disables the gate. |

## Providers

Settings → **Providers** — persisted in `[[providers]]` (a
`providers` array) in `config.toml`.

Each provider has:

| Field | What it does |
|---|---|
| **Name / ID** | Display name and stable identifier. The ID is used in `general.default_provider` and model-override keys. |
| **Base URL** | OpenAI-compatible endpoint, e.g. `http://localhost:1234/v1`. Presets (OpenAI, OpenRouter, LM Studio, Ollama, vLLM, LocalAI) prefill this only — everything else is editable. |
| **API key** | Entered once, shown masked thereafter. Stored in the OS keyring (ADR 0004). Leaving the field blank on edit keeps the existing key. |
| **Thinking dialect** | Override for how thinking levels are sent (Ollama `think`, OpenAI `reasoning_effort`, OpenRouter nested `reasoning`, chat-template kwargs, …). Blank = infer from the base URL. |
| **Custom headers** | Extra HTTP headers sent with every request. Headers are treated as sensitive for config-file permission/ACL restriction. |
| **Default model** | Model preselected when this provider is chosen. |

Actions: **Fetch models** populates the model picker from
`GET /models` (capabilities are probed from the response);
**Test connection** checks reachability; **Duplicate** copies a
provider (without its key); **Delete** removes it after confirmation.

### Model capability overrides

Under a fetched model list, each model shows its probed
capabilities (context window, tools, reasoning, vision) with
badges. An override (context window, max output tokens, supports
tools / reasoning / vision) **wins over the probed value** and is
stored in `[model_overrides]` keyed `provider:model`. `(probed)` / blank
means no override; numeric overrides must be positive. If reasoning
is unknown and unoverridden, no thinking is sent.

## Tools

Settings → **Tools** — the loaded set from `<global-dir>/tools/`
(ADR 0008).

- Each tool shows its version, `builtin` provenance, description,
  and any validation errors.
- **Enable / disable** takes effect immediately for already-loaded
  tools and persists.
- **Restore built-in** re-seeds a deleted or modified built-in.
- **Open tools folder** opens the folder in the file manager.
- Adding, editing, or removing tool folders requires a **restart**
  (discovery is launch-only).
- Built-in argument schemas use `additionalProperties: false`. The
  optional `harness_file_bypass` manifest flag is required for the
  harness-owned TODO/SCRATCH/PROJECT approval exemption; it is never
  granted to `shell` or other tools by default.

## Skills

Settings → **Skills** — discovered from global, project, and
extension folders (project wins on name clashes).

- Each skill shows activation (`always` / `on-demand`) and source
  (`global`, `project`, or `extension:<id>`).
- **Enable / disable** persists in `disabled-skills.json` and
  takes effect on the next turn.

## Compaction

`[compaction]` in `config.toml` — Settings → **Compaction**
(ADR 0006). Values are clamped on load; the effective value is
shown after saving.

| Setting | Default | Range | What it does |
|---|---|---|---|
| **Enabled** | on | — | Automatic compaction before requests. Manual "Compact now" still works when off. |
| **Trigger threshold** | 80% | 50–95% | Compact when the estimated context usage reaches this share of the window. |
| **Keep last N turns** | 4 | 1–20 | Turns kept verbatim after compaction; everything older moves to the session's `archived_messages`. |
| **Max summary tokens** | 2000 | — | Cap on the summary. Summaries over the cap (or empty, or missing the "Current state" section) fail and history is left untouched. |
| **Use active model** | on | — | Compact with the active model; off = use the dedicated model below. |
| **Compaction provider / model** | none | — | Dedicated provider ID and model, used only when "use active model" is off. |
| **Preserve in summary** | all on | — | Which sections the summarization prompt must keep: open tasks, files changed, decisions, errors, pending tool results. |

Empty numeric fields do not become zero; the backend continues to clamp
out-of-range values to the documented ranges.

Context-window resolution: probed `ModelInfo.context_window` →
the General context-size cap → conservative default 32768.
Estimates use the provider's last `usage` when available, else
`chars / 4` over the system prompt plus serialized history, labelled
"(est.)". Manual **Compact now** also works when automatic compaction
is disabled.

## MCP servers

Settings → **MCP** — persisted under `[mcp.servers.*]` in
`config.toml` (PLAN §3.31).

| Field | What it does |
|---|---|
| **Transport** | `stdio` (subprocess) or Streamable HTTP. |
| **Command / args** (stdio) | Program and arguments, e.g. `npx -y @modelcontextprotocol/server-github`. |
| **URL / headers** (HTTP) | Endpoint and extra headers. |
| **Enabled** | Whether the server connects at launch. |

Servers connect at **launch** and their tools appear as
`mcp:<server>:<tool>`. A server that fails to connect is
disabled with an error shown in the tab; the app still starts.
Add/edit/remove requires a **restart**. Delete requires confirmation,
and save/delete failures are shown without clearing the edited form.

## Extensions

Settings → **Extensions** — from `<global-dir>/extensions/`
(PLAN §3.4).

- Declarative only: skills, context files, and tool *definitions*
  (never executed). Invalid manifests are listed as warnings.
- **Enable / disable** persists in `extensions.json` and applies
  to new turns immediately.

## Diagnostics

`[diagnostics]` in `config.toml` — Settings → **Diagnostics**
(ADR 0011).

| Setting | Default | What it does |
|---|---|---|
| **Auto-run** | on | Run the check command after mutating tool batches. |
| **Check command override** | blank (auto-detect) | Explicit command, e.g. `cargo clippy -- -D warnings`. Blank = detect from project markers (Cargo, npm build, tsconfig, pytest, go, Maven, Gradle). |
| **Timeout (seconds)** | 120 | A check that times out counts as a failure. |
| **Include warnings** | off | Off = only failures are injected into the agent's next request. |

---

## Themes

`general.theme` + `general.theme_mode` in `config.toml`; the
dropdown is populated by scanning `<global-dir>/themes/` at
startup (PLAN §3.34). A theme is a JSON file with `colors`
(light + dark palettes), `typography`, `spacing`, `radius`, and
`components` — structured like a DESIGN.md design system.
Bundled: `default` and `frosted-glass` (see
[`themes/frosted-glass.DESIGN.md`](themes/frosted-glass.DESIGN.md)).
Drop a new file into `themes/` and restart to add it to the
dropdown; edit a theme file and restart to change the look.

## Other persisted state (not Settings tabs)

These are managed by the app, not hand-edited:

| File | Contents |
|---|---|
| `workspaces.json` | Registered workspaces and last-opened order. |
| `sessions/<workspace-id>/*.json` | Session transcripts, turns, stats, and `archived_messages` from compaction. |
| `checkpoints/<session-id>/` | Checkpoint captures (patch + pre-images). |
| `disabled-skills.json` | Skill enable/disable overrides. |
| `extensions.json` | Extension enable/disable overrides. |

## Reference: `config.toml`

```toml
[general]
default_provider = "lmstudio"
default_model = "qwen"
default_thinking = "medium"
auto_approve_tools = false
context_size_cap = 0
thinking_card_default = "expanded"
steer_default = "queue"
checkpoint_retention = 0
output_truncation_cap = 0
secret_detection = true
theme = "default"
theme_mode = "system"
turn_cap = 25
verification_tools = ["cargo_test"]

[[providers]]
id = "lmstudio"
name = "LM Studio"
base_url = "http://localhost:1234/v1"
default_model = "qwen"
headers = {}
thinking_style = "lm-studio"

[diagnostics]
auto_run = true
# command = ""  # blank/omitted = auto-detect
timeout_seconds = 120
include_warnings = false

[compaction]
enabled = true
trigger_percent = 80
keep_last_turns = 4
max_summary_tokens = 2000
use_active_model = true
preserve_open_tasks = true
preserve_files_changed = true
preserve_decisions = true
preserve_errors = true
preserve_pending_tool_results = true

[model_overrides."lmstudio:qwen"]
supports_reasoning = true

[mcp.servers.github]
transport = "stdio"
command = "npx"
args = ["-y", "@modelcontextprotocol/server-github"]
enabled = true
```
