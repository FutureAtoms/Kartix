// tests/e2e/recovery_test.rs
//
// End-to-end tests for crash state persistence:
// - Atomic save (temp + rename)
// - Load and cleanup
// - Roundtrip fidelity
// - Missing file returns None

use kartix_lib::logging::recovery::{self, CrashState, TabLayout};
use serial_test::serial;
use std::collections::HashMap;

fn make_crash_state() -> CrashState {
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
                split_layout: Some(r#"{"type":"horizontal","ratio":0.5}"#.to_string()),
                is_active: false,
            },
        ],
        working_dirs: {
            let mut m = HashMap::new();
            m.insert("tab-1".to_string(), "/Users/test/project".to_string());
            m.insert("tab-2".to_string(), "/tmp".to_string());
            m
        },
        active_pane_session_id: Some("tab-1".to_string()),
        scrollback_by_session: {
            let mut m = HashMap::new();
            m.insert(
                "tab-1".to_string(),
                "$ pwd\n/Users/test/project".to_string(),
            );
            m
        },
        timestamp: "2026-03-09T12:00:00Z".to_string(),
    }
}

#[test]
#[serial]
fn save_and_load_roundtrip() {
    let state = make_crash_state();

    // Save
    recovery::save_crash_state(&state).expect("save should succeed");

    // Load (also deletes the file)
    let loaded = recovery::load_crash_state()
        .expect("load should succeed")
        .expect("crash state should be present");

    assert_eq!(loaded.tab_layouts.len(), 2);
    assert_eq!(loaded.tab_layouts[0].tab_id, "tab-1");
    assert_eq!(loaded.tab_layouts[1].tab_id, "tab-2");
    assert_eq!(
        loaded.working_dirs.get("tab-1").unwrap(),
        "/Users/test/project"
    );
    assert_eq!(loaded.active_pane_session_id.as_deref(), Some("tab-1"));
    assert_eq!(
        loaded
            .scrollback_by_session
            .get("tab-1")
            .map(String::as_str),
        Some("$ pwd\n/Users/test/project")
    );
    assert_eq!(loaded.timestamp, "2026-03-09T12:00:00Z");

    // Second load should return None (file was cleaned up)
    let second = recovery::load_crash_state().expect("second load should succeed");
    assert!(
        second.is_none(),
        "crash state should be cleaned up after first load"
    );
}

#[test]
#[serial]
fn load_returns_none_when_no_crash() {
    // Ensure no leftover crash state
    let _ = recovery::load_crash_state();

    let result = recovery::load_crash_state().expect("load should succeed");
    assert!(result.is_none());
}

#[test]
#[serial]
fn atomic_write_leaves_no_tmp_file() {
    let state = make_crash_state();
    recovery::save_crash_state(&state).expect("save should succeed");

    // The .json.tmp file should not exist after a successful save
    let base = dirs::data_dir().unwrap_or_else(|| std::path::PathBuf::from("."));
    let tmp_path = base
        .join("com.kartix.terminal")
        .join("crash_state.json.tmp");
    assert!(
        !tmp_path.exists(),
        "temp file should not exist after successful atomic write"
    );

    // Cleanup
    let _ = recovery::load_crash_state();
}
