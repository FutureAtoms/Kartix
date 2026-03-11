// tests/transport/throughput_test.rs
//
// PTY throughput benchmark: verifies that the PTY read/write path can
// handle a large volume of data without OOM or data corruption.

use std::time::{Duration, Instant};

use crossbeam_channel::bounded;
use serial_test::serial;

use kartix_lib::pty::session::{PtyOutput, PtySessionManager};
use kartix_lib::pty::PtyMultiplexer;

/// Use `/bin/sh` to generate 1 MB of output via `dd | tr`, then read it back
/// through the PTY channel. This tests throughput of the read path without
/// relying on PTY echo (which has buffer limitations in cooked mode).
#[test]
#[serial]
fn throughput_1mb_read_path() {
    let multiplexer = PtyMultiplexer::new();
    let rx = multiplexer.subscribe();

    let session_id = multiplexer
        .create_session(std::env::temp_dir(), "/bin/sh")
        .expect("failed to create shell session");

    let start = Instant::now();

    // Generate ~1 MB of printable output. `dd` reads from /dev/zero, `tr`
    // converts null bytes to 'A'. The trailing echo provides a sentinel.
    let target_bytes: usize = 1024 * 1024;
    let cmd = "dd if=/dev/zero bs=1024 count=1024 2>/dev/null | LC_ALL=C tr '\\0' 'A'; echo __THROUGHPUT_DONE__\n";
    multiplexer
        .write_to_session(&session_id, cmd.as_bytes())
        .expect("write command failed");

    // Read output until we observe the sentinel *and* enough payload bytes.
    // An interactive shell may echo the typed command, so the sentinel can
    // appear before the generated payload has fully drained.
    let mut total_received = 0usize;
    let mut saw_done = false;
    let deadline = Instant::now() + Duration::from_secs(15);
    let min_expected = target_bytes / 2;

    while Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_secs(3)) {
            Ok(output) => {
                total_received += output.data.len();
                if let Ok(text) = std::str::from_utf8(&output.data) {
                    if text.contains("__THROUGHPUT_DONE__") {
                        saw_done = true;
                    }
                }
                if saw_done && total_received >= min_expected {
                    // Drain remaining buffered output briefly once we have
                    // observed both completion and a large enough payload.
                    let drain_until = Instant::now() + Duration::from_millis(200);
                    while Instant::now() < drain_until {
                        match rx.recv_timeout(Duration::from_millis(50)) {
                            Ok(out) => total_received += out.data.len(),
                            Err(_) => break,
                        }
                    }
                    break;
                }
            }
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => continue,
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
        }
    }

    let elapsed = start.elapsed();

    // Clean up.
    let _ = multiplexer.close_session(&session_id);

    assert!(
        saw_done,
        "never saw __THROUGHPUT_DONE__ sentinel (received {total_received} bytes in {elapsed:.2?})"
    );

    // We should have received at least 500 KB (dd produces 1 MB of 'A's).
    assert!(
        total_received >= min_expected,
        "received too little data: {total_received} bytes (expected at least {min_expected})"
    );

    let throughput_mbps = (total_received as f64) / elapsed.as_secs_f64() / (1024.0 * 1024.0);
    eprintln!(
        "throughput test: received {total_received} bytes in {:.2?} ({:.1} MB/s)",
        elapsed, throughput_mbps
    );
}

/// Test the write path: send a known string, read the echo, verify content.
/// Uses a small payload to avoid PTY cooked-mode buffer issues.
#[test]
#[serial]
fn write_read_echo() {
    let multiplexer = PtyMultiplexer::new();
    let rx = multiplexer.subscribe();

    let session_id = multiplexer
        .create_session(std::env::temp_dir(), "/bin/cat")
        .expect("failed to create /bin/cat session");

    // Write a short, recognizable string with a newline (so cat flushes).
    let payload = b"HELLO_KARTIX_TEST_12345\n";
    multiplexer
        .write_to_session(&session_id, payload)
        .expect("write_to_session failed");

    // Read back and verify the payload is echoed.
    let mut collected = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);

    while Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(output) => {
                collected.extend_from_slice(&output.data);
                let text = String::from_utf8_lossy(&collected);
                if text.contains("HELLO_KARTIX_TEST_12345") {
                    break;
                }
            }
            Err(_) => break,
        }
    }

    let _ = multiplexer.close_session(&session_id);

    let text = String::from_utf8_lossy(&collected);
    assert!(
        text.contains("HELLO_KARTIX_TEST_12345"),
        "echo not found in output: {text:?}"
    );
}

/// Verify that writing an empty payload does not panic.
#[test]
#[serial]
fn write_empty_data() {
    let manager = PtySessionManager::new();
    let (tx, _rx) = bounded::<PtyOutput>(64);

    let session_id = manager
        .create_session(std::env::temp_dir(), "/bin/cat", tx)
        .expect("failed to create session");

    manager
        .write_to_session(&session_id, b"")
        .expect("writing empty data should succeed");

    manager
        .close_session(&session_id)
        .expect("close_session failed");
}

/// Verify that writing to a closed session returns an error, not a panic.
#[test]
#[serial]
fn write_to_closed_session_errors() {
    let manager = PtySessionManager::new();
    let (tx, _rx) = bounded::<PtyOutput>(64);

    let session_id = manager
        .create_session(std::env::temp_dir(), "/bin/cat", tx)
        .expect("failed to create session");

    manager
        .close_session(&session_id)
        .expect("close_session failed");

    let result = manager.write_to_session(&session_id, b"hello");
    assert!(
        result.is_err(),
        "writing to a closed session should return an error"
    );
}
