# ADR 0006 — Compaction: estimate-first, archive-not-delete

- Status: Accepted (Phase 0)
- Date: 2026-12-28
- Supersedes: none

## Context

PLAN §3.13/§3.14/§4.7: long sessions must be compacted before
each model request when context usage crosses a threshold. Open
questions for Phase 0: token counting, where the context-window
size comes from, what the summary must preserve, archive vs.
delete.

## Evidence

Live `GET /v1/models` against Ollama 0.40.26
(`crates/provider/tests/fixtures/models-ollama.json`) returns
only `id`/`object`/`created`/`owned_by` — **no `context_window`,
no capability metadata**. Meanwhile streamed responses do carry
`usage` (`prompt_tokens`/`completion_tokens`) when requested
(`01-plain-text.sse`, via `stream_options.include_usage`).
So: usage is available after a request, window size usually is not.

## Decision

- **Token counting:** provider `usage` from the previous response
  when available; otherwise `chars / 4` over the serialized
  in-context history (system prompt + skills/context + messages).
  Estimates are labelled "(est.)" in the UI (PLAN §3.21). No real
  tokenizer in v1 (PLAN §9.8 default); a tokenizer is a later
  optimization, not a correctness requirement.
- **Context window resolution order:** `ModelInfo.context_window`
  (from `/models` when reported) → user override in Settings →
  conservative default **32768**. Unknown is never presented as a
  measured window.
- **Archive, never delete.** Compacted turns move to the session
  file's `archived_messages`; the in-context history becomes
  `[compaction summary block] + [last N turns verbatim]`. Exports
  and debugging still see the full history.
- **What the summary must preserve** (driven by the §3.14 toggles,
  all on by default): open tasks, files changed, decisions made,
  errors / failed tool calls, pending tool results. The versioned
  prompt lives in `docs/compaction-prompt-v1.md` (v1); Phase 9.5
  ports it into `harness-core` with unit tests asserting every
  enabled section is present.
- **Transactional:** the summary is validated (non-empty, within
  `max_summary_tokens` cap) before any history is replaced. On
  failure the original history is untouched, a failed-compaction
  event is recorded, and the request proceeds uncompacted.
- **Loop guards:** never re-compact the summary block itself;
  require at least `keep_last_turns` new turns since the last
  compaction; one compaction at a time; never mid-stream.

## Consequences

- The threshold check hooks into the agent loop before each
  request from Phase 3 onward (no-op until Phase 9.5).
- Compaction settings schema (PLAN §5.4) is implemented in
  Phase 9 with clamping on load (threshold 50–95%, keep-last-N
  1–20).
