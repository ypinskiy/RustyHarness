//! Approval for mutating tools. Manifest-driven (PLAN §4.5):
//! `read-only` tools never ask; `mutating` tools go through the
//! [`Approver`] unless the user has enabled auto-approve.
//!
//! UX decision (PLAN §9.5, ADR 0014): approvals are inline
//! collapsed cards in the transcript, not modals — decided in
//! Phase 0's PLAN §3.20 and confirmed here. The backend only
//! needs the decision; rendering is Phase 6/7.

use std::sync::{Arc, Mutex};

use serde_json::Value;
use tools::SideEffects;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalRequest {
    pub tool: String,
    pub args: Value,
    pub side_effects: SideEffects,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalDecision {
    /// Run this one call.
    Once,
    /// Run this call and auto-approve this tool name for the rest
    /// of the session.
    Session,
    /// Do not run; record a `denied` tool result.
    Deny,
}

#[async_trait::async_trait]
pub trait Approver: Send + Sync {
    async fn approve(&self, request: &ApprovalRequest) -> ApprovalDecision;
}

/// Always approves once (headless tests, auto-approve setting).
pub struct AutoApproveApprover;

#[async_trait::async_trait]
impl Approver for AutoApproveApprover {
    async fn approve(&self, _request: &ApprovalRequest) -> ApprovalDecision {
        ApprovalDecision::Once
    }
}

/// Never approves. Used to test denial recording.
pub struct DenyAllApprover;

#[async_trait::async_trait]
impl Approver for DenyAllApprover {
    async fn approve(&self, _request: &ApprovalRequest) -> ApprovalDecision {
        ApprovalDecision::Deny
    }
}

/// Remembers `Session` approvals by tool name, delegating the
/// rest to an inner approver (the UI-backed one in Phase 6).
pub struct SessionApprover<A: Approver> {
    inner: A,
    session_approved: Arc<Mutex<std::collections::HashSet<String>>>,
}

impl<A: Approver> SessionApprover<A> {
    #[must_use]
    pub fn new(inner: A) -> Self {
        Self::with_shared_state(
            inner,
            Arc::new(Mutex::new(std::collections::HashSet::new())),
        )
    }

    /// Build an approver backed by state shared by all runs of one
    /// session. The inner UI approver remains run-scoped.
    #[must_use]
    pub fn with_shared_state(
        inner: A,
        session_approved: Arc<Mutex<std::collections::HashSet<String>>>,
    ) -> Self {
        Self {
            inner,
            session_approved,
        }
    }

    /// # Panics
    ///
    /// Panics if the session-approval lock is poisoned.
    #[must_use]
    pub fn is_session_approved(&self, tool: &str) -> bool {
        self.session_approved.lock().unwrap().contains(tool)
    }
}

#[async_trait::async_trait]
impl<A: Approver> Approver for SessionApprover<A> {
    async fn approve(&self, request: &ApprovalRequest) -> ApprovalDecision {
        if self.is_session_approved(&request.tool) {
            return ApprovalDecision::Once;
        }
        let decision = self.inner.approve(request).await;
        if decision == ApprovalDecision::Session {
            self.session_approved
                .lock()
                .unwrap()
                .insert(request.tool.clone());
        }
        decision
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn session_approver_remembers_session_decisions() {
        struct AlwaysSession;
        #[async_trait::async_trait]
        impl Approver for AlwaysSession {
            async fn approve(&self, _r: &ApprovalRequest) -> ApprovalDecision {
                ApprovalDecision::Session
            }
        }
        let approver = SessionApprover::new(AlwaysSession);
        let request = ApprovalRequest {
            tool: "write".into(),
            args: serde_json::json!({}),
            side_effects: SideEffects::Mutating,
        };
        assert_eq!(approver.approve(&request).await, ApprovalDecision::Session);
        assert!(approver.is_session_approved("write"));
        // Second ask short-circuits without consulting the inner.
        assert_eq!(approver.approve(&request).await, ApprovalDecision::Once);
    }

    #[tokio::test]
    async fn shared_session_state_survives_new_run_approvers() {
        struct AlwaysSession;
        #[async_trait::async_trait]
        impl Approver for AlwaysSession {
            async fn approve(&self, _r: &ApprovalRequest) -> ApprovalDecision {
                ApprovalDecision::Session
            }
        }
        let state = Arc::new(Mutex::new(std::collections::HashSet::new()));
        let request = ApprovalRequest {
            tool: "write".into(),
            args: serde_json::json!({}),
            side_effects: SideEffects::Mutating,
        };
        let first = SessionApprover::with_shared_state(AlwaysSession, Arc::clone(&state));
        assert_eq!(first.approve(&request).await, ApprovalDecision::Session);
        let second = SessionApprover::with_shared_state(DenyAllApprover, state);
        assert_eq!(second.approve(&request).await, ApprovalDecision::Once);
    }

    #[tokio::test]
    async fn auto_and_deny_approvers_behave() {
        let request = ApprovalRequest {
            tool: "shell".into(),
            args: serde_json::json!({}),
            side_effects: SideEffects::Mutating,
        };
        assert_eq!(
            AutoApproveApprover.approve(&request).await,
            ApprovalDecision::Once
        );
        assert_eq!(
            DenyAllApprover.approve(&request).await,
            ApprovalDecision::Deny
        );
    }
}
