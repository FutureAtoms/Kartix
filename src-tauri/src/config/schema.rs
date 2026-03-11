// src-tauri/src/config/schema.rs
//
// Typed configuration schema with TOML serialization.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use thiserror::Error;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to read config file: {0}")]
    ReadFailed(#[from] std::io::Error),

    #[error("failed to parse config: {0}")]
    ParseFailed(#[from] toml::de::Error),

    #[error("failed to serialize config: {0}")]
    SerializeFailed(#[from] toml::ser::Error),
}

pub type ConfigResult<T> = Result<T, ConfigError>;

// ---------------------------------------------------------------------------
// Config structs
// ---------------------------------------------------------------------------

/// Root configuration for Kartix terminal.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KartixConfig {
    /// Config schema version for migrations.
    pub version: u32,
    pub terminal: TerminalConfig,
    pub appearance: AppearanceConfig,
    pub keybindings: KeybindingsConfig,
    pub agents: AgentConfig,
    pub checkpoints: CheckpointConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TerminalConfig {
    /// Override the default shell (e.g. `/bin/zsh`). `None` means auto-detect.
    pub default_shell: Option<String>,
    /// Number of scrollback lines to retain.
    pub scrollback_lines: u32,
    /// Cursor style: "block", "underline", or "bar".
    pub cursor_style: String,
    /// Font family name.
    pub font_family: String,
    /// Font size in points.
    pub font_size: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppearanceConfig {
    /// Theme name (e.g. "dark", "light", or a custom theme id).
    pub theme: String,
    /// Whether to show native window decorations.
    pub window_decorations: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct KeybindingsConfig {
    /// Custom keybinding overrides: action name -> key combo string.
    pub custom: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentConfig {
    /// Explicit path overrides for agent CLI binaries.
    /// Accepts either provider/binary ids (e.g. "claude", "codex") or
    /// surface ids (e.g. "claude_code_cli") and maps them to an absolute path.
    #[serde(default)]
    pub cli_paths: HashMap<String, String>,
    /// Default provider for the operator panel.
    #[serde(default = "default_agent_provider")]
    pub default_provider: String,
    /// Default approval posture for autonomous agent runs.
    #[serde(default = "default_agent_approval_mode")]
    pub default_approval_mode: String,
    /// Last auto-detected absolute paths persisted by the install bootstrap.
    #[serde(default)]
    pub detected_cli_paths: HashMap<String, String>,
    /// Last persisted install-check result per provider.
    #[serde(default)]
    pub install_checks: HashMap<String, PersistedAgentInstallCheck>,
    /// Timestamp when the first-launch install bootstrap completed.
    #[serde(default)]
    pub bootstrap_completed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct PersistedAgentInstallCheck {
    pub status: String,
    pub auth_status: String,
    pub version: Option<String>,
    pub path: Option<String>,
    pub discovery_tier: Option<String>,
    pub checked_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CheckpointConfig {
    /// Whether crash-state restore is enabled.
    pub restore_enabled: bool,
}

// ---------------------------------------------------------------------------
// GeneralConfig — subset exposed to the frontend via IPC
// ---------------------------------------------------------------------------

/// A frontend-friendly subset of KartixConfig covering terminal + appearance.
/// Agent-specific fields are excluded.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneralConfig {
    pub default_shell: Option<String>,
    pub scrollback_lines: u32,
    pub cursor_style: String,
    pub font_family: String,
    /// Font size in points (f64 to allow sub-pixel sizes on the frontend).
    pub font_size: f64,
    /// Theme: "dark", "light", or "system".
    pub theme: String,
    pub window_decorations: bool,
}

impl GeneralConfig {
    /// Build a `GeneralConfig` from the full `KartixConfig`.
    pub fn from_kartix(config: &KartixConfig) -> Self {
        Self {
            default_shell: config.terminal.default_shell.clone(),
            scrollback_lines: config.terminal.scrollback_lines,
            cursor_style: config.terminal.cursor_style.clone(),
            font_family: config.terminal.font_family.clone(),
            font_size: config.terminal.font_size as f64,
            theme: config.appearance.theme.clone(),
            window_decorations: config.appearance.window_decorations,
        }
    }

    /// Apply `GeneralConfig` values back into a `KartixConfig`.
    pub fn apply_to(&self, config: &mut KartixConfig) {
        config.terminal.default_shell = self.default_shell.clone();
        config.terminal.scrollback_lines = self.scrollback_lines;
        config.terminal.cursor_style = self.cursor_style.clone();
        config.terminal.font_family = self.font_family.clone();
        config.terminal.font_size = self.font_size.round() as u32;
        config.appearance.theme = self.theme.clone();
        config.appearance.window_decorations = self.window_decorations;
    }

    /// Validate field values. Returns `Ok(())` or an error message.
    pub fn validate(&self) -> Result<(), String> {
        if self.font_size < 6.0 || self.font_size > 72.0 {
            return Err(format!(
                "font_size must be between 6 and 72, got {}",
                self.font_size
            ));
        }
        if self.scrollback_lines == 0 || self.scrollback_lines > 1_000_000 {
            return Err(format!(
                "scrollback_lines must be between 1 and 1,000,000, got {}",
                self.scrollback_lines
            ));
        }
        let valid_cursor_styles = ["block", "underline", "bar"];
        if !valid_cursor_styles.contains(&self.cursor_style.as_str()) {
            return Err(format!(
                "cursor_style must be one of {:?}, got {:?}",
                valid_cursor_styles, self.cursor_style
            ));
        }
        let valid_themes = ["dark", "light", "system"];
        if !valid_themes.contains(&self.theme.as_str()) {
            return Err(format!(
                "theme must be one of {:?}, got {:?}",
                valid_themes, self.theme
            ));
        }
        if self.font_family.trim().is_empty() {
            return Err("font_family must not be empty".to_string());
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Default implementations
// ---------------------------------------------------------------------------

impl Default for KartixConfig {
    fn default() -> Self {
        Self {
            version: 1,
            terminal: TerminalConfig::default(),
            appearance: AppearanceConfig::default(),
            keybindings: KeybindingsConfig::default(),
            agents: AgentConfig::default(),
            checkpoints: CheckpointConfig::default(),
        }
    }
}

impl Default for TerminalConfig {
    fn default() -> Self {
        Self {
            default_shell: None,
            scrollback_lines: 10_000,
            cursor_style: "block".to_string(),
            font_family: "JetBrains Mono".to_string(),
            font_size: 14,
        }
    }
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            theme: "dark".to_string(),
            window_decorations: true,
        }
    }
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            cli_paths: HashMap::new(),
            default_provider: default_agent_provider(),
            default_approval_mode: default_agent_approval_mode(),
            detected_cli_paths: HashMap::new(),
            install_checks: HashMap::new(),
            bootstrap_completed_at: None,
        }
    }
}

fn default_agent_provider() -> String {
    "claude_code_cli".to_string()
}

fn default_agent_approval_mode() -> String {
    "edit".to_string()
}

// ---------------------------------------------------------------------------
// Path helpers
// ---------------------------------------------------------------------------

const APP_QUALIFIER: &str = "com.kartix.terminal";
const CONFIG_FILENAME: &str = "kartix.toml";

/// Returns the default config file path.
///
/// macOS:  `~/Library/Application Support/com.kartix.terminal/kartix.toml`
/// Linux:  `~/.config/com.kartix.terminal/kartix.toml`
/// Windows: `{FOLDERID_RoamingAppData}\com.kartix.terminal\kartix.toml`
pub fn config_path() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join(APP_QUALIFIER).join(CONFIG_FILENAME)
}

// ---------------------------------------------------------------------------
// Load / Save
// ---------------------------------------------------------------------------

/// Load a `KartixConfig` from the given TOML file path.
///
/// If the file does not exist a default config is returned (and saved).
pub fn load(path: &std::path::Path) -> ConfigResult<KartixConfig> {
    if !path.exists() {
        let config = KartixConfig::default();
        save(path, &config)?;
        return Ok(config);
    }

    let contents = std::fs::read_to_string(path)?;
    let mut config: KartixConfig = toml::from_str(&contents)?;
    if super::migration::migrate(&mut config)? {
        save(path, &config)?;
    }
    Ok(config)
}

/// Save a `KartixConfig` to the given TOML file path, creating parent
/// directories as needed.
pub fn save(path: &std::path::Path, config: &KartixConfig) -> ConfigResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let serialized = toml::to_string_pretty(config)?;
    std::fs::write(path, serialized)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn default_config_has_version_1() {
        let config = KartixConfig::default();
        assert_eq!(config.version, 1);
    }

    #[test]
    fn default_terminal_config_values() {
        let tc = TerminalConfig::default();
        assert_eq!(tc.scrollback_lines, 10_000);
        assert_eq!(tc.cursor_style, "block");
        assert_eq!(tc.font_family, "JetBrains Mono");
        assert_eq!(tc.font_size, 14);
        assert!(tc.default_shell.is_none());
    }

    #[test]
    fn default_appearance_config_values() {
        let ac = AppearanceConfig::default();
        assert_eq!(ac.theme, "dark");
        assert!(ac.window_decorations);
    }

    #[test]
    fn round_trip_serialization() {
        let config = KartixConfig::default();
        let serialized = toml::to_string_pretty(&config).expect("serialization failed");
        let deserialized: KartixConfig =
            toml::from_str(&serialized).expect("deserialization failed");
        assert_eq!(deserialized.version, config.version);
        assert_eq!(deserialized.terminal.font_size, config.terminal.font_size);
        assert_eq!(deserialized.appearance.theme, config.appearance.theme);
    }

    #[test]
    fn save_and_load_config_file() {
        let dir = std::env::temp_dir().join("kartix_test_config");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test_kartix.toml");

        let mut config = KartixConfig::default();
        config.terminal.font_size = 20;
        config.appearance.theme = "light".to_string();

        save(&path, &config).expect("save should succeed");
        let loaded = load(&path).expect("load should succeed");

        assert_eq!(loaded.terminal.font_size, 20);
        assert_eq!(loaded.appearance.theme, "light");

        // Cleanup
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn load_nonexistent_returns_default() {
        let path = std::env::temp_dir()
            .join("kartix_test_config_nonexist")
            .join("does_not_exist.toml");
        let config = load(&path).expect("load should succeed with default");
        assert_eq!(config.version, 1);

        // Cleanup the file that was created as default
        let _ = std::fs::remove_file(&path);
        if let Some(parent) = path.parent() {
            let _ = std::fs::remove_dir(parent);
        }
    }

    #[test]
    fn load_malformed_toml_returns_error() {
        let dir = std::env::temp_dir().join("kartix_test_config_bad");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bad.toml");

        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(b"this is not valid TOML{{{").unwrap();

        let result = load(&path);
        assert!(result.is_err());

        // Cleanup
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn config_path_is_not_empty() {
        let path = config_path();
        assert!(!path.to_string_lossy().is_empty());
        assert!(path.to_string_lossy().contains("com.kartix.terminal"));
    }

    #[test]
    fn agent_config_default_has_empty_paths() {
        let ac = AgentConfig::default();
        assert!(ac.cli_paths.is_empty());
        assert!(ac.detected_cli_paths.is_empty());
        assert!(ac.install_checks.is_empty());
        assert!(ac.bootstrap_completed_at.is_none());
        assert_eq!(ac.default_provider, "claude_code_cli");
        assert_eq!(ac.default_approval_mode, "edit");
    }

    #[test]
    fn checkpoint_config_default_restore_disabled() {
        let cc = CheckpointConfig::default();
        assert!(!cc.restore_enabled);
    }

    #[test]
    fn keybindings_config_default_empty_custom() {
        let kc = KeybindingsConfig::default();
        assert!(kc.custom.is_empty());
    }
}
