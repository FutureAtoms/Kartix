// src-tauri/src/transport/pty_bridge.rs
//
// Bridges PTY multiplexer output into Tauri events that the frontend
// consumes, with output chunking, backpressure, resize coalescing,
// and statistics.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter};

use super::shell_integration::{emit_shell_events, ShellIntegrationParser};
use crate::pty::PtyMultiplexer;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Maximum bytes per Tauri event payload (before base64 encoding).
const MAX_CHUNK_BYTES: usize = 64 * 1024;

/// Resize debounce window.
const RESIZE_DEBOUNCE_MS: u64 = 50;

/// Maximum time (ms) to accumulate PTY output before flushing the
/// coalescing buffer.  Keeps latency low while batching bursts.
const OUTPUT_COALESCE_MS: u64 = 4;

// ---------------------------------------------------------------------------
// Event payload
// ---------------------------------------------------------------------------

/// Payload emitted as `pty-output` events to the frontend.
#[derive(Debug, Clone, Serialize)]
pub struct PtyOutputEvent {
    pub session_id: String,
    /// Base64-encoded terminal data.
    pub data: String,
}

// ---------------------------------------------------------------------------
// Output statistics
// ---------------------------------------------------------------------------

/// Cumulative output statistics for monitoring.
#[derive(Debug)]
pub struct OutputStats {
    pub bytes_sent: AtomicU64,
    pub events_emitted: AtomicU64,
}

impl OutputStats {
    fn new() -> Self {
        Self {
            bytes_sent: AtomicU64::new(0),
            events_emitted: AtomicU64::new(0),
        }
    }

    /// Snapshot of current stats.
    pub fn snapshot(&self) -> (u64, u64) {
        (
            self.bytes_sent.load(Ordering::Relaxed),
            self.events_emitted.load(Ordering::Relaxed),
        )
    }
}

// ---------------------------------------------------------------------------
// ResizeCoalescer
// ---------------------------------------------------------------------------

/// Batches rapid resize requests and applies only the final value after a
/// debounce period of 50 ms.  Uses a condvar to sleep efficiently instead
/// of busy-polling with `thread::sleep(10ms)`.
type PendingResize = (u16, u16, Instant);
type PendingResizeMap = Arc<Mutex<HashMap<String, PendingResize>>>;

pub struct ResizeCoalescer {
    /// Pending resize per session: (cols, rows, when_requested).
    pending: PendingResizeMap,
    #[allow(dead_code)]
    multiplexer: Arc<PtyMultiplexer>,
    shutdown: Arc<AtomicBool>,
    /// Condvar used to wake the coalescer thread when a new resize is queued.
    notify: Arc<(std::sync::Mutex<()>, std::sync::Condvar)>,
    handle: Option<JoinHandle<()>>,
}

impl ResizeCoalescer {
    /// Create and start the resize coalescer background thread.
    pub fn new(multiplexer: Arc<PtyMultiplexer>) -> Self {
        let pending: PendingResizeMap = Arc::new(Mutex::new(HashMap::new()));
        let shutdown = Arc::new(AtomicBool::new(false));
        let notify = Arc::new((std::sync::Mutex::new(()), std::sync::Condvar::new()));

        let pending_clone = Arc::clone(&pending);
        let shutdown_clone = Arc::clone(&shutdown);
        let notify_clone = Arc::clone(&notify);
        let mux_clone = Arc::clone(&multiplexer);

        let handle = std::thread::Builder::new()
            .name("resize-coalescer".into())
            .spawn(move || {
                let debounce = Duration::from_millis(RESIZE_DEBOUNCE_MS);
                let (lock, cvar) = &*notify_clone;

                while !shutdown_clone.load(Ordering::Relaxed) {
                    // Wait until notified or until the debounce timeout elapses.
                    // This replaces the old `thread::sleep(10ms)` busy-poll loop.
                    {
                        let guard = lock.lock().unwrap();
                        let _ = cvar.wait_timeout(guard, debounce).unwrap();
                    }

                    let now = Instant::now();
                    let mut pending = pending_clone.lock();

                    // Collect entries whose debounce window has elapsed.
                    let ready: Vec<(String, u16, u16)> = pending
                        .iter()
                        .filter(|(_, (_, _, ts))| now.duration_since(*ts) >= debounce)
                        .map(|(id, (cols, rows, _))| (id.clone(), *cols, *rows))
                        .collect();

                    for (id, cols, rows) in ready {
                        pending.remove(&id);
                        if let Err(e) = mux_clone.resize_session(&id, cols, rows) {
                            tracing::warn!(
                                session_id = %id, cols, rows,
                                error = %e,
                                "coalesced resize failed"
                            );
                        }
                    }
                }
            })
            .expect("failed to spawn resize-coalescer thread");

        Self {
            pending,
            multiplexer,
            shutdown,
            notify,
            handle: Some(handle),
        }
    }

    /// Queue a resize request. Only the last request within the debounce
    /// window will be applied.
    pub fn request_resize(&self, session_id: &str, cols: u16, rows: u16) {
        self.pending
            .lock()
            .insert(session_id.to_string(), (cols, rows, Instant::now()));
        // Wake the coalescer thread so it can start the debounce timer.
        let (_, cvar) = &*self.notify;
        cvar.notify_one();
    }
}

impl Drop for ResizeCoalescer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        // Wake the thread so it can observe the shutdown flag.
        let (_, cvar) = &*self.notify;
        cvar.notify_one();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

// ---------------------------------------------------------------------------
// PtyBridge
// ---------------------------------------------------------------------------

/// Connects the `PtyMultiplexer` output stream to Tauri events.
pub struct PtyBridge {
    pub stats: Arc<OutputStats>,
    shutdown: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl PtyBridge {
    /// Create a no-op bridge for unit tests (no background thread, no events).
    #[cfg(test)]
    pub fn noop() -> Self {
        Self {
            stats: Arc::new(OutputStats::new()),
            shutdown: Arc::new(AtomicBool::new(false)),
            handle: None,
        }
    }

    /// Start the bridge. Spawns a background thread that reads from the
    /// multiplexer's output receiver and emits `pty-output-{session_id}`
    /// events (session-filtered).
    ///
    /// Output coalescing: incoming chunks are accumulated per-session for
    /// up to `OUTPUT_COALESCE_MS` before being base64-encoded and emitted
    /// as a single event.  This reduces IPC overhead during fast-scrolling
    /// output.
    ///
    /// The bounded channel in the multiplexer (capacity 1024) provides
    /// backpressure: when the channel is full, PTY reader threads will
    /// block on send, which slows down reading from the PTY — no data is
    /// dropped.
    pub fn start(app_handle: AppHandle, multiplexer: Arc<PtyMultiplexer>) -> Self {
        let stats = Arc::new(OutputStats::new());
        let shutdown = Arc::new(AtomicBool::new(false));

        let stats_clone = Arc::clone(&stats);
        let shutdown_clone = Arc::clone(&shutdown);
        let rx = multiplexer.subscribe();

        let handle = std::thread::Builder::new()
            .name("pty-bridge".into())
            .spawn(move || {
                // Per-session shell integration parsers (OSC 133 / OSC 7).
                let mut parsers: HashMap<String, ShellIntegrationParser> = HashMap::new();

                // Per-session coalescing buffers: session_id -> (accumulated bytes, first-arrival time).
                let mut coalesce_bufs: HashMap<String, (Vec<u8>, Instant)> = HashMap::new();
                let coalesce_window = Duration::from_millis(OUTPUT_COALESCE_MS);

                /// Flush the coalescing buffer for a single session,
                /// emitting a session-specific event.
                fn flush_session(
                    app_handle: &AppHandle,
                    stats: &OutputStats,
                    session_id: &str,
                    data: &[u8],
                ) {
                    let chunks: Vec<&[u8]> = if data.len() <= MAX_CHUNK_BYTES {
                        vec![data]
                    } else {
                        data.chunks(MAX_CHUNK_BYTES).collect()
                    };

                    let event_name = format!("pty-output-{}", session_id);
                    for chunk in chunks {
                        let encoded = BASE64.encode(chunk);
                        let event = PtyOutputEvent {
                            session_id: session_id.to_string(),
                            data: encoded,
                        };

                        if let Err(e) = app_handle.emit(&event_name, &event) {
                            tracing::warn!(
                                session_id = %session_id,
                                error = %e,
                                "failed to emit pty-output event"
                            );
                        }

                        stats
                            .bytes_sent
                            .fetch_add(chunk.len() as u64, Ordering::Relaxed);
                        stats.events_emitted.fetch_add(1, Ordering::Relaxed);
                    }
                }

                while !shutdown_clone.load(Ordering::Relaxed) {
                    // Compute the earliest deadline among buffered sessions.
                    let recv_timeout = coalesce_bufs
                        .values()
                        .map(|(_, first)| coalesce_window.saturating_sub(first.elapsed()))
                        .min()
                        .unwrap_or(Duration::from_millis(100));

                    match rx.recv_timeout(recv_timeout) {
                        Ok(output) => {
                            let data = &output.data;
                            let session_id = &output.session_id;

                            // Scan for shell integration sequences.
                            let parser = parsers.entry(session_id.clone()).or_default();
                            emit_shell_events(&app_handle, session_id, parser, data);

                            // Accumulate into per-session coalescing buffer.
                            let entry = coalesce_bufs
                                .entry(session_id.clone())
                                .or_insert_with(|| (Vec::new(), Instant::now()));
                            entry.0.extend_from_slice(data);
                        }
                        Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                            // No new data — fall through to flush expired buffers.
                        }
                        Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
                    }

                    // Flush any sessions whose coalesce window has expired.
                    let now = Instant::now();
                    let expired: Vec<String> = coalesce_bufs
                        .iter()
                        .filter(|(_, (_, first))| now.duration_since(*first) >= coalesce_window)
                        .map(|(id, _)| id.clone())
                        .collect();

                    for id in expired {
                        if let Some((buf, _)) = coalesce_bufs.remove(&id) {
                            if !buf.is_empty() {
                                flush_session(&app_handle, &stats_clone, &id, &buf);
                            }
                        }
                    }
                }

                // Flush any remaining data on shutdown.
                for (id, (buf, _)) in coalesce_bufs.drain() {
                    if !buf.is_empty() {
                        flush_session(&app_handle, &stats_clone, &id, &buf);
                    }
                }

                tracing::debug!("pty-bridge thread exiting");
            })
            .expect("failed to spawn pty-bridge thread");

        Self {
            stats,
            shutdown,
            handle: Some(handle),
        }
    }
}

impl Drop for PtyBridge {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
