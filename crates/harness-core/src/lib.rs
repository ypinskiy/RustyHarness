//! Harness core: shared error type, logging setup, and (from Phase 3)
//! the agent loop, message/block model, and system-prompt builder.
//!
//! Phase 1 establishes the foundations every other crate builds on:
//! [`HarnessError`] (the shared `thiserror` type) and
//! [`init_logging`] (structured `tracing` with a file subscriber under
//! `<global-dir>/logs/`). The agent loop lands in Phase 3.

pub mod error;
pub mod logging;

pub use error::{HarnessError, Result};
pub use logging::init_logging;
