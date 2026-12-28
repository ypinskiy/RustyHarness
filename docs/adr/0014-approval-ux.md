# ADR 0014 — Approvals: inline collapsed cards, not modals

- Status: Accepted (Phase 3)
- Date: 2026-12-28
- Supersedes: none

## Context

PLAN §9.5 asked whether approval prompts should be per-call
modals or inline approve/deny in the tool card. PLAN §3.20 had
already sketched collapsed cards, but the Phase 3 loop needed
the decision locked so the `Approver` trait and loop flow could
be built around it.

## Decision

**Inline collapsed cards in the transcript** (PLAN §3.20):

- The pending approval renders as a tool-call card in its
  collapsed form: tool name, one-line summary, side-effects
  tier, Approve / Deny buttons. Expanded view shows the exact
  command/arguments, resolved paths, cwd, and timeout.
- The loop pauses on the `Approver` trait call; the UI
  (Phase 6/7) backs it with the card. The backend records the
  decision in the transcript — denials become `denied` tool
  results and the loop continues.
- "Allow for session" applies only to that tool name
  (`SessionApprover` in `harness-core`).
- Modals are rejected: a modal interrupts reading the
  conversation and cannot show live "waiting" elapsed time in
  context. Auto-approve (Settings) bypasses the card but the
  decision is still logged.

## Consequences

- Phase 3 `Approver` trait is UI-agnostic; Phase 6 wires the
  card UI to it, Phase 7 styles it.
- Denied calls still get `started_at`/`finished_at`/
  `duration_ms` stamped (approval-wait time counts in the
  tool call's elapsed time, ADR 0007).
