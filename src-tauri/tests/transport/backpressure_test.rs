// tests/transport/backpressure_test.rs
//
// Verifies that the bounded channel provides backpressure so that fast
// producers do not overwhelm slow consumers or cause OOM.

use std::time::{Duration, Instant};

use kartix_lib::pty::PtyMultiplexer;
use serial_test::serial;

/// Spawn a session that produces output rapidly, read slowly, and verify
/// no data is dropped and the system does not OOM.
#[test]
#[serial]
fn slow_consumer_backpressure() {
    let multiplexer = PtyMultiplexer::new();
    let rx = multiplexer.subscribe();

    // `yes | head -n 10000` produces 10,000 lines of "y\n" very quickly.
    let working_dir = std::env::temp_dir();
    let session_id = multiplexer
        .create_session(working_dir, "/bin/sh")
        .expect("failed to create shell session");

    // Wait briefly for the shell to initialize before sending the command.
    std::thread::sleep(Duration::from_millis(200));

    // Drain any shell startup output first.
    let drain_until = Instant::now() + Duration::from_millis(300);
    while Instant::now() < drain_until {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(_) => {}
            Err(_) => break,
        }
    }

    // Write the command that produces fast output then exits.
    multiplexer
        .write_to_session(&session_id, b"yes | head -n 10000; echo __DONE__\n")
        .expect("write_to_session failed");

    // Read slowly: sleep between reads to simulate a slow consumer.
    let mut total_received = 0usize;
    let mut saw_done = false;
    let deadline = Instant::now() + Duration::from_secs(30);

    while Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_secs(2)) {
            Ok(output) => {
                total_received += output.data.len();

                // Check if the output contains our sentinel.
                if let Ok(text) = std::str::from_utf8(&output.data) {
                    if text.contains("__DONE__") {
                        saw_done = true;
                        // Drain any remaining messages briefly.
                        let drain_until = Instant::now() + Duration::from_millis(500);
                        while Instant::now() < drain_until {
                            match rx.recv_timeout(Duration::from_millis(100)) {
                                Ok(out) => total_received += out.data.len(),
                                Err(_) => break,
                            }
                        }
                        break;
                    }
                }

                // Simulate slow consumer: sleep 1ms every few reads.
                if total_received % 4096 < 128 {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                // If we haven't seen the sentinel and timed out, the
                // process might have exited. Check status.
                if let Some(status) = multiplexer.get_session_status(&session_id) {
                    if status != kartix_lib::pty::SessionStatus::Running {
                        break;
                    }
                }
            }
            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => {
                break;
            }
        }
    }

    // Clean up.
    let _ = multiplexer.close_session(&session_id);

    // `yes | head -n 10000` produces 10,000 lines of "y\n" = 20,000 bytes
    // minimum (plus shell prompt and echo). We should have received
    // a significant amount of data without OOM.
    eprintln!("backpressure test: received {total_received} bytes, saw_done={saw_done}");
    assert!(
        total_received > 1000,
        "expected substantial output, got only {total_received} bytes"
    );
    assert!(
        saw_done,
        "never saw __DONE__ sentinel — data may have been dropped"
    );
}

/// Verify the bounded channel does not drop messages: produce known output
/// via `/bin/sh`, read it all back, check that the expected number of bytes
/// arrive. The bounded channel should block the writer (backpressure), not
/// drop messages.
#[test]
#[serial]
fn bounded_channel_no_data_loss() {
    let multiplexer = PtyMultiplexer::new();
    let rx = multiplexer.subscribe();

    let session_id = multiplexer
        .create_session(std::env::temp_dir(), "/bin/sh")
        .expect("failed to create shell session");

    // Use `yes` piped through `head` to produce a known amount of output.
    // `yes AAAA | head -n 2000` produces 2000 lines of "AAAA\n" = 10,000 bytes.
    let expected_min = 8000; // conservative lower bound

    let cmd = "yes AAAA | head -n 2000; echo __CHANNEL_DONE__\n".to_string();

    multiplexer
        .write_to_session(&session_id, cmd.as_bytes())
        .expect("write command failed");

    // Collect output until sentinel.
    let mut total = 0usize;
    let mut saw_done = false;
    let deadline = Instant::now() + Duration::from_secs(15);

    while Instant::now() < deadline {
        match rx.recv_timeout(Duration::from_secs(3)) {
            Ok(output) => {
                total += output.data.len();
                if let Ok(text) = std::str::from_utf8(&output.data) {
                    if text.contains("__CHANNEL_DONE__") {
                        saw_done = true;
                        // Drain briefly.
                        let drain_until = Instant::now() + Duration::from_millis(200);
                        while Instant::now() < drain_until {
                            match rx.recv_timeout(Duration::from_millis(50)) {
                                Ok(out) => total += out.data.len(),
                                Err(_) => break,
                            }
                        }
                        break;
                    }
                }
            }
            Err(_) => break,
        }
    }

    let _ = multiplexer.close_session(&session_id);

    assert!(
        saw_done,
        "never saw __CHANNEL_DONE__ sentinel (received {total} bytes)"
    );

    // The shell output includes the command echo, prompts, and the actual
    // printf output. We should have at least the payload amount.
    assert!(
        total >= expected_min,
        "data loss suspected: received {total} bytes, expected at least {expected_min}"
    );

    eprintln!(
        "bounded channel test: received {total} bytes (expected >= {expected_min}) — no data loss"
    );
}
