//! Skills + context discovery (Phase 4).
//!
//! Activation policy decided in `docs/adr/skill-activation.md`:
//! on-demand via the harness-internal `load_skill` tool by
//! default; `always` skills enter the system prompt up front.
//! Keyword auto-injection is rejected for v1.
//!
//! Phase 1 establishes only the [`Activation`] frontmatter field.

pub mod frontmatter;

pub use frontmatter::Activation;
