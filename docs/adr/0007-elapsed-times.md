# ADR 0007 — Elapsed times: backend is the single source of truth

- Status: Accepted (Phase 0)
- Date: 2026-12-28
- Supersedes: none

## Context

PLAN §3.15 / §4.8: thinking, text, tool-call, and compaction
blocks show elapsed time underneath the action — ticking live
while running, frozen once done, restored exactly on resume.
The question is who measures time.

## Decision

**The backend stamps all times; the frontend only displays them.**

- At block start the backend records `Instant` (duration) and
  `SystemTime` → UTC (stamp). At completion it persists
  `started_at`, `finished_at` (UTC, RFC 3339), and
  `duration_ms` (computed server-side) on the block (PLAN §5.3).
- Streaming events carry `started_at` so the frontend can tick a
  live timer (~200 ms interval) from that stamp; the final event
  carries the authoritative `duration_ms` and the frontend stops
  ticking and shows the persisted value.
- Durations are stamped on success, failure, and cancellation
  alike — a failed tool call still shows how long it took.
- One shared frontend `formatElapsed(ms)` helper: `< 1s` as
  `0.8s`; one decimal up to 60s (`12.4s`); above that
  `1m 23s` (no decimals). User messages carry no timer.
- Session `active_ms` / `idle_ms` (PLAN §3.23) are computed
  from these same timestamps, excluding approval/question pause
  time.

## Consequences

- Frontend never invents a duration from its own clock; resume
  renders stored values verbatim.
- Phase 3 loop instrumentation and Phase 6 event design both
  follow this contract; tests assert durations are set on
  success, failure, and cancellation (Phase 3 TODO).
