# Checkpoints, diagnostics & undo

## Checkpoints (ADR 0010)

Before the first mutating tool call of a turn, the harness captures
the workspace state: a patch against HEAD plus pre-images of every
tracked file and copies of untracked files (full snapshots for
non-git workspaces). The last 5 checkpoints per session are kept
under `<global-dir>/checkpoints/<session-id>/`.

**Undo last turn** (header button) restores the newest checkpoint
and appends an "Undid last turn" note to the transcript. It never
rewrites git history — undo is a file restore, not a revert commit.

## Diagnostics (ADR 0011)

After mutating batches, the harness auto-detects a check command
(`cargo check`, `npm run build`, `tsc`, `pytest`, `go build`,
`mvn compile`, `./gradlew build`) and runs it in a sanitized
environment. Passes are silent; failures are head-and-tail
truncated and injected into the agent's next request, so the agent
fixes its own mistakes. Configure auto-run, a command override,
the timeout, and warning inclusion in Settings → Diagnostics.
