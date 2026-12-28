//! OpenAI-compatible provider client (Phase 2).
//!
//! Phase 1 establishes only the normalized [`ThinkingLevel`] enum
//! (PLAN §3.12, mapping table in ADR 0002). The `ChatProvider`
//! trait, SSE streaming, and thinking-level translation land in
//! Phase 2 against the fixtures in `tests/fixtures/`.

pub mod thinking;

pub use thinking::ThinkingLevel;
