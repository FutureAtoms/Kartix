// tests/transport/paste_test.rs
//
// MILESTONE 0: 100KB paste without hang.

use std::sync::Arc;
use std::time::{Duration, Instant};

use kartix_lib::pty::PtyMultiplexer;
use kartix_lib::transport::paste::PasteHandler;
use serial_test::serial;

fn create_test_session() -> (Arc<PtyMultiplexer>, String) {
    let mux = Arc::new(PtyMultiplexer::new());
    let home = dirs::home_dir().unwrap_or_else(|| std::path::PathBuf::from("/tmp"));
    let session_id = mux
        // Use `cat` instead of an interactive shell so large pastes are read
        // continuously instead of blocking behind canonical line buffering.
        .create_session(home, "/bin/cat")
        .expect("failed to create session");
    (mux, session_id)
}

#[test]
#[serial]
fn small_paste_completes_quickly() {
    let (mux, session_id) = create_test_session();
    let handler = PasteHandler::new(Arc::clone(&mux));

    let data = "echo hello\n".to_string();
    let start = Instant::now();
    handler
        .handle_paste(&session_id, data)
        .expect("small paste failed");
    let elapsed = start.elapsed();

    assert!(
        elapsed < Duration::from_secs(2),
        "small paste took too long: {elapsed:?}"
    );

    mux.close_session(&session_id).ok();
}

#[test]
#[serial]
fn large_paste_4kb_chunked_without_hang() {
    let (mux, session_id) = create_test_session();
    let handler = PasteHandler::new(Arc::clone(&mux));

    // 10KB paste — should be chunked but not require confirmation
    let data = "A".repeat(10 * 1024);
    let start = Instant::now();
    handler
        .handle_paste(&session_id, data)
        .expect("10KB paste failed");
    let elapsed = start.elapsed();

    // With 4KB chunks and 1ms delays, 10KB = 3 chunks = ~2ms + overhead
    assert!(
        elapsed < Duration::from_secs(5),
        "10KB paste took too long: {elapsed:?}"
    );

    mux.close_session(&session_id).ok();
}

#[test]
#[serial]
fn paste_100kb_requires_confirmation() {
    let (mux, session_id) = create_test_session();
    let handler = PasteHandler::new(Arc::clone(&mux));

    // 100KB+ paste should require confirmation
    let data = "B".repeat(101 * 1024);
    let result = handler.handle_paste(&session_id, data.clone());

    match result {
        Err(kartix_lib::transport::paste::PasteError::ConfirmRequired { size }) => {
            assert_eq!(size, 101 * 1024);
        }
        Ok(()) => panic!("expected ConfirmRequired, got Ok"),
        Err(e) => panic!("expected ConfirmRequired, got {e}"),
    }

    // After confirmation, it should work without hanging
    let start = Instant::now();
    handler
        .handle_paste_confirmed(&session_id, data)
        .expect("confirmed 100KB paste failed");
    let elapsed = start.elapsed();

    // 100KB with 4KB chunks and 1ms delays = ~26 chunks = ~26ms + overhead
    assert!(
        elapsed < Duration::from_secs(10),
        "100KB confirmed paste took too long: {elapsed:?}"
    );

    mux.close_session(&session_id).ok();
}

#[test]
#[serial]
fn paste_to_nonexistent_session_errors() {
    let mux = Arc::new(PtyMultiplexer::new());
    let handler = PasteHandler::new(mux);

    let result = handler.handle_paste("nonexistent", "test".to_string());
    assert!(result.is_err());
}
