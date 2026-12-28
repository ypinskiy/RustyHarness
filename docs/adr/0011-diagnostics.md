# ADR 0011 — Diagnostics: auto-detected checks after each mutating batch

- Status: Accepted (Phase 0)
- Date: 2026-12-28
- Supersedes: none

## Context

PLAN §3.27: after mutating tool calls, the harness should run
a configured check command and inject failures into the
agent's next request automatically. Phase 0 decides which
commands per project type and when to run them (after each
mutating batch vs turn end).

## Decision

- **Timing: after each mutating batch, with a turn-end
  summary** (PLAN §9.12 default). Running after every batch
  catches breakage while the agent can still fix it in the
  same turn; the turn-end summary aggregates results for the
  verification gate (§3.19).
- **Auto-detection** (first match wins, user override in
  Settings always wins):

  | Project marker | Check command |
  |---|---|
  | `Cargo.toml` | `cargo check --message-format short` |
  | `package.json` with a `build` script | `npm run build` |
  | `package.json` without `build`, with `tsconfig.json` | `npx tsc --noEmit` |
  | `pyproject.toml` / `pytest.ini` / `setup.cfg` (pytest) | `python -m pytest -q` |
  | `go.mod` | `go vet ./...` |
  | `pom.xml` | `mvn -q compile` |
  | `build.gradle*` | `./gradlew compileJava --quiet` (or `gradle`) |
  | none of the above | no diagnostics (silent) |

- **Timeout:** 120s default (configurable). Timeout counts as
  a failure injected to the agent.
- **Injection:** only failures and timeouts enter the model's
  context, truncated per §3.25 (head-and-tail). Passes are
  silent in the transcript (recorded in the diagnostics card
  UI). Settings: auto-run on/off, command override,
  include-warnings on/off.
- Diagnostics run with the sanitized environment and workspace
  cwd, like tools, and respect the cancellation token.

## Consequences

- Phase 8 implements detection + runner; Phase 9 settings tab
  exposes the toggles/override.
- `cargo check` is preferred over `cargo test` for the
  per-batch pass (faster, no side effects); tests are the
  verification gate's job (§3.19), not the diagnostics pass.
