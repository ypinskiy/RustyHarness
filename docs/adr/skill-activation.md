# ADR — Skill activation: on-demand via `load_skill`

- Status: Accepted (Phase 0)
- Date: 2026-12-28
- Numbering note: TODO Phase 0 lists this spike between ADR 0004
  and ADR 0005 without a number of its own. It is recorded under
  this unnumbered name so the explicit 0005–0012 numbering in
  TODO.md is preserved unchanged.

## Context

PLAN §3.2 / §9.1: skills can be injected into the system prompt
up front (`always`), loaded on demand via a harness-internal
`load_skill` tool, or auto-injected by keyword/`triggers` matching.
The Phase 0 gate is which model to build around.

## Decision

**On-demand by default** (`activation: on-demand`):

- Skills with `activation: always` are included in the system
  prompt up front (for genuinely universal skills).
- All other skills are discovered and listed in the system prompt
  by `name` + `description` only; the agent loads the full body
  with the harness-internal `load_skill` tool when it judges the
  skill relevant. `load_skill` stays harness-internal because it
  reads the in-memory skills registry (PLAN §3.16 exception class,
  like `ask_user`).
- **Keyword/`triggers` auto-injection is rejected for v1.**
  `triggers`/`tags` frontmatter is parsed and displayed, but does
  not inject content. Keyword matching is brittle (false positives
  bloat context; false negatives hide skills the model would have
  chosen) and cannot be evaluated reliably without live model
  testing in Phase 4 QA.

## Consequences

- System prompt stays small and deterministic; skill bodies enter
  context only when chosen, which also keeps compaction's
  estimates honest.
- Phase 4 must implement the `load_skill` tool, per-skill
  enable/disable, and project-over-global precedence by `name`.
- Revisit keyword triggers only if Phase 4 QA shows the agent
  repeatedly fails to discover relevant skills.
