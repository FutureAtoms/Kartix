// src-tauri/src/config/migration.rs
//
// Config schema migration support.
//
// Each time the `KartixConfig` schema changes in a backward-incompatible way
// the `CURRENT_VERSION` is bumped and a migration closure is added to the
// match arm inside `migrate()`.

use super::schema::{ConfigError, KartixConfig};

/// The latest config schema version.
pub const CURRENT_VERSION: u32 = 1;

/// Check the config version and apply any necessary migrations.
///
/// Returns `Ok(true)` if any migrations were applied, `Ok(false)` otherwise.
pub fn migrate(config: &mut KartixConfig) -> Result<bool, ConfigError> {
    if config.version >= CURRENT_VERSION {
        return Ok(false);
    }

    let mut migrated = false;

    // Future migrations go here, e.g.:
    // if config.version == 0 {
    //     // migrate from v0 -> v1
    //     config.version = 1;
    //     migrated = true;
    // }

    // If the version is still below current after known migrations,
    // bump it to current (best-effort for unknown old versions).
    if config.version < CURRENT_VERSION {
        config.version = CURRENT_VERSION;
        migrated = true;
    }

    Ok(migrated)
}

/// Check whether the config needs migration.
pub fn needs_migration(config: &KartixConfig) -> bool {
    config.version < CURRENT_VERSION
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::schema::KartixConfig;

    #[test]
    fn current_version_config_is_not_migrated() {
        let mut config = KartixConfig::default();
        assert_eq!(config.version, CURRENT_VERSION);
        let result = migrate(&mut config).unwrap();
        assert!(!result, "current-version config should not be migrated");
    }

    #[test]
    fn future_version_config_is_not_migrated() {
        let mut config = KartixConfig {
            version: CURRENT_VERSION + 10,
            ..KartixConfig::default()
        };
        let result = migrate(&mut config).unwrap();
        assert!(!result, "future-version config should not be migrated");
    }

    #[test]
    fn old_version_config_is_migrated_to_current() {
        let mut config = KartixConfig {
            version: 0,
            ..KartixConfig::default()
        };
        assert!(needs_migration(&config));
        let result = migrate(&mut config).unwrap();
        assert!(result, "old config should be migrated");
        assert_eq!(config.version, CURRENT_VERSION);
    }

    #[test]
    fn needs_migration_returns_false_for_current() {
        let config = KartixConfig::default();
        assert!(!needs_migration(&config));
    }

    #[test]
    fn migration_preserves_existing_values() {
        let mut config = KartixConfig {
            version: 0,
            ..KartixConfig::default()
        };
        config.terminal.font_size = 18;
        config.appearance.theme = "light".to_string();
        config.terminal.scrollback_lines = 5000;

        migrate(&mut config).unwrap();

        // Values should be preserved after migration
        assert_eq!(config.terminal.font_size, 18);
        assert_eq!(config.appearance.theme, "light");
        assert_eq!(config.terminal.scrollback_lines, 5000);
        assert_eq!(config.version, CURRENT_VERSION);
    }
}
