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
    /// Thinking dialect override (ADR 0002); None = infer
    /// from the base URL.
    #[serde(default)]
    pub thinking_style: Option<String>,
    /// File fallback for the API key, only set when the OS
    /// keyring is unavailable (ADR 0004). Migrated back to the
    /// keyring on the next successful save.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_fallback: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GeneralSettings {
    #[serde(default)]
    pub default_provider: Option<String>,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub default_thinking: Option<String>,
    /// Auto-approve tool calls without prompting.
    #[serde(default)]
    pub auto_approve_tools: bool,
    /// Cap on the context window used for estimates (0 = uncapped).
    #[serde(default)]
    pub context_size_cap: u32,
    /// Thinking-card default: `"expanded"` or `"collapsed"`.
    #[serde(default = "default_thinking_card")]
    pub thinking_card_default: String,
    /// Steer default: `"queue"` or `"steer"`.
    #[serde(default = "default_steer")]
    pub steer_default: String,
    /// Checkpoint retention count (ADR 0010); 0 uses the default.
    #[serde(default)]
    pub checkpoint_retention: usize,
    /// Tool-output truncation cap in bytes (0 = built-in default).
    #[serde(default = "default_output_truncation_cap")]
    pub output_truncation_cap: usize,
    /// Run secret detection on outputs (redaction, Phase 8).
    #[serde(default = "default_true")]
    pub secret_detection: bool,
    /// Theme file id from `<global-dir>/themes/` (PLAN §3.34).
    #[serde(default = "default_theme")]
    pub theme: String,
    /// Theme mode: `"system"`, `"light"`, or `"dark"`.
    #[serde(default = "default_theme_mode")]
    pub theme_mode: String,
    /// Token estimator: `auto`, `cl100k_base`, `o200k_base`, or `char`.
    #[serde(default = "default_tokenizer")]
    pub tokenizer: String,
    /// Max loop iterations per turn (PLAN §3.19 gate).
    #[serde(default = "default_turn_cap")]
    pub turn_cap: usize,
    /// Tool names whose success counts as verification.
    #[serde(default)]
    pub verification_tools: Vec<String>,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            default_provider: None,
            default_model: None,
            default_thinking: None,
            auto_approve_tools: false,
            context_size_cap: 0,
            thinking_card_default: default_thinking_card(),
            steer_default: default_steer(),
            checkpoint_retention: 0,
            output_truncation_cap: default_output_truncation_cap(),
            secret_detection: true,
            theme: default_theme(),
            theme_mode: default_theme_mode(),
            tokenizer: default_tokenizer(),
            turn_cap: default_turn_cap(),
            verification_tools: Vec::new(),
        }
    }
}

fn default_thinking_card() -> String {
    "expanded".to_string()
}

fn default_steer() -> String {
    "queue".to_string()
}

fn default_theme() -> String {
    "default".to_string()
}

fn default_theme_mode() -> String {
    "system".to_string()
}

fn default_tokenizer() -> String {
    "auto".to_string()
}

fn default_turn_cap() -> usize {
    25
}

fn default_output_truncation_cap() -> usize {
    32 * 1024
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DiagnosticsSettings {
    #[serde(default = "default_true")]
    pub auto_run: bool,
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default = "default_timeout")]
    pub timeout_seconds: u64,
    #[serde(default)]
    pub include_warnings: bool,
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
            include_warnings: false,
        }
    }
}

/// Compaction settings (PLAN §3.14 / §5.4). Values are clamped
/// on load; [`Self::clamped`] returns the effective settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[allow(clippy::struct_excessive_bools)]
pub struct CompactionSettings {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_trigger_percent")]
    pub trigger_percent: u8,
    #[serde(default = "default_keep_last_turns")]
    pub keep_last_turns: u8,
    #[serde(default = "default_max_summary_tokens")]
    pub max_summary_tokens: u32,
    #[serde(default = "default_true")]
    pub use_active_model: bool,
    #[serde(default)]
    pub compaction_provider_id: Option<String>,
    #[serde(default)]
    pub compaction_model: Option<String>,
    #[serde(default = "default_true")]
    pub preserve_open_tasks: bool,
    #[serde(default = "default_true")]
    pub preserve_files_changed: bool,
    #[serde(default = "default_true")]
    pub preserve_decisions: bool,
    #[serde(default = "default_true")]
    pub preserve_errors: bool,
    #[serde(default = "default_true")]
    pub preserve_pending_tool_results: bool,
}

fn default_trigger_percent() -> u8 {
    80
}

fn default_keep_last_turns() -> u8 {
    4
}

fn default_max_summary_tokens() -> u32 {
    2000
}

impl Default for CompactionSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            trigger_percent: 80,
            keep_last_turns: 4,
            max_summary_tokens: 2000,
            use_active_model: true,
            compaction_provider_id: None,
            compaction_model: None,
            preserve_open_tasks: true,
            preserve_files_changed: true,
            preserve_decisions: true,
            preserve_errors: true,
            preserve_pending_tool_results: true,
        }
    }
}

impl CompactionSettings {
    /// Return a copy with out-of-range values clamped to the
    /// documented ranges (trigger 50–95%, keep-last 1–20).
    #[must_use]
    pub fn clamped(mut self) -> Self {
        self.trigger_percent = self.trigger_percent.clamp(50, 95);
        self.keep_last_turns = self.keep_last_turns.clamp(1, 20);
        self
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
    #[serde(default)]
    pub compaction: CompactionSettings,
    /// User capability overrides keyed `provider_id:model_id`
    /// (PLAN §3.26). `Some` fields win over probed values.
    #[serde(default)]
    pub model_overrides: BTreeMap<String, provider::ModelCapabilityOverrides>,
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
        Ok(text) => {
            let mut config: AppConfig = toml::from_str(&text).map_err(|e| StoreError::Corrupt {
                path: path.to_path_buf(),
                detail: e.to_string(),
            })?;
            config.compaction = config.compaction.clamped();
            if config.general.turn_cap == 0 {
                config.general.turn_cap = 25;
            }
            Ok(config)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(AppConfig::default()),
        Err(source) => Err(StoreError::io("reading config.toml", source)),
    }
}

fn restrict_sensitive_config_permissions(
    path: &Path,
    config: &AppConfig,
) -> Result<(), StoreError> {
    let sensitive = config
        .providers
        .iter()
        .any(|provider| provider.api_key_fallback.is_some() || !provider.headers.is_empty())
        || !config.mcp.is_empty();
    if !sensitive {
        return Ok(());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(|source| StoreError::io("restricting config permissions", source))?;
    }
    #[cfg(windows)]
    {
        let system_root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".to_string());
        let system32 = std::path::Path::new(&system_root).join("System32");
        let output = std::process::Command::new(system32.join("whoami.exe"))
            .arg("/user")
            .output()
            .map_err(|source| StoreError::io("reading current Windows user", source))?;
        let sid = String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|line| {
                line.split_whitespace()
                    .find(|part| part.starts_with("S-1-"))
            })
            .next_back()
            .ok_or_else(|| {
                StoreError::io(
                    "reading current Windows user SID",
                    std::io::Error::other("whoami returned no SID"),
                )
            })?
            .to_string();
        let status = std::process::Command::new(system32.join("icacls.exe"))
            .arg(path)
            .arg("/inheritance:r")
            .arg("/grant:r")
            .arg(format!("*{sid}:F"))
            .arg("/grant:r")
            .arg("*S-1-5-18:F")
            .status()
            .map_err(|source| StoreError::io("restricting config ACL", source))?;
        if !status.success() {
            return Err(StoreError::io(
                "restricting config ACL",
                std::io::Error::other("icacls failed"),
            ));
        }
    }
    Ok(())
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
    // Create/truncate the temp file before writing any secret, then apply
    // permissions/ACL while it is still empty. This avoids a window where
    // fallback credentials are readable with default permissions.
    std::fs::write(&temp, "")
        .map_err(|source| StoreError::io("creating config temp file", source))?;
    restrict_sensitive_config_permissions(&temp, config)?;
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
            thinking_style: None,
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
    fn compaction_clamps_out_of_range_values() {
        let settings = CompactionSettings {
            trigger_percent: 120,
            keep_last_turns: 0,
            ..CompactionSettings::default()
        }
        .clamped();
        assert_eq!(settings.trigger_percent, 95);
        assert_eq!(settings.keep_last_turns, 1);
        let settings = CompactionSettings {
            trigger_percent: 10,
            keep_last_turns: 99,
            ..CompactionSettings::default()
        }
        .clamped();
        assert_eq!(settings.trigger_percent, 50);
        assert_eq!(settings.keep_last_turns, 20);
    }

    #[test]
    fn load_config_clamps_compaction() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("config.toml");
        std::fs::write(
            &path,
            "[compaction]\ntrigger_percent = 200\nkeep_last_turns = 0\n",
        )
        .unwrap();
        let config = load_config(&path).unwrap();
        assert_eq!(config.compaction.trigger_percent, 95);
        assert_eq!(config.compaction.keep_last_turns, 1);
    }

    #[test]
    fn general_settings_round_trip_all_fields() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("config.toml");
        let config = AppConfig {
            general: GeneralSettings {
                default_provider: Some("lmstudio".into()),
                default_model: Some("qwen".into()),
                default_thinking: Some("high".into()),
                auto_approve_tools: true,
                context_size_cap: 4096,
                thinking_card_default: "collapsed".into(),
                steer_default: "steer".into(),
                checkpoint_retention: 3,
                output_truncation_cap: 8192,
                secret_detection: false,
                theme: "forest".into(),
                theme_mode: "dark".into(),
                tokenizer: "o200k_base".into(),
                turn_cap: 12,
                verification_tools: vec!["cargo_test".into(), "pytest".into()],
            },
            ..AppConfig::default()
        };
        save_config(&path, &config).unwrap();
        let loaded = load_config(&path).unwrap();
        assert_eq!(loaded.general, config.general);
    }

    #[test]
    fn missing_config_is_defaults() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(
            load_config(&root.path().join("config.toml")).unwrap(),
            AppConfig::default()
        );
    }

    #[cfg(unix)]
    #[test]
    fn provider_headers_make_config_private() {
        use std::os::unix::fs::PermissionsExt;

        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("config.toml");
        let mut config = AppConfig::default();
        config.providers.push(ProviderConfig {
            id: "p1".into(),
            name: "P1".into(),
            base_url: None,
            default_model: None,
            headers: BTreeMap::from([("Authorization".into(), "Bearer secret".into())]),
            thinking_style: None,
            api_key_fallback: None,
        });
        save_config(&path, &config).unwrap();
        let mode = std::fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[cfg(unix)]
    #[test]
    fn sensitive_config_is_private() {
        use std::os::unix::fs::PermissionsExt;

        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("config.toml");
        let mut config = AppConfig::default();
        config.providers.push(ProviderConfig {
            id: "p1".into(),
            name: "P1".into(),
            base_url: None,
            default_model: None,
            headers: BTreeMap::new(),
            thinking_style: None,
            api_key_fallback: Some("secret".into()),
        });
        save_config(&path, &config).unwrap();
        let mode = std::fs::metadata(path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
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
            thinking_style: None,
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
