// tests/e2e/config_test.rs
//
// End-to-end tests for the configuration subsystem:
// - Load / save / defaults
// - Missing file creates default
// - Schema validation
// - Config field correctness

use kartix_lib::config::schema::{self, KartixConfig};
use serial_test::serial;
use std::path::PathBuf;

fn temp_config_path() -> PathBuf {
    let dir = std::env::temp_dir().join("kartix_test_config");
    std::fs::create_dir_all(&dir).unwrap();
    dir.join(format!("kartix_test_{}.toml", uuid::Uuid::new_v4()))
}

#[test]
#[serial]
fn load_creates_default_when_missing() {
    let path = temp_config_path();
    assert!(!path.exists(), "config file should not exist yet");

    let config = schema::load(&path).expect("load should succeed");
    assert!(path.exists(), "load should have created the file");

    // Verify defaults
    assert_eq!(config.version, 1);
    assert!(config.terminal.default_shell.is_none());
    assert_eq!(config.terminal.scrollback_lines, 10_000);
    assert_eq!(config.terminal.cursor_style, "block");
    assert_eq!(config.terminal.font_family, "JetBrains Mono");
    assert_eq!(config.terminal.font_size, 14);
    assert_eq!(config.appearance.theme, "dark");
    assert!(config.appearance.window_decorations);
    assert!(config.keybindings.custom.is_empty());
    assert!(config.agents.cli_paths.is_empty());
    assert!(
        !config.checkpoints.restore_enabled,
        "restore_enabled should default to false"
    );

    // Cleanup
    let _ = std::fs::remove_file(&path);
}

#[test]
#[serial]
fn save_and_reload_roundtrip() {
    let path = temp_config_path();

    let mut config = KartixConfig::default();
    config.terminal.default_shell = Some("/bin/fish".to_string());
    config.terminal.font_size = 18;
    config.appearance.theme = "catppuccin".to_string();
    config
        .agents
        .cli_paths
        .insert("claude".to_string(), "/usr/local/bin/claude".to_string());
    config.agents.default_provider = "gemini_cli".to_string();
    config.agents.default_approval_mode = "review".to_string();
    config.checkpoints.restore_enabled = true;

    schema::save(&path, &config).expect("save should succeed");

    let reloaded = schema::load(&path).expect("reload should succeed");
    assert_eq!(
        reloaded.terminal.default_shell.as_deref(),
        Some("/bin/fish")
    );
    assert_eq!(reloaded.terminal.font_size, 18);
    assert_eq!(reloaded.appearance.theme, "catppuccin");
    assert_eq!(
        reloaded.agents.cli_paths.get("claude").map(|s| s.as_str()),
        Some("/usr/local/bin/claude")
    );
    assert_eq!(reloaded.agents.default_provider, "gemini_cli");
    assert_eq!(reloaded.agents.default_approval_mode, "review");
    assert!(reloaded.checkpoints.restore_enabled);

    let _ = std::fs::remove_file(&path);
}

#[test]
#[serial]
fn config_path_is_deterministic() {
    let p1 = schema::config_path();
    let p2 = schema::config_path();
    assert_eq!(p1, p2);
    // Should contain the app qualifier
    assert!(
        p1.to_string_lossy().contains("com.kartix.terminal"),
        "config path should contain app qualifier: {:?}",
        p1
    );
}

#[test]
#[serial]
fn invalid_toml_returns_error() {
    let path = temp_config_path();
    std::fs::write(&path, "this is not valid toml {{{{").unwrap();

    let result = schema::load(&path);
    assert!(result.is_err(), "loading invalid TOML should fail");

    let _ = std::fs::remove_file(&path);
}

#[test]
#[serial]
fn save_creates_parent_directories() {
    let path = std::env::temp_dir()
        .join("kartix_test_nested")
        .join("deep")
        .join("config.toml");

    // Ensure parent doesn't exist
    if path.parent().unwrap().exists() {
        std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap()).ok();
    }

    let config = KartixConfig::default();
    schema::save(&path, &config).expect("save should create parent dirs");
    assert!(path.exists());

    // Cleanup
    let _ = std::fs::remove_dir_all(std::env::temp_dir().join("kartix_test_nested"));
}

#[test]
#[serial]
fn load_migrates_old_config_versions_and_rewrites_file() {
    let path = temp_config_path();

    let mut config = KartixConfig {
        version: 0,
        ..KartixConfig::default()
    };
    config.agents.default_provider = "codex_cli".to_string();
    std::fs::write(
        &path,
        toml::to_string_pretty(&config).expect("old config should serialize"),
    )
    .expect("old config should write");

    let loaded = schema::load(&path).expect("load should migrate older configs");
    assert_eq!(loaded.version, 1);
    assert_eq!(loaded.agents.default_provider, "codex_cli");

    let saved = std::fs::read_to_string(&path).expect("migrated config should be rewritten");
    assert!(saved.contains("version = 1"));

    let _ = std::fs::remove_file(&path);
}
