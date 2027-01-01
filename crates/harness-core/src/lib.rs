//! Harness core: shared error type, logging, the message/block
//! model, tool registry, agent loop, and system-prompt builder.
//!
//! The loop is headless-testable: a `ChatProvider` (Phase 2), a
//! `ToolRegistry` of whatever tools were discovered, an
//! `Approver`, and `Hooks` for checkpoints / `ask_user` / steer /
//! diagnostics / compaction. All file and shell tools are folder
//! tools discovered by the `tools` crate (Phase 3.5); only
//! `load_skill` and `ask_user` are harness-internal.

pub mod approval;
pub mod cancellation;
pub mod compaction;
pub mod error;
pub mod hooks;
pub mod logging;
pub mod loop_;
pub mod model;
pub mod prompt;
pub mod secrets;
pub mod todo;
pub mod tokenizer;
pub mod tool;

pub use approval::{
    ApprovalDecision, ApprovalRequest, Approver, AutoApproveApprover, DenyAllApprover,
    SessionApprover,
};
pub use cancellation::CancellationToken;
pub use compaction::{PROMPT_VERSION, PreserveToggles};
pub use error::{HarnessError, Result};
pub use hooks::{Hooks, VerificationStatus};
pub use logging::init_logging;
pub use loop_::{
    Attachment, LoopConfig, LoopHooks, TurnInput, TurnOutcome, TurnStats, TurnStatus, run_turn,
};
pub use model::{Block, Message, MessageRole, ToolCallStatus};
pub use prompt::{
    PromptSources, build_system_prompt, estimate_tokens, estimate_tokens_with, load_prompt_sources,
};
pub use todo::{TodoItem, TodoPriority, TodoStatus};
pub use tokenizer::{TokenizerKind, estimate_text_tokens};
pub use tool::{
    LoadSkillTool, SkillProvider, SkillsProvider, Tool, ToolContext, ToolOutput, ToolRegistry,
};
