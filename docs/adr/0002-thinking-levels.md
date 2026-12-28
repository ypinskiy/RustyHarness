# ADR 0002 — Thinking-level parameter mapping

- Status: Accepted (Phase 0)
- Date: 2026-12-28
- Supersedes: none

## Context

PLAN §4.4 / §3.12: the normalized `ThinkingLevel` enum
(`Off / Low / Medium / High / Max`) must be translated per provider
at request-build time, and unknown fields must be **omitted**, not
sent as defaults — many compatible servers reject unknown params.
The spike needed live evidence of which fields each endpoint
accepts.

## Live evidence (Ollama 0.40.26, `http://localhost:11434/v1`)

Captured 2026-12-28; raw fixtures in
`crates/provider/tests/fixtures/` (see its README). Probes were
non-streaming chat/completions calls:

| Field | `qwen2.5:0.5b` (non-thinking) | `deepseek-r1:1.5b` (thinking) |
|---|---|---|
| `think: true/false/"low"/"high"` | 200 | 200 |
| `reasoning_effort: "medium"/"high"` | **400** `"does not support thinking"` | 200 |
| `reasoning: {effort: "medium"/"high"}` | **400** `"does not support thinking"` | 200 |
| `enable_thinking: true` | 200 | 200 |
| `rustyharness_bogus_param: 42` | 200 (ignored) | 200 (ignored) |

Key findings:

1. **Acceptance ≠ effect.** Ollama returns 200 for every field
   probed, including a bogus one. Status codes alone cannot prove a
   field controls thinking. The provider layer must therefore use a
   per-provider-family mapping table, not probe-and-guess at runtime.
2. The only rejection was **capability-based**: sending a reasoning
   field to a model that does not support thinking → 400. Sending
   thinking fields to non-reasoning models must be avoided by
   gating on capability (ADR: capability probing, Phase 2), not by
   trial and error.
3. Reasoning deltas arrive as `delta.reasoning` on Ollama (fixture
   `02-reasoning.sse`), not `reasoning_content`. The SSE parser
   must accept both keys.

No cloud endpoint was available for Phase 0, and LM Studio was not
installed (CLI stub only). Mappings for OpenAI / OpenRouter /
LM Studio / vLLM / LocalAI below are from their documented
OpenAI-compatible APIs and are marked **UNVERIFIED** — they must be
re-checked against a live endpoint in Phase 9 QA before being
treated as ground truth. The "omit unknown" rule makes an
unverified mapping fail soft (thinking silently off) rather than
break the request.

## Decision

Mapping is keyed by a per-provider `thinking_style` (set from the
preset, user-overridable in Settings), applied only when the
selected model is known/capable of reasoning (or capability is
unknown and the style is the provider's documented one — see
Phase 2: unknown defaults to no thinking sent). `Off` must actively
disable thinking where the style supports it; otherwise omit.

| Style (preset) | Off | Low | Medium | High | Max | Confidence |
|---|---|---|---|---|---|---|
| `ollama` (`think`) | `think: false` | `think: "low"` | `think: "medium"` | `think: "high"` | `think: "high"` | **Verified** (acceptance, Ollama 0.40.26) |
| `openai` (`reasoning_effort`) | omit field | `"low"` | `"medium"` | `"high"` | `"high"` | UNVERIFIED — OpenAI docs |
| `openrouter` (`reasoning.effort`) | omit field | `"low"` | `"medium"` | `"high"` | `"high"` | UNVERIFIED — OpenRouter docs |
| `lmstudio` (`reasoning_effort`) | omit field | `"low"` | `"medium"` | `"high"` | `"high"` | UNVERIFIED — LM Studio passes `reasoning_effort` through to GGUF reasoning models |
| `vllm` (`reasoning_effort`) | omit field | `"low"` | `"medium"` | `"high"` | `"high"` | UNVERIFIED — depends on chat template |
| `localai` (`reasoning_effort`) | omit field | `"low"` | `"medium"` | `"high"` | `"high"` | UNVERIFIED |
| `chat_template_kwargs` (Qwen-style) | `chat_template_kwargs: {enable_thinking: false}` | `…: {enable_thinking: true}` (no level) | same | same | same | UNVERIFIED — boolean only, no graded levels |

Rules enforced in `provider` (Phase 2):

- Never send more than one thinking field per request.
- Never send a thinking field when capability probing says the
  model does not support reasoning.
- Every mapping row gets a unit test against a recorded request
  fixture (Phase 2 TODO).
- `enable_thinking` as a standalone top-level field is **not** used
  by default: it was accepted-but-ignored on Ollama's non-thinking
  model and is only documented inside `chat_template_kwargs` for
  Qwen templates.

## Consequences

- Thinking levels Low/Medium/High/Max collapse to the provider's
  available granularity (Ollama and OpenAI-style have at most four
  distinct values; `Max` maps to the top value). UI must not promise
  finer control than the provider offers.
- Phase 2 capability probing (§3.26) is load-bearing: without it,
  sending `reasoning_effort` to a non-thinking model 400s the whole
  request (observed live).
