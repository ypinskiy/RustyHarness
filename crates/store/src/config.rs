//! `config.toml` persistence (PLAN §5.1/§5.6) and API-key
//! storage per ADR 0004: keys live in the OS keyring first,
//! with a clearly-marked file fallback when the keyring is
//! unavailable. `config.toml` never carries a key except the
//! fallback field, and keyring failures never block startup.

use std::{collections::BTreeMap, path::Path};

use serde::{Deserialize, Serialize};

use crate::error::StoreError;

/// Provider metadata (never a key).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderConfig {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub base_url: Option<String>,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    /// File fallback for the API key, only set when the OS
    /// keyring is unavailable (ADR 0004). Migrated back to the
    /// keyring on the next successful save.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_fallback: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneralSettings {
    #[serde(default)]
    pub default_provider: Option<String>,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub default_thinking: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiagnosticsSettings {
    #[serde(default = "default_true")]
    pub auto_run: bool,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u64,
}

fn default_true() -> bool {
    true
}

fn default_timeout() -> u64 {
    120
}

impl Default for DiagnosticsSettings {
    fn default() -> Self {
        Self {
            auto_run: true,
            command: None,
            timeout_seconds: 120,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub general: GeneralSettings,
    #[serde(default)]
    pub providers: Vec<ProviderConfig>,
    #[serde(default)]
    pub diagnostics: DiagnosticsSettings,
    /// `[mcp.servers.*]` passthrough (PLAN §5.6): parsed by the
    /// `mcp` crate, round-tripped here untouched.
    #[serde(default)]
    pub mcp: BTreeMap<String, toml::Value>,
}

/// Load `config.toml`; a missing file yields defaults.
///
/// # Errors
///
/// Returns [`StoreError`] when the file is unparsable or unreadable.
pub fn load_config(path: &Path) -> Result<AppConfig, StoreError> {
    match std::fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).map_err(|e| StoreError::Corrupt {
            path: path.to_path_buf(),
            detail: e.to_string(),
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(AppConfig::default()),
        Err(source) => Err(StoreError::io("reading config.toml", source)),
    }
}

/// Save `config.toml` atomically (temp file + rename).
///
/// # Errors
///
/// Returns [`StoreError`] when the write fails.
pub fn save_config(path: &Path, config: &AppConfig) -> Result<(), StoreError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|source| StoreError::io("creating config directory", source))?;
    }
    let text = toml::to_string_pretty(config).map_err(|e| StoreError::Corrupt {
        path: path.to_path_buf(),
        detail: e.to_string(),
    })?;
    let temp = path.with_extension("toml.tmp");
    std::fs::write(&temp, text)
        .map_err(|source| StoreError::io("writing config temp file", source))?;
    std::fs::rename(&temp, path)
        .map_err(|source| StoreError::io("replacing config file", source))?;
    Ok(())
}

/// Keyring access, abstracted so the fallback path is testable
/// without an OS secret service.
pub trait KeyStore: Send + Sync {
    /// # Errors
    ///
    /// Returns a message when the backend fails (no secret
    /// service, locked store, ...).
    fn get(&self, provider_id: &str) -> Result<Option<String>, String>;
    /// # Errors
    ///
    /// See [`KeyStore::get`].
    fn set(&self, provider_id: &str, key: &str) -> Result<(), String>;
    /// # Errors
    ///
    /// See [`KeyStore::get`].
    fn delete(&self, provider_id: &str) -> Result<(), String>;
}

/// In-memory key store for tests.
#[derive(Debug, Default)]
pub struct MemoryKeyStore {
    keys: std::sync::Mutex<BTreeMap<String, String>>,
}

impl KeyStore for MemoryKeyStore {
    fn get(&self, provider_id: &str) -> Result<Option<String>, String> {
        Ok(self.keys.lock().unwrap().get(provider_id).cloned())
    }

    fn set(&self, provider_id: &str, key: &str) -> Result<(), String> {
        self.keys
            .lock()
            .unwrap()
            .insert(provider_id.to_string(), key.to_string());
        Ok(())
    }

    fn delete(&self, provider_id: &str) -> Result<(), String> {
        self.keys.lock().unwrap().remove(provider_id);
        Ok(())
    }
}

/// OS keyring (service `RustyHarness`, username = provider id)
/// with a `config.toml` fallback. A keyring error on save
/// writes the fallback field and reports success-with-warning
/// via the returned `bool` (true = keyring used).
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
pub struct OsKeyStore;

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
impl KeyStore for OsKeyStore {
    fn get(&self, provider_id: &str) -> Result<Option<String>, String> {
        let entry = keyring::Entry::new("RustyHarness", provider_id).map_err(|e| e.to_string())?;
        match entry.get_password() {
            Ok(key) => Ok(Some(key)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn set(&self, provider_id: &str, key: &str) -> Result<(), String> {
        keyring::Entry::new("RustyHarness", provider_id)
            .map_err(|e| e.to_string())?
            .set_password(key)
            .map_err(|e| e.to_string())
    }

    fn delete(&self, provider_id: &str) -> Result<(), String> {
        let entry = keyring::Entry::new("RustyHarness", provider_id).map_err(|e| e.to_string())?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Save a provider's API key: keyring first; on keyring error,
/// store it in `config.toml` as `api_key_fallback`. Returns
/// true when the keyring was used. A successful keyring write
/// clears any stale fallback.
///
/// # Errors
///
/// Returns [`StoreError`] when the config file cannot be read
/// or written.
pub fn save_api_key(
    config_path: &Path,
    store: &dyn KeyStore,
    provider_id: &str,
    key: &str,
) -> Result<bool, StoreError> {
    if store.set(provider_id, key).is_ok() {
        let mut config = load_config(config_path)?;
        if let Some(provider) = config.providers.iter_mut().find(|p| p.id == provider_id)
            && provider.api_key_fallback.take().is_some()
        {
            save_config(config_path, &config)?;
        }
        return Ok(true);
    }
    let mut config = load_config(config_path)?;
    if let Some(provider) = config.providers.iter_mut().find(|p| p.id == provider_id) {
        provider.api_key_fallback = Some(key.to_string());
        save_config(config_path, &config)?;
    }
    Ok(false)
}

/// Load a provider's API key: keyring first, then the file
/// fallback. `None` when neither has one.
pub fn load_api_key(config_path: &Path, store: &dyn KeyStore, provider_id: &str) -> Option<String> {
    if let Ok(Some(key)) = store.get(provider_id) {
        return Some(key);
    }
    load_config(config_path)
        .ok()?
        .providers
        .into_iter()
        .find(|p| p.id == provider_id)?
        .api_key_fallback
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_round_trip_preserves_providers_and_mcp_passthrough() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("config.toml");
        let mut config = AppConfig::default();
        config.providers.push(ProviderConfig {
            id: "lmstudio".into(),
            name: "LM Studio".into(),
            base_url: Some("http://localhost:1234/v1".into()),
            default_model: Some("qwen".into()),
            headers: BTreeMap::new(),
            api_key_fallback: None,
        });
        config.mcp.insert(
            "github".into(),
            toml::Value::Table({
                let mut table = toml::map::Map::new();
                table.insert("transport".into(), toml::Value::String("stdio".into()));
                table.insert("command".into(), toml::Value::String("npx".into()));
                table
            }),
        );
        save_config(&path, &config).unwrap();
        assert_eq!(load_config(&path).unwrap(), config);
        assert!(!std::fs::read_to_string(&path).unwrap().contains("api_key"));
    }

    #[test]
    fn missing_config_is_defaults() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(
            load_config(&root.path().join("config.toml")).unwrap(),
            AppConfig::default()
        );
    }

    #[test]
    fn keyring_used_when_available_fallback_when_not() {
        #[allow(clippy::items_after_statements)]
        struct BrokenKeyStore;
        impl KeyStore for BrokenKeyStore {
            fn get(&self, _: &str) -> Result<Option<String>, String> {
                Err("no secret service".into())
            }
            fn set(&self, _: &str, _: &str) -> Result<(), String> {
                Err("no secret service".into())
            }
            fn delete(&self, _: &str) -> Result<(), String> {
                Err("no secret service".into())
            }
        }

        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("config.toml");
        let mut config = AppConfig::default();
        config.providers.push(ProviderConfig {
            id: "p1".into(),
            name: "P1".into(),
            base_url: None,
            default_model: None,
            headers: BTreeMap::new(),
            api_key_fallback: None,
        });
        save_config(&path, &config).unwrap();

        let store = MemoryKeyStore::default();
        assert!(save_api_key(&path, &store, "p1", "sk-live").unwrap());
        assert_eq!(
            load_api_key(&path, &store, "p1").as_deref(),
            Some("sk-live")
        );

        let broken = BrokenKeyStore;
        assert!(!save_api_key(&path, &broken, "p1", "sk-fallback").unwrap());
        assert_eq!(
            load_api_key(&path, &broken, "p1").as_deref(),
            Some("sk-fallback"),
            "fallback readable when keyring unavailable"
        );
        // Migrating back: a successful keyring save clears the fallback.
        assert!(save_api_key(&path, &store, "p1", "sk-live-again").unwrap());
        assert!(
            load_config(&path).unwrap().providers[0]
                .api_key_fallback
                .is_none()
        );
    }
}
