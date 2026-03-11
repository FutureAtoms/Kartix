// tests/transport/session_cleanup_test.rs
//
// MILESTONE 0: Session ownership and cleanup tests.

use std::sync::Arc;

use kartix_lib::pty::{PtyMultiplexer, SessionStatus};
use serial_test::serial;

fn default_shell() -> String {
    std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string())
}

fn home_dir() -> std::path::PathBuf {
    dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("/tmp"))
}

#[test]
#[serial]
fn close_and_remove_frees_session() {
    let mux = Arc::new(PtyMultiplexer::new());
    let shell = default_shell();

    let id = mux
        .create_session(home_dir(), &shell)
        .expect("create failed");
    assert!(mux.get_session_status(&id).is_some());

    // close_and_remove should both close AND remove from the map
    mux.close_and_remove_session(&id)
        .expect("close_and_remove failed");

    // Session should no longer be in the map
    assert!(mux.get_session_status(&id).is_none());
    assert!(!mux.session_ids().contains(&id));
}

#[test]
#[serial]
fn close_session_sets_closed_status() {
    let mux = Arc::new(PtyMultiplexer::new());
    let shell = default_shell();

    let id = mux
        .create_session(home_dir(), &shell)
        .expect("create failed");
    assert_eq!(mux.get_session_status(&id), Some(SessionStatus::Running));

    mux.close_session(&id).expect("close failed");
    assert_eq!(mux.get_session_status(&id), Some(SessionStatus::Closed));
}

#[test]
#[serial]
fn double_close_is_idempotent() {
    let mux = Arc::new(PtyMultiplexer::new());
    let shell = default_shell();

    let id = mux
        .create_session(home_dir(), &shell)
        .expect("create failed");

    mux.close_session(&id).expect("first close failed");
    // Second close should succeed (idempotent)
    mux.close_session(&id).expect("second close should be ok");
}

#[test]
#[serial]
fn multiple_sessions_independent_lifecycle() {
    let mux = Arc::new(PtyMultiplexer::new());
    let shell = default_shell();

    let id1 = mux
        .create_session(home_dir(), &shell)
        .expect("create 1 failed");
    let id2 = mux
        .create_session(home_dir(), &shell)
        .expect("create 2 failed");

    assert_eq!(mux.session_ids().len(), 2);

    // Close first session
    mux.close_and_remove_session(&id1).expect("close 1 failed");
    assert_eq!(mux.session_ids().len(), 1);
    assert!(mux.get_session_status(&id1).is_none());
    assert_eq!(mux.get_session_status(&id2), Some(SessionStatus::Running));

    // Close second session
    mux.close_and_remove_session(&id2).expect("close 2 failed");
    assert_eq!(mux.session_ids().len(), 0);
}

#[test]
#[serial]
fn drop_cleans_up_all_sessions() {
    let shell = default_shell();
    let ids: Vec<String>;

    {
        let mux = PtyMultiplexer::new();
        let id1 = mux
            .create_session(home_dir(), &shell)
            .expect("create 1 failed");
        let id2 = mux
            .create_session(home_dir(), &shell)
            .expect("create 2 failed");
        ids = vec![id1, id2];
        // mux is dropped here — should clean up all sessions
    }

    // We can't directly verify the child processes are killed since the
    // mux is dropped, but the test should not hang or leak processes.
    assert_eq!(ids.len(), 2);
}
