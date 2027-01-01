//! Workspace registry (PLAN §4.3 / Phase 5): `<global>/workspaces.json`
//! holding one entry per workspace. The `workspace_id` is a UUID
//! assigned at first registration and never derived from the path,
//! so renaming or moving a workspace keeps its sessions.

use std::{collections::BTreeMap, path::PathBuf, time::SystemTime};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::StoreError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct WorkspaceToolPolicy {
    /// `None` inherits the global enabled setting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// `None` inherits the global auto-approve setting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_approve: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceEntry {
    pub id: Uuid,
    /// Absolute path of the workspace root.
    pub path: PathBuf,
    /// Display name; defaults to the folder name, overridable.
    pub name: String,
    pub last_opened_at: DateTime<Utc>,
    /// Per-workspace tool overrides. Missing entries inherit global
    /// settings, so existing workspaces remain compatible.
    #[serde(default)]
    pub tool_policies: BTreeMap<String, WorkspaceToolPolicy>,
}

impl WorkspaceEntry {
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("workspace")
            .to_string();
        Self {
            id: Uuid::new_v4(),
            path,
            name,
            last_opened_at: Utc::now(),
            tool_policies: BTreeMap::new(),
        }
    }
}

/// Registry file at `<global>/workspaces.json`. Writes are atomic
/// (temp file + rename) like session files.
#[derive(Debug, Clone, Default)]
pub struct WorkspaceRegistry {
    file: PathBuf,
    entries: Vec<WorkspaceEntry>,
}

impl WorkspaceRegistry {
    /// Load the registry; a missing file means an empty registry.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the file exists but is corrupt.
    pub fn load(file: impl Into<PathBuf>) -> Result<Self, StoreError> {
        let file = file.into();
        let entries = match std::fs::read_to_string(&file) {
            Ok(text) => serde_json::from_str(&text).map_err(|e| StoreError::Corrupt {
                path: file.clone(),
                detail: e.to_string(),
            })?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(source) => return Err(StoreError::io("reading workspace registry", source)),
        };
        Ok(Self { file, entries })
    }

    fn save(&self) -> Result<(), StoreError> {
        if let Some(parent) = self.file.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|source| StoreError::io("creating registry directory", source))?;
        }
        let text =
            serde_json::to_string_pretty(&self.entries).map_err(|e| StoreError::Corrupt {
                path: self.file.clone(),
                detail: e.to_string(),
            })?;
        let temp = self.file.with_extension("json.tmp");
        std::fs::write(&temp, text)
            .map_err(|source| StoreError::io("writing registry temp file", source))?;
        std::fs::rename(&temp, &self.file)
            .map_err(|source| StoreError::io("replacing registry file", source))?;
        Ok(())
    }

    /// Register a workspace path, returning its entry. Re-adding
    /// an existing path returns the same entry (stable id) and
    /// refreshes `last_opened_at`.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the registry cannot be written.
    ///
    /// # Panics
    ///
    /// Panics if the just-appended entry cannot be found.
    pub fn add(&mut self, path: impl Into<PathBuf>) -> Result<&WorkspaceEntry, StoreError> {
        let path = path.into();
        if let Some(index) = self.entries.iter().position(|e| e.path == path) {
            self.entries[index].last_opened_at = Utc::now();
            self.save()?;
            return Ok(&self.entries[index]);
        }
        self.entries.push(WorkspaceEntry::new(path));
        self.save()?;
        Ok(self.entries.last().unwrap())
    }

    /// Rename a workspace (display name only; id and path stay).
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the id is unknown or the
    /// registry cannot be written.
    pub fn rename(&mut self, id: Uuid, name: &str) -> Result<(), StoreError> {
        let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) else {
            return Err(StoreError::WorkspaceNotFound(id.to_string()));
        };
        entry.name = name.to_string();
        self.save()
    }

    /// Set or clear one workspace tool policy.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the workspace is unknown or the
    /// registry cannot be written.
    pub fn set_tool_policy(
        &mut self,
        id: Uuid,
        tool: &str,
        policy: WorkspaceToolPolicy,
    ) -> Result<(), StoreError> {
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) else {
            return Err(StoreError::WorkspaceNotFound(id.to_string()));
        };
        if policy.enabled.is_none() && policy.auto_approve.is_none() {
            entry.tool_policies.remove(tool);
        } else {
            entry.tool_policies.insert(tool.to_string(), policy);
        }
        self.save()
    }

    /// Remove a workspace from the registry. Session files are
    /// left untouched (deleting the registry entry is not a
    /// data deletion).
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the id is unknown or the
    /// registry cannot be written.
    pub fn remove(&mut self, id: Uuid) -> Result<(), StoreError> {
        let Some(index) = self.entries.iter().position(|e| e.id == id) else {
            return Err(StoreError::WorkspaceNotFound(id.to_string()));
        };
        self.entries.remove(index);
        self.save()
    }

    #[must_use]
    pub fn get(&self, id: Uuid) -> Option<&WorkspaceEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// Entries most-recently opened first.
    #[must_use]
    pub fn list(&self) -> Vec<&WorkspaceEntry> {
        let mut entries: Vec<&WorkspaceEntry> = self.entries.iter().collect();
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.last_opened_at));
        entries
    }

    #[must_use]
    pub fn last_opened(&self) -> Option<&WorkspaceEntry> {
        self.list().into_iter().next()
    }

    /// Stamp `last_opened_at` for `id` without changing anything else.
    ///
    /// # Errors
    ///
    /// Returns [`StoreError`] when the id is unknown or the
    /// registry cannot be written.
    pub fn touch(&mut self, id: Uuid) -> Result<(), StoreError> {
        let Some(entry) = self.entries.iter_mut().find(|e| e.id == id) else {
            return Err(StoreError::WorkspaceNotFound(id.to_string()));
        };
        entry.last_opened_at = Utc::now();
        self.save()
    }
}

/// Monotonic-ish timestamp helper (keeps tests honest about
/// ordering without depending on wall-clock granularity).
#[must_use]
pub fn now_utc() -> DateTime<Utc> {
    DateTime::<Utc>::from(SystemTime::now())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_is_idempotent_and_id_stable() {
        let root = tempfile::tempdir().unwrap();
        let mut registry = WorkspaceRegistry::load(root.path().join("workspaces.json")).unwrap();
        let first = registry.add("/ws/one").unwrap().id;
        let second = registry.add("/ws/one").unwrap().id;
        assert_eq!(first, second);
        assert_eq!(registry.list().len(), 1);
        assert_eq!(registry.get(first).unwrap().name, "one");
    }

    #[test]
    fn rename_keeps_id_and_persists() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("workspaces.json");
        let mut registry = WorkspaceRegistry::load(file.clone()).unwrap();
        let id = registry.add("/ws/one").unwrap().id;
        registry.rename(id, "Renamed").unwrap();
        let reloaded = WorkspaceRegistry::load(file).unwrap();
        assert_eq!(reloaded.get(id).unwrap().name, "Renamed");
    }

    #[test]
    fn tool_policies_round_trip() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("workspaces.json");
        let mut registry = WorkspaceRegistry::load(file.clone()).unwrap();
        let id = registry.add("/ws/one").unwrap().id;
        registry
            .set_tool_policy(
                id,
                "shell",
                WorkspaceToolPolicy {
                    enabled: Some(false),
                    auto_approve: Some(true),
                },
            )
            .unwrap();
        let reloaded = WorkspaceRegistry::load(file).unwrap();
        let policy = reloaded.get(id).unwrap().tool_policies["shell"].clone();
        assert_eq!(policy.enabled, Some(false));
        assert_eq!(policy.auto_approve, Some(true));
    }

    #[test]
    fn remove_and_missing_id_error() {
        let root = tempfile::tempdir().unwrap();
        let mut registry = WorkspaceRegistry::load(root.path().join("workspaces.json")).unwrap();
        let id = registry.add("/ws/one").unwrap().id;
        assert!(registry.remove(id).is_ok());
        assert!(matches!(
            registry.remove(id),
            Err(StoreError::WorkspaceNotFound(_))
        ));
    }
}
