# Provider SSE fixtures (Phase 0)

Captured live on 2026-12-28 against **Ollama 0.40.26** at
`http://localhost:11434/v1` (OpenAI-compatible API) with:

- `qwen2.5:0.5b` — plain / tool-calling model, no reasoning
- `deepseek-r1:1.5b` — reasoning model

Regenerate with `python spikes/streaming/capture.py` (needs Ollama
running; see `docs/dev-setup.md`). No cloud endpoint was available
for Phase 0, and LM Studio was not installed (only the CLI stub) —
cloud/LM Studio shapes in Phase 2 tests must be marked as such until
verified in Phase 9 QA. IDs and timestamps vary between runs; shapes
do not.

## Files

| File | What it proves |
|---|---|
| `01-plain-text.sse` (+ `.request.json`) | Incremental `delta.content`; final chunk `finish_reason: "stop"`; usage chunk (`choices: []`, `usage`, plus Ollama-only `timings`) when `stream_options.include_usage` is sent. |
| `02-reasoning.sse` | Reasoning arrives as `delta.reasoning` (not `reasoning_content`), with `delta.content: ""` on those chunks; content deltas never mix with reasoning deltas in this capture (148 reasoning / 177 content chunks). Parser must accept **both** `reasoning` and `reasoning_content` keys. |
| `03-tool-calls.sse` | `delta.tool_calls[0]` with `id`, `index`, `function.name`, and a *complete* `function.arguments` string in one delta; closing chunk `finish_reason: "tool_calls"`. Phase 2 must still reassemble fragmented argument strings by `index` (other servers split them). |
| `04-error-unknown-model.json` | Non-2xx body: `{"error":{"message","type","param","code"}}`, HTTP 404. |
| `05-thinking-probes.json` | Thinking-field acceptance on `qwen2.5:0.5b` (status + body snippet per field). |
| `06-thinking-probes-reasoning-model.json` | Same probes on thinking-capable `deepseek-r1:1.5b`. **Acceptance ≠ effect**: Ollama returns 200 for every field including a bogus one; the only 400 was sending a reasoning field to a non-thinking model. See ADR 0002 — capability-gate, don't spray fields. |
| `models-ollama.json` | `GET /v1/models` returns only `id`/`object`/`created`/`owned_by` — **no `context_window`, no capabilities**. Phase 2 capability probing must treat this as all-unknown. |

## Observed parser requirements

- Tolerate `data: [DONE]`, blank lines, `finish_reason: null` on
  intermediate chunks, empty `delta`, and `choices: []` usage chunks.
- `system_fingerprint` and `timings` are present on Ollama and must be
  ignored, not rejected.
