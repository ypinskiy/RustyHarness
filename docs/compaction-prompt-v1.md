# Compaction prompt — v1 (draft, Phase 0)

Version: `compaction-prompt/v1`. Drafted in Phase 0 (ADR 0006);
Phase 9.5 ports this into `harness-core` as a unit-tested
template. Do not edit the template without bumping the version —
session files should record which prompt version produced a
summary.

## Invocation

- Non-tool-calling `ChatProvider` request (no `tools` field).
- Thinking off by default; active model unless a dedicated
  compaction provider/model is configured (PLAN §5.4).
- Input: the turns being compacted (all but the last
  `keep_last_turns`), serialized as messages.
- Output cap: `max_summary_tokens` (default 2000). The prompt
  also carries a hard character backstop enforced by code, not
  by the model.

## Template

```
You are compacting an AI coding-assistant session so it can
continue without losing important context. Summarize the
conversation below. Preserve ONLY the information that helps
the assistant continue correctly. Do not invent facts.

{{#if preserve_open_tasks}}## Open tasks
List unfinished work, in priority order, with enough detail
that the assistant can resume without re-reading history.
{{/if}}
{{#if preserve_files_changed}}## Files changed
List files that were created, modified, or deleted, and what
changed in each. {{/if}}
{{#if preserve_decisions}}## Decisions
Record key decisions (approach, library, naming, trade-offs)
and why they were made. {{/if}}
{{#if preserve_errors}}## Errors and failed attempts
Record errors, failed tool calls, and what was learned —
especially anything that must NOT be retried the same way.
{{/if}}
{{#if preserve_pending_tool_results}}## Pending tool results
Note any tool results that were returned but not yet acted on.
{{/if}}
## Current state
One short paragraph: where the work stands right now.

Rules:
- Be concise. The summary replaces {{turn_count}} turns.
- Keep identifiers, file paths, and command strings exact.
- Do not include secrets, API keys, or credentials.
- Do not continue the conversation or ask questions.

Conversation to compact:
{{transcript}}
```

## Notes

- Sections are conditional on the §3.14 `preserve_*` toggles;
  with all toggles off, only `## Current state` remains.
- Validation (Phase 9.5): non-empty, within cap, contains at
  least the `## Current state` section. Failure → keep history
  untouched (ADR 0006).
- The summary is inserted as a `compaction` block in the
  transcript and the compacted turns are moved to
  `archived_messages` (PLAN §5.3).
