// src-tauri/src/logging/recovery.rs
//
// Crash state persistence for session recovery.
//
// On each meaningful state change the app writes a `CrashState` snapshot to
// disk.  On next launch the file is read back and, if present, used to
// restore the previous tab layout.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use thiserror::Error;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum RecoveryError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

pub type RecoveryResult<T> = Result<T, RecoveryError>;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Layout description for a single tab, used for crash recovery.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TabLayout {
    /// Tab identifier.
    pub tab_id: String,
    /// Human-readable tab title.
    #[serde(default)]
    pub title: Option<String>,
    /// Positional index of the tab.
    pub position: u32,
    /// Split layout descriptor (JSON string describing the pane tree).
    pub split_layout: Option<String>,
    /// Whether this tab was active when the snapshot was taken.
    #[serde(default)]
    pub is_active: bool,
}

/// Snapshot of application state written periodically for crash recovery.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrashState {
    /// Layout of each open tab.
    pub tab_layouts: Vec<TabLayout>,
    /// Working directory per tab id.
    pub working_dirs: std::collections::HashMap<String, String>,
    /// Active pane session id within the active tab, when known.
    #[serde(default)]
    pub active_pane_session_id: Option<String>,
    /// Best-effort scrollback snapshot keyed by session id.
    #[serde(default)]
    pub scrollback_by_session: std::collections::HashMap<String, String>,
    /// ISO-8601 timestamp of when this snapshot was taken.
    pub timestamp: String,
}

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const APP_QUALIFIER: &str = "com.kartix.terminal";
const CRASH_STATE_FILENAME: &str = "crash_state.json";

/// Returns the path to the crash-state file.
fn crash_state_path() -> PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join(APP_QUALIFIER).join(CRASH_STATE_FILENAME)
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Persist the current `CrashState` to disk (atomic write via temp file).
pub fn save_crash_state(state: &CrashState) -> RecoveryResult<()> {
    let path = crash_state_path();

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let json = serde_json::to_string_pretty(state)?;
    let tmp_path = path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json)?;
    std::fs::rename(&tmp_path, &path)?;

    tracing::debug!(path = %path.display(), "crash state saved");
    Ok(())
}

/// Load a previously saved `CrashState`, if one exists.
///
/// Returns `Ok(None)` when no crash-state file is present (clean shutdown).
pub fn load_crash_state() -> RecoveryResult<Option<CrashState>> {
    let path = crash_state_path();

    if !path.exists() {
        return Ok(None);
    }

    let contents = std::fs::read_to_string(&path)?;
    let state: CrashState = serde_json::from_str(&contents)?;

    tracing::info!(path = %path.display(), "crash state loaded for recovery");

    // Remove the file so a *subsequent* clean exit won't trigger recovery.
    let _ = std::fs::remove_file(&path);

    Ok(Some(state))
}

/// Clear any existing crash state (called on clean shutdown).
pub fn clear_crash_state() -> RecoveryResult<()> {
    let path = crash_state_path();
    if path.exists() {
        std::fs::remove_file(&path)?;
        tracing::debug!(path = %path.display(), "crash state cleared on clean shutdown");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Testable versions that accept an explicit path
// ---------------------------------------------------------------------------

/// Save crash state to an explicit path (for testing).
pub fn save_crash_state_to(path: &std::path::Path, state: &CrashState) -> RecoveryResult<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(state)?;
    let tmp_path = path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json)?;
    std::fs::rename(&tmp_path, path)?;
    Ok(())
}

/// Load crash state from an explicit path (for testing).
pub fn load_crash_state_from(path: &std::path::Path) -> RecoveryResult<Option<CrashState>> {
    if !path.exists() {
        return Ok(None);
    }
    let contents = std::fs::read_to_string(path)?;
    let state: CrashState = serde_json::from_str(&contents)?;
    let _ = std::fs::remove_file(path);
    Ok(Some(state))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static TEST_COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn unique_test_dir(name: &str) -> std::path::PathBuf {
        let id = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!("kartix_{name}_{id}"))
    }

    fn make_test_crash_state() -> CrashState {
        CrashState {
            tab_layouts: vec![
                TabLayout {
                    tab_id: "tab-1".to_string(),
                    title: Some("Terminal 1".to_string()),
                    position: 0,
                    split_layout: None,
                    is_active: true,
                },
                TabLayout {
                    tab_id: "tab-2".to_string(),
                    title: Some("Terminal 2".to_string()),
                    position: 1,
                    split_layout: Some(r#"{"type":"horizontal"}"#.to_string()),
                    is_active: false,
                },
            ],
            working_dirs: {
                let mut m = HashMap::new();
                m.insert("tab-1".to_string(), "/home/user".to_string());
                m.insert("tab-2".to_string(), "/tmp".to_string());
                m
            },
            active_pane_session_id: Some("tab-1".to_string()),
            scrollback_by_session: {
                let mut m = HashMap::new();
                m.insert("tab-1".to_string(), "$ pwd\n/home/user".to_string());
                m
            },
            timestamp: "2026-03-09T12:00:00Z".to_string(),
        }
    }

    #[test]
    fn crash_state_round_trip_serialization() {
        let state = make_test_crash_state();
        let json = serde_json::to_string(&state).expect("serialize");
        let parsed: CrashState = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(parsed.tab_layouts.len(), 2);
        assert_eq!(parsed.tab_layouts[0].title.as_deref(), Some("Terminal 1"));
        assert!(parsed.tab_layouts[0].is_active);
        assert_eq!(parsed.working_dirs.len(), 2);
        assert_eq!(parsed.active_pane_session_id.as_deref(), Some("tab-1"));
        assert_eq!(
            parsed
                .scrollback_by_session
                .get("tab-1")
                .map(String::as_str),
            Some("$ pwd\n/home/user")
        );
        assert_eq!(parsed.timestamp, "2026-03-09T12:00:00Z");
    }

    #[test]
    fn save_and_load_crash_state() {
        let dir = unique_test_dir("test_recovery");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("test_crash_state.json");

        let state = make_test_crash_state();
        save_crash_state_to(&path, &state).expect("save should succeed");

        // Verify file exists
        assert!(path.exists(), "crash state file should exist after save");

        let loaded = load_crash_state_from(&path).expect("load should succeed");
        assert!(loaded.is_some(), "should have loaded crash state");
        let loaded = loaded.unwrap();
        assert_eq!(loaded.tab_layouts.len(), 2);
        assert_eq!(loaded.tab_layouts[0].tab_id, "tab-1");
        assert_eq!(loaded.tab_layouts[0].title.as_deref(), Some("Terminal 1"));
        assert!(loaded.tab_layouts[0].is_active);
        assert_eq!(loaded.tab_layouts[1].tab_id, "tab-2");
        assert_eq!(
            loaded.tab_layouts[1].split_layout.as_deref(),
            Some(r#"{"type":"horizontal"}"#)
        );
        assert_eq!(loaded.working_dirs.get("tab-1").unwrap(), "/home/user");

        // File should be removed after loading
        assert!(
            !path.exists(),
            "crash state file should be removed after load"
        );

        // Cleanup
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_nonexistent_crash_state_returns_none() {
        let path = std::env::temp_dir().join("kartix_test_recovery_none.json");
        let _ = std::fs::remove_file(&path); // ensure it does not exist

        let loaded = load_crash_state_from(&path).expect("load should succeed");
        assert!(loaded.is_none());
    }

    #[test]
    fn load_malformed_crash_state_returns_error() {
        let dir = unique_test_dir("test_recovery_bad");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bad_crash_state.json");

        std::fs::write(&path, "not valid json {{{").unwrap();

        let result = load_crash_state_from(&path);
        assert!(result.is_err(), "malformed JSON should produce an error");

        // Cleanup
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_does_not_leave_temp_file_on_success() {
        let dir = unique_test_dir("test_recovery_atomic");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("atomic_test.json");
        let tmp_path = path.with_extension("json.tmp");

        let state = make_test_crash_state();
        save_crash_state_to(&path, &state).expect("save should succeed");

        // The .tmp file should not remain
        assert!(!tmp_path.exists(), "temporary file should not remain");
        assert!(path.exists(), "final file should exist");

        // Cleanup
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_crash_state() {
        let state = CrashState {
            tab_layouts: vec![],
            working_dirs: HashMap::new(),
            active_pane_session_id: None,
            scrollback_by_session: HashMap::new(),
            timestamp: "2026-01-01T00:00:00Z".to_string(),
        };

        let dir = unique_test_dir("test_recovery_empty");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("empty_crash.json");

        save_crash_state_to(&path, &state).expect("save should succeed");
        let loaded = load_crash_state_from(&path)
            .expect("load should succeed")
            .expect("should have state");

        assert!(loaded.tab_layouts.is_empty());
        assert!(loaded.working_dirs.is_empty());
        assert!(loaded.scrollback_by_session.is_empty());

        // Cleanup
        let _ = std::fs::remove_dir_all(&dir);
    }
}
