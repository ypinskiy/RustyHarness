# ADR 0012 — Project files: seeded, gitignored, harness-owned

- Status: Accepted (Phase 0)
- Date: 2026-12-28
- Supersedes: none

## Context

PLAN §3.17: the harness owns `.rustyharness/TODO.md`,
`SCRATCH.md`, and `PROJECT.md` — live plan, working memory,
and project overview. Phase 0 confirms seeding/ownership
rules: location, `.gitignore` contents, PROJECT.md seeding
from README, and approval exemption for harness-owned files.

## Decision

- **Location:** `<workspace>/.rustyharness/` — inside the
  harness directory so the files can never clobber a user's
  root-level files. Skills/context live alongside them and
  *may* be committed; the three harness files may not.
- **Seeding on first workspace open, never overwriting:**
  - `TODO.md` — empty checkbox template.
  - `SCRATCH.md` — empty template with a heading.
  - `PROJECT.md` — if the workspace has a `README.md`, its
    content is copied verbatim as the initial PROJECT.md;
    otherwise a template. Existing files are never touched.
  - `.rustyharness/.gitignore` — written (never overwritten)
    listing **exactly** these three files, one per line:
    `TODO.md`, `SCRATCH.md`, `PROJECT.md`.
- **Injection:** `SCRATCH.md` and `PROJECT.md` enter the
  system prompt each turn, size-capped like context files.
  `TODO.md` is shown live in the UI (watcher, completed steps
  struck through) and the system prompt instructs the agent
  to maintain all three.
- **Approval exemption:** mutating tool calls whose resolved
  target path is inside `.rustyharness/` and whose filename
  is one of the three harness files bypass approval (they are
  gitignored and reversible). The exemption is by resolved
  path, not by tool name — the harness still has no
  hard-coded tool list. All other `.rustyharness/` writes
  (skills/context) require approval like any mutation.

## Consequences

- Phase 4 implements seeding (with no-overwrite tests), the
  `.gitignore` contents test, and watcher events for live UI.
- The Phase 3 loop must include the system-prompt contract
  for maintaining the three files.
