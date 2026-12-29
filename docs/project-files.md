# Project files (`.rustyharness/`)

Every workspace gets a harness-managed `.rustyharness/` folder,
excluded from git (`.gitignore` entry added on seeding):

| File | Purpose |
|---|---|
| `PROJECT.md` | Project summary — shown as a collapsed "Project Summary" panel; the system prompt maintains it. |
| `TODO.md` | Live checklist — shown in the TODO panel with completed steps struck through; refreshed on file changes. |
| `SCRATCH.md` | Working notes kept in context for the agent (findings worth remembering across turns). |

The system prompt instructs the agent to keep all three current:
update `TODO.md` as work completes, record durable decisions in
`PROJECT.md`, and stash intermediate findings in `SCRATCH.md`.
You can edit them by hand — the panels refresh on change, and the
agent picks up your edits on the next turn.
