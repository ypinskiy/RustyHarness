//! Session persistence (PLAN §4.3, §5.3): one JSON file per
//! session under `<global-dir>/sessions/<workspace_id>/`,
//! written atomically (temp file + rename) after each turn.

use std::{
    collections::{BTreeMap, HashSet},
    path::PathBuf,
};

use chrono::{DateTime, Utc};
use harness_core::{Block, Message, TurnStats};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::StoreError;

/// Session file format version (§5.3). Bump when the shape
/// changes; migrations land in a later phase.
pub const SCHEMA_VERSION: u32 = 1;

/// Session-wide aggregates, summed from per-turn records (§3.23).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionStats {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    /// Sum of per-turn `active_ms` (send → turn end, minus pauses).
    pub active_ms: u64,
    /// Sum of per-turn `idle_ms` (approval/question pause time).
    pub idle_ms: u64,
    pub turn_count: usize,
    pub tool_calls: usize,
    pub mutations: usize,
}

/// One completed turn, persisted for resume/export (§3.24).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnRecord {
    /// 1-based turn number.
    pub turn: usize,
    pub model: String,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
    pub estimated: bool,
    pub active_ms: u64,
    pub idle_ms: u64,
    pub tool_calls: usize,
    pub mutations: usize,
    #[serde(default)]
    pub verified: bool,
    #[serde(default = "default_verification_enabled")]
    pub verification_enabled: bool,
    pub started_at: DateTime<Utc>,
}

fn default_verification_enabled() -> bool {
    true
}

impl TurnRecord {
    #[must_use]
    pub fn from_stats(turn: usize, stats: &TurnStats, started_at: DateTime<Utc>) -> Self {
        Self {
            turn,
            model: stats.model.clone(),
            prompt_tokens: stats.prompt_tokens,
            completion_tokens: stats.completion_tokens,
            total_tokens: stats.prompt_tokens + stats.completion_tokens,
            estimated: stats.estimated,
            active_ms: stats.active_ms,
            idle_ms: stats.idle_ms,
            tool_calls: stats.tool_calls,
            mutations: stats.mutations,
            verified: stats.verified,
            verification_enabled: stats.verification_enabled,
            started_at,
        }
    }
}

/// Messages archived by one compaction, linked to its transcript block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArchiveBatch {
    pub compaction_message_id: String,
    pub messages: Vec<Message>,
}

/// One persisted conversation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub title: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub schema_version: u32,
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    pub stats: SessionStats,
    pub messages: Vec<Message>,
    /// Turns removed by compaction, kept for audit and export
    /// (§5.3). Compaction blocks in `messages` summarize them.
    #[serde(default)]
    pub archived_messages: Vec<Message>,
    /// Archive batches let forks retain only compactions present in their
    /// retained prefix. Older session files simply have an empty list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub archive_batches: Vec<ArchiveBatch>,
    #[serde(default)]
    pub turns: Vec<TurnRecord>,
    /// Snapshot of `tool -> version` seen in this session
    /// (§3.32), for resume warnings.
    #[serde(default)]
    pub tool_versions: BTreeMap<String, String>,
}

impl Session {
    #[must_use]
    pub fn new(workspace_id: Uuid) -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            workspace_id,
            title: "New session".to_string(),
            created_at: now,
            updated_at: now,
            schema_version: SCHEMA_VERSION,
            provider_id: None,
            model: None,
            stats: SessionStats::default(),
            messages: Vec::new(),
            archived_messages: Vec::new(),
            archive_batches: Vec::new(),
            turns: Vec::new(),
            tool_versions: BTreeMap::new(),
        }
    }

    /// Title from the first user message: first line, trimmed,
    /// capped at 60 chars with an ellipsis.
    #[must_use]
    pub fn title_from_first_message(text: &str) -> String {
        let first = text.lines().next().unwrap_or("").trim();
        if first.is_empty() {
            return "New session".to_string();
        }
        if first.chars().count() <= 60 {
            return first.to_string();
        }
        let head: String = first.chars().take(59).collect();
        format!("{head}…")
    }

    /// Apply a completed turn: append its record, fold into
    /// aggregate stats, refresh the tool-version snapshot from
    /// the messages, and stamp `updated_at`.
    pub fn record_turn(&mut self, stats: &TurnStats) {
        let record = TurnRecord::from_stats(self.turns.len() + 1, stats, Utc::now());
        self.stats.prompt_tokens += record.prompt_tokens;
        self.stats.completion_tokens += record.completion_tokens;
        self.stats.active_ms += record.active_ms;
        self.stats.idle_ms += record.idle_ms;
        self.stats.turn_count += 1;
        self.stats.tool_calls += record.tool_calls;
        self.stats.mutations += record.mutations;
        self.turns.push(record);
        if self.model.is_none() {
            self.model = Some(stats.model.clone());
        }
        for message in &self.messages {
            for block in &message.blocks {
                if let Block::ToolCall {
                    tool,
                    tool_version: Some(version),
                    ..
                } = block
                {
                    self.tool_versions.insert(tool.clone(), version.clone());
                }
            }
        }
        self.updated_at = Utc::now();
    }

    fn archive_batches_for_fork(
        &self,
        kept_compaction_ids: &HashSet<String>,
        total_compactions: usize,
    ) -> Vec<ArchiveBatch> {
        // New sessions record each archive batch explicitly. For a legacy
        // session with exactly one compaction, its flat archive is unambiguous;
        // with multiple compactions we refuse to guess and omit legacy archives.
        if !self.archive_batches.is_empty() {
            return self
                .archive_batches
                .iter()
                .filter(|batch| kept_compaction_ids.contains(&batch.compaction_message_id))
                .cloned()
                .collect();
        }
        if kept_compaction_ids.len() == 1
            && total_compactions == 1
            && let Some(compaction_message_id) = kept_compaction_ids.iter().next()
        {
            return vec![ArchiveBatch {
                compaction_message_id: compaction_message_id.clone(),
                messages: self.archived_messages.clone(),
            }];
        }
        Vec::new()
    }

    /// Fork this session at `message_id` (inclusive): the new
    /// session keeps the transcript up to that point and, when
    /// the kept prefix contains a compaction block, the archive
    /// that compaction produced. Title is "Fork of <title>".
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::MessageNotFound`] when the cutoff
    /// message is not in the session.
    pub fn fork(&self, message_id: &str) -> Result<Session, StoreError> {
        let Some(index) = self.messages.iter().position(|m| m.id == message_id) else {
            return Err(StoreError::MessageNotFound(message_id.to_string()));
        };
        let cutoff_created_at = self.messages[index].created_at;
        let kept: Vec<Message> = self.messages[..=index].to_vec();
        let mut kept_compaction_ids = HashSet::new();
        let mut total_compactions = 0usize;
        for message in &self.messages {
            if message
                .blocks
                .iter()
                .any(|block| matches!(block, Block::Compaction { .. }))
            {
                total_compactions += 1;
            }
        }
        for message in &kept {
            if message
                .blocks
                .iter()
                .any(|block| matches!(block, Block::Compaction { .. }))
            {
                kept_compaction_ids.insert(message.id.clone());
            }
        }

        let selected_batches =
            self.archive_batches_for_fork(&kept_compaction_ids, total_compactions);
        let archived_messages: Vec<Message> = selected_batches
            .iter()
            .flat_map(|batch| batch.messages.iter().cloned())
            .collect();

        let mut turns: Vec<TurnRecord> = self
            .turns
            .iter()
            .filter(|turn| turn.started_at <= cutoff_created_at)
            .cloned()
            .collect();
        for (index, turn) in turns.iter_mut().enumerate() {
            turn.turn = index + 1;
        }
        let stats = SessionStats {
            prompt_tokens: turns.iter().fold(0_u32, |total, turn| {
                total.saturating_add(turn.prompt_tokens)
            }),
            completion_tokens: turns.iter().fold(0_u32, |total, turn| {
                total.saturating_add(turn.completion_tokens)
            }),
            active_ms: turns
                .iter()
                .fold(0_u64, |total, turn| total.saturating_add(turn.active_ms)),
            idle_ms: turns
                .iter()
                .fold(0_u64, |total, turn| total.saturating_add(turn.idle_ms)),
            turn_count: turns.len(),
            tool_calls: turns
                .iter()
                .fold(0_usize, |total, turn| total.saturating_add(turn.tool_calls)),
            mutations: turns
                .iter()
                .fold(0_usize, |total, turn| total.saturating_add(turn.mutations)),
        };
        let mut tool_versions = BTreeMap::new();
        for message in kept.iter().chain(archived_messages.iter()) {
            for block in &message.blocks {
                if let Block::ToolCall {
                    tool,
                    tool_version: Some(version),
                    ..
                } = block
                {
                    tool_versions.insert(tool.clone(), version.clone());
                }
            }
        }

        let now = Utc::now();
        Ok(Session {
            id: Uuid::new_v4(),
            workspace_id: self.workspace_id,
            title: format!("Fork of {}", self.title),
            created_at: now,
            updated_at: now,
            schema_version: SCHEMA_VERSION,
            provider_id: self.provider_id.clone(),
            model: self.model.clone(),
            stats,
            messages: kept,
            archived_messages,
            archive_batches: selected_batches,
            turns,
            tool_versions,
        })
    }
}

/// Why a tool in the session's version snapshot no longer
/// matches the currently loaded set (§3.32).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResumeWarning {
    VersionChanged {
        tool: String,
        was: String,
        now: String,
    },
    Disabled {
        tool: String,
    },
    Removed {
        tool: String,
    },
}

/// Compare the session's version snapshot against the tools
/// currently loaded. `disabled` names tools that exist but are
/// toggled off; everything else missing is removed.
#[must_use]
pub fn resume_warnings<S: std::hash::BuildHasher>(
    session: &Session,
    available: &[tools::ToolInfo],
    disabled: &HashSet<String, S>,
) -> Vec<ResumeWarning> {
    let mut warnings = Vec::new();
    for (tool, was) in &session.tool_versions {
        if disabled.contains(tool) {
            warnings.push(ResumeWarning::Disabled { tool: tool.clone() });
            continue;
        }
        match available.iter().find(|info| &info.name == tool) {
            Some(info) if &info.version != was => warnings.push(ResumeWarning::VersionChanged {
                tool: tool.clone(),
                was: was.clone(),
                now: info.version.clone(),
            }),
            Some(_) => {}
            None => warnings.push(ResumeWarning::Removed { tool: tool.clone() }),
        }
    }
    warnings
}

/// Session file access under `<global-dir>/sessions/`.
#[derive(Debug, Clone)]
pub struct SessionStore {
    root: PathBuf,
}

impl SessionStore {
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    #[must_use]
    pub fn path_for(&self, workspace_id: Uuid, session_id: Uuid) -> PathBuf {
        self.root
            .join(workspace_id.to_string())
            .join(format!("{session_id}.json"))
    }

    /// Create a fresh session (unsaved until [`save`](Self::save)).
    #[must_use]
    pub fn create(&self, workspace_id: Uuid) -> Session {
        Session::new(workspace_id)
    }

    /// Persist a session atomically: write a temp file in the
    /// same directory, then rename over the target.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] on I/O failure.
    pub fn save(&self, session: &Session) -> Result<(), StoreError> {
        let path = self.path_for(session.workspace_id, session.id);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|source| StoreError::io("creating session directory", source))?;
        }
        let text = serde_json::to_string_pretty(session).map_err(|e| StoreError::Corrupt {
            path: path.clone(),
            detail: e.to_string(),
        })?;
        let temp = path.with_extension("json.tmp");
        std::fs::write(&temp, text)
            .map_err(|source| StoreError::io("writing session temp file", source))?;
        std::fs::rename(&temp, &path)
            .map_err(|source| StoreError::io("replacing session file", source))?;
        Ok(())
    }

    /// Load a session.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::SessionNotFound`] when the file is
    /// missing, [`StoreError::Corrupt`] when it cannot be parsed.
    pub fn load(&self, workspace_id: Uuid, session_id: Uuid) -> Result<Session, StoreError> {
        let path = self.path_for(workspace_id, session_id);
        let text = std::fs::read_to_string(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                StoreError::SessionNotFound(session_id.to_string())
            } else {
                StoreError::io("reading session file", e)
            }
        })?;
        serde_json::from_str(&text).map_err(|e| StoreError::Corrupt {
            path,
            detail: e.to_string(),
        })
    }

    /// All sessions for a workspace, most recently updated first.
    /// Corrupt files are skipped rather than failing the list.
    #[must_use]
    pub fn list(&self, workspace_id: Uuid) -> Vec<Session> {
        let dir = self.root.join(workspace_id.to_string());
        let mut sessions: Vec<Session> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .filter_map(std::result::Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
            .filter_map(|path| std::fs::read_to_string(path).ok())
            .filter_map(|text| serde_json::from_str::<Session>(&text).ok())
            .collect();
        sessions.sort_by_key(|session| std::cmp::Reverse(session.updated_at));
        sessions
    }

    /// Search titles and transcript content, including archived
    /// messages. Results retain the normal newest-first ordering.
    #[must_use]
    pub fn search(&self, workspace_id: Uuid, query: &str) -> Vec<Session> {
        let needle = query.to_lowercase();
        self.list(workspace_id)
            .into_iter()
            .filter(|session| {
                needle.is_empty()
                    || session.title.to_lowercase().contains(&needle)
                    || session
                        .messages
                        .iter()
                        .chain(&session.archived_messages)
                        .any(|message| {
                            serde_json::to_string(message)
                                .is_ok_and(|text| text.to_lowercase().contains(&needle))
                        })
            })
            .collect()
    }

    /// Delete a session file.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError::SessionNotFound`] when absent.
    pub fn delete(&self, workspace_id: Uuid, session_id: Uuid) -> Result<(), StoreError> {
        let path = self.path_for(workspace_id, session_id);
        std::fs::remove_file(&path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                StoreError::SessionNotFound(session_id.to_string())
            } else {
                StoreError::io("deleting session file", e)
            }
        })
    }

    /// Rename a session and persist.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the session is missing or
    /// the write fails.
    pub fn rename(
        &self,
        workspace_id: Uuid,
        session_id: Uuid,
        title: &str,
    ) -> Result<Session, StoreError> {
        let mut session = self.load(workspace_id, session_id)?;
        session.title = title.to_string();
        session.updated_at = Utc::now();
        self.save(&session)?;
        Ok(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use harness_core::{Block, MessageRole};

    fn sample_session() -> Session {
        let mut session = Session::new(Uuid::new_v4());
        session.title = "Fix flaky test".to_string();
        session.messages.push(Message::new(
            MessageRole::User,
            vec![Block::text("Fix the flaky test")],
        ));
        let mut call = Block::ToolCall {
            id: "call_1".to_string(),
            tool: "read".to_string(),
            tool_version: Some("1.0.0".to_string()),
            args: serde_json::json!({ "path": "src/lib.rs" }),
            status: harness_core::ToolCallStatus::Succeeded,
            redacted: false,
            result: Some("fn main() {}".to_string()),
            collapsed: false,
            started_at: None,
            finished_at: None,
            duration_ms: Some(42),
        };
        call.stamp_timing(
            chrono::DateTime::from_timestamp(1_700_000_000, 0).unwrap(),
            chrono::DateTime::from_timestamp(1_700_000_000, 42_000_000).unwrap(),
            42,
        );
        session
            .messages
            .push(Message::new(MessageRole::Assistant, vec![call]));
        session
    }

    #[test]
    fn round_trip_preserves_messages_and_timing() {
        let root = tempfile::tempdir().unwrap();
        let store = SessionStore::new(root.path());
        let session = sample_session();
        store.save(&session).unwrap();
        let loaded = store.load(session.workspace_id, session.id).unwrap();
        assert_eq!(loaded, session);
        assert_eq!(loaded.schema_version, 1);
        // No temp file left behind.
        let dir_entries: Vec<_> = std::fs::read_dir(
            store
                .path_for(session.workspace_id, session.id)
                .parent()
                .unwrap(),
        )
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
        assert_eq!(dir_entries, vec![format!("{}.json", session.id)]);
    }

    #[test]
    fn list_is_newest_first_and_skips_corrupt() {
        let root = tempfile::tempdir().unwrap();
        let store = SessionStore::new(root.path());
        let mut older = sample_session();
        older.updated_at = chrono::DateTime::from_timestamp(1, 0).unwrap();
        let mut newer = sample_session();
        newer.workspace_id = older.workspace_id;
        newer.updated_at = chrono::DateTime::from_timestamp(2, 0).unwrap();
        store.save(&older).unwrap();
        store.save(&newer).unwrap();
        std::fs::write(store.path_for(older.workspace_id, Uuid::new_v4()), "{bad").unwrap();
        let listed = store.list(older.workspace_id);
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, newer.id);
    }

    #[test]
    fn search_covers_titles_and_archived_content() {
        let root = tempfile::tempdir().unwrap();
        let store = SessionStore::new(root.path());
        let mut session = sample_session();
        session.title = "Database migration".into();
        session.archived_messages.push(Message::new(
            MessageRole::User,
            vec![Block::text("needle in archived text")],
        ));
        store.save(&session).unwrap();
        assert_eq!(store.search(session.workspace_id, "migration").len(), 1);
        assert_eq!(store.search(session.workspace_id, "archived text").len(), 1);
        assert_eq!(store.search(session.workspace_id, "not present").len(), 0);
    }

    #[test]
    fn record_turn_folds_stats_and_snapshot() {
        let mut session = sample_session();
        let stats = TurnStats {
            prompt_tokens: 100,
            completion_tokens: 20,
            estimated: false,
            model: "test-model".into(),
            active_ms: 5_000,
            idle_ms: 1_000,
            tool_calls: 1,
            mutations: 0,
            verified: true,
            verification_enabled: true,
        };
        session.record_turn(&stats);
        assert_eq!(session.stats.prompt_tokens, 100);
        assert_eq!(session.stats.turn_count, 1);
        assert_eq!(
            session.tool_versions.get("read").map(String::as_str),
            Some("1.0.0")
        );
        assert_eq!(session.turns[0].total_tokens, 120);
        assert!(!session.turns[0].estimated);
    }

    #[test]
    fn title_generation_caps_and_trims() {
        assert_eq!(
            Session::title_from_first_message("Fix the flaky test\nmore detail"),
            "Fix the flaky test"
        );
        assert_eq!(
            Session::title_from_first_message(&"a".repeat(70)),
            format!("{}…", "a".repeat(59))
        );
        assert_eq!(Session::title_from_first_message("  \n"), "New session");
    }

    #[test]
    fn fork_keeps_prefix_and_compaction_archive() {
        let mut session = sample_session();
        session.archived_messages.push(Message::new(
            MessageRole::User,
            vec![Block::text("archived turn")],
        ));
        session.messages.push(Message::new(
            MessageRole::Assistant,
            vec![Block::Compaction {
                text: "summary of archived turns".to_string(),
                compacted_turn_count: 1,
                kept_turn_count: 2,
                model: "test-model".to_string(),
                tokens_before: 9_000,
                tokens_after: 200,
                started_at: None,
                finished_at: None,
                duration_ms: Some(61),
            }],
        ));
        session.messages.push(Message::new(
            MessageRole::User,
            vec![Block::text("later question")],
        ));
        let cutoff = session.messages[2].id.clone();
        let forked = session.fork(&cutoff).unwrap();
        assert_eq!(forked.messages.len(), 3);
        assert_eq!(forked.archived_messages.len(), 1);
        assert_eq!(forked.title, "Fork of Fix flaky test");
        assert_ne!(forked.id, session.id);
        assert!(matches!(
            session.fork("missing"),
            Err(StoreError::MessageNotFound(_))
        ));
    }

    #[test]
    fn fork_selects_only_compactions_in_prefix_and_preserves_stats() {
        let mut session = sample_session();
        let compaction = |text: &str| Block::Compaction {
            text: text.to_string(),
            compacted_turn_count: 1,
            kept_turn_count: 1,
            model: "test-model".to_string(),
            tokens_before: 100,
            tokens_after: 10,
            started_at: None,
            finished_at: None,
            duration_ms: None,
        };
        let first = Message::new(
            harness_core::MessageRole::Assistant,
            vec![compaction("first summary")],
        );
        let second = Message::new(
            harness_core::MessageRole::Assistant,
            vec![compaction("second summary")],
        );
        session.messages = vec![
            Message::user_text("before"),
            first.clone(),
            Message::user_text("middle"),
            second.clone(),
            Message::user_text("after"),
        ];
        let early = Message::user_text("early archive");
        let late = Message::user_text("late archive");
        session.archived_messages = vec![early.clone(), late.clone()];
        session.archive_batches = vec![
            ArchiveBatch {
                compaction_message_id: first.id.clone(),
                messages: vec![early],
            },
            ArchiveBatch {
                compaction_message_id: second.id.clone(),
                messages: vec![late],
            },
        ];
        let turn = |number: usize, started_at: DateTime<Utc>, tokens: u32| TurnRecord {
            turn: number,
            model: "test-model".to_string(),
            prompt_tokens: tokens,
            completion_tokens: 2,
            total_tokens: tokens + 2,
            estimated: false,
            active_ms: 100,
            idle_ms: 10,
            tool_calls: 1,
            mutations: 1,
            verified: true,
            verification_enabled: true,
            started_at,
        };
        session.turns = vec![
            turn(1, first.created_at, 10),
            turn(2, second.created_at, 20),
        ];

        let forked = session.fork(&first.id).unwrap();
        assert_eq!(forked.archived_messages.len(), 1);
        assert!(matches!(
            &forked.archived_messages[0].blocks[0],
            Block::Text { text, .. } if text == "early archive"
        ));
        assert_eq!(forked.archive_batches.len(), 1);
        assert_eq!(forked.archive_batches[0].compaction_message_id, first.id);
        assert_eq!(forked.stats.turn_count, 1);
        assert_eq!(forked.stats.prompt_tokens, 10);
        assert_eq!(forked.turns.len(), 1);
        assert_eq!(forked.turns[0].turn, 1);
    }

    #[test]
    fn resume_warnings_cover_changed_disabled_removed() {
        let mut session = sample_session();
        session.tool_versions.insert("read".into(), "1.0.0".into());
        session.tool_versions.insert("write".into(), "1.0.0".into());
        session.tool_versions.insert("shell".into(), "2.0.0".into());
        let available = vec![
            tools::ToolInfo {
                name: "read".into(),
                description: String::new(),
                args_schema: serde_json::json!({}),
                side_effects: tools::SideEffects::ReadOnly,
                version: "1.1.0".into(),
            },
            tools::ToolInfo {
                name: "write".into(),
                description: String::new(),
                args_schema: serde_json::json!({}),
                side_effects: tools::SideEffects::Mutating,
                version: "1.0.0".into(),
            },
        ];
        let mut disabled = HashSet::new();
        disabled.insert("write".to_string());
        assert_eq!(
            resume_warnings(&session, &available, &disabled),
            vec![
                ResumeWarning::VersionChanged {
                    tool: "read".into(),
                    was: "1.0.0".into(),
                    now: "1.1.0".into(),
                },
                ResumeWarning::Removed {
                    tool: "shell".into()
                },
                ResumeWarning::Disabled {
                    tool: "write".into()
                },
            ]
        );
    }
}
