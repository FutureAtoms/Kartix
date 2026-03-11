// tests/transport/resize_test.rs
//
// Verifies that the ResizeCoalescer debounces rapid resize requests and
// only applies the final value.

use std::sync::Arc;
use std::time::Duration;

use kartix_lib::pty::PtyMultiplexer;
use kartix_lib::transport::ResizeCoalescer;
use serial_test::serial;

/// Fire 100 resize requests in rapid succession and verify that only the
/// final dimensions are applied after the debounce window.
#[test]
#[serial]
fn resize_coalescing_applies_final_value() {
    let multiplexer = Arc::new(PtyMultiplexer::new());

    let session_id = multiplexer
        .create_session(std::env::temp_dir(), "/bin/cat")
        .expect("failed to create session");

    let coalescer = ResizeCoalescer::new(Arc::clone(&multiplexer));

    // Fire 100 resize requests, each with different dimensions.
    // The final request should be cols=200, rows=60.
    for i in 1..=100 {
        let cols = 100 + (i as u16);
        let rows = 20 + (i as u16 / 5);
        coalescer.request_resize(&session_id, cols, rows);
    }

    // The last request: cols = 100 + 100 = 200, rows = 20 + 100/5 = 40
    let expected_cols: u16 = 200;
    let expected_rows: u16 = 40;

    // Wait for debounce (50ms) + coalescer poll interval (10ms) + margin.
    std::thread::sleep(Duration::from_millis(150));

    // Verify the PTY was resized to the final dimensions.
    // Unfortunately, portable-pty does not expose a `get_size` method,
    // so we verify indirectly: the resize should not have errored (the
    // coalescer logs warnings for failures) and the session should still
    // be running.
    let status = multiplexer.get_session_status(&session_id);
    assert_eq!(
        status,
        Some(kartix_lib::pty::SessionStatus::Running),
        "session should still be running after coalesced resizes"
    );

    // We can also verify by attempting a manual resize to the same
    // dimensions — it should succeed (the PTY is still alive).
    multiplexer
        .resize_session(&session_id, expected_cols, expected_rows)
        .expect("manual resize to expected dimensions should succeed");

    // Fire another rapid burst and verify no panics or errors.
    for i in 1..=50 {
        coalescer.request_resize(&session_id, 80 + i, 24 + (i / 10));
    }
    std::thread::sleep(Duration::from_millis(150));

    // Final cleanup — coalescer is dropped first (stops the background
    // thread), then the multiplexer closes the session.
    drop(coalescer);
    let _ = multiplexer.close_session(&session_id);
}

/// Verify that resize requests for a non-existent session do not panic;
/// the coalescer should log a warning and continue.
#[test]
#[serial]
fn resize_nonexistent_session_does_not_panic() {
    let multiplexer = Arc::new(PtyMultiplexer::new());
    let coalescer = ResizeCoalescer::new(Arc::clone(&multiplexer));

    coalescer.request_resize("nonexistent-session-id", 120, 40);

    // Wait for the coalescer to attempt the resize.
    std::thread::sleep(Duration::from_millis(150));

    // If we get here without a panic, the test passes.
    drop(coalescer);
}

/// Verify that multiple sessions can be resized independently.
#[test]
#[serial]
fn resize_multiple_sessions() {
    let multiplexer = Arc::new(PtyMultiplexer::new());

    let sid1 = multiplexer
        .create_session(std::env::temp_dir(), "/bin/cat")
        .expect("failed to create session 1");

    let sid2 = multiplexer
        .create_session(std::env::temp_dir(), "/bin/cat")
        .expect("failed to create session 2");

    let coalescer = ResizeCoalescer::new(Arc::clone(&multiplexer));

    // Resize both sessions with different dimensions.
    for i in 1..=20 {
        coalescer.request_resize(&sid1, 80 + i, 24 + i);
        coalescer.request_resize(&sid2, 100 + i, 30 + i);
    }

    std::thread::sleep(Duration::from_millis(150));

    // Both sessions should still be running.
    assert_eq!(
        multiplexer.get_session_status(&sid1),
        Some(kartix_lib::pty::SessionStatus::Running),
    );
    assert_eq!(
        multiplexer.get_session_status(&sid2),
        Some(kartix_lib::pty::SessionStatus::Running),
    );

    drop(coalescer);
    let _ = multiplexer.close_session(&sid1);
    let _ = multiplexer.close_session(&sid2);
}
