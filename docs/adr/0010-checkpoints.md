# ADR 0010 — Checkpoints: git patch + pre-images, conflict-refusing undo

- Status: Accepted (Phase 0)
- Date: 2026-12-28
- Supersedes: none

## Context

PLAN §3.34 / §4.10: before the first mutating tool call of a
turn, capture workspace state so "Undo last turn" can restore
it. Phase 0 decides the capture format (git patch + untracked
copies vs pre-images only) and conflict detection for
non-git workspaces.

## Decision

**Hybrid capture, taken once per turn** (before the first
mutating call, after approval):

- **Git workspace:** `git diff` patch against HEAD, plus copies
  of (a) untracked files and (b) deleted files (pre-images for
  deletions — a patch alone cannot restore a deleted file's
  content reliably across all cases). Untracked copies are
  keyed by path so restore can remove files the turn created.
- **Non-git workspace:** pre-image copy of each file on its
  first mutation in the turn (before `write`/`edit` touches
  it). Shell mutations there are **best-effort only** — a shell
  command can create/delete files the harness never saw; this
  limitation is documented in the UI, not hidden.

**Restore:** verify first — in git workspaces, check the patch
applies cleanly (reverse-apply check) and that no file the
checkpoint covers has changed since capture in an unrelated
way. On any conflict, abort and list the conflicting files;
never clobber. Non-git restore applies pre-images and deletes
files recorded as turn-created; if a pre-image is missing for
a file the turn touched (e.g. shell-created), undo reports
that file as unrestored instead of pretending success.

**Retention:** last 5 checkpoints per session, under
`<global-dir>/checkpoints/<session-id>/` (outside the
workspace, never committed), deleted with the session.
Read-only-only turns take no checkpoint. Undo appends an
"Undid turn N" note to the transcript; it never rewrites it.

## Consequences

- Phase 8 implements capture/restore against temp git and
  non-git repos, including conflict-refusal tests.
- The agent loop needs a checkpoint hook before the first
  mutation (Phase 3 plumbing, Phase 8 behavior).
