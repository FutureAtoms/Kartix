// src-tauri/src/pty/multiplexer.rs
//
// Multiplexes output from many PTY sessions into a single stream that
// consumers can subscribe to.

use std::sync::Arc;

use crossbeam_channel::{bounded, Receiver, Sender};

use crate::platform::{self, PtyBackend, SpawnRequest};

use super::session::{PtyOutput, PtySessionManager, SessionResult, SessionStatus};

/// Default capacity for the bounded output channel.
const OUTPUT_CHANNEL_CAPACITY: usize = 1024;

/// Wraps a `PtySessionManager` and provides a unified output channel that
/// aggregates data from all sessions.
pub struct PtyMultiplexer {
    manager: PtySessionManager,
    /// The sending side — passed into each new session's reader thread.
    output_tx: Sender<PtyOutput>,
    /// The receiving side — handed out to subscribers.
    output_rx: Receiver<PtyOutput>,
}

impl PtyMultiplexer {
    /// Create a new multiplexer.
    pub fn new() -> Self {
        Self::new_with_backend(Arc::from(platform::create_platform().pty))
    }

    /// Create a new multiplexer using an explicit PTY backend.
    pub fn new_with_backend(backend: Arc<dyn PtyBackend>) -> Self {
        let (tx, rx) = bounded(OUTPUT_CHANNEL_CAPACITY);
        Self {
            manager: PtySessionManager::new_with_backend(backend),
            output_tx: tx,
            output_rx: rx,
        }
    }

    /// Create a new PTY session. Returns the session ID.
    pub fn create_session(
        &self,
        working_dir: std::path::PathBuf,
        shell: &str,
    ) -> SessionResult<String> {
        self.manager
            .create_session(working_dir, shell, self.output_tx.clone())
    }

    pub fn create_session_with_request(
        &self,
        request: SpawnRequest,
        display_shell: &str,
    ) -> SessionResult<String> {
        self.manager
            .create_session_with_request(request, display_shell, self.output_tx.clone())
    }

    /// Write data to a specific session.
    pub fn write_to_session(&self, id: &str, data: &[u8]) -> SessionResult<()> {
        self.manager.write_to_session(id, data)
    }

    /// Resize a specific session.
    pub fn resize_session(&self, id: &str, cols: u16, rows: u16) -> SessionResult<()> {
        self.manager.resize_session(id, cols, rows)
    }

    /// Close a specific session.
    pub fn close_session(&self, id: &str) -> SessionResult<()> {
        self.manager.close_session(id)
    }

    /// Close a session and remove it from the map, freeing resources.
    pub fn close_and_remove_session(&self, id: &str) -> SessionResult<()> {
        self.manager.close_and_remove_session(id)
    }

    /// Get the status of a session.
    pub fn get_session_status(&self, id: &str) -> Option<SessionStatus> {
        self.manager.get_session_status(id)
    }

    /// Return all active session IDs.
    pub fn session_ids(&self) -> Vec<String> {
        self.manager.session_ids()
    }

    /// Subscribe to the aggregated output stream. All PTY output from every
    /// session is delivered through this receiver.
    ///
    /// Note: there is only one receiver (the channel is not cloned). If you
    /// need fan-out, consume from this receiver and redistribute.
    pub fn subscribe(&self) -> Receiver<PtyOutput> {
        self.output_rx.clone()
    }

    /// Access the underlying session manager.
    pub fn manager(&self) -> &PtySessionManager {
        &self.manager
    }
}

impl Default for PtyMultiplexer {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for PtyMultiplexer {
    fn drop(&mut self) {
        // Close all sessions; this will cause reader threads to exit and the
        // output channel to drain.
        let ids = self.manager.session_ids();
        for id in ids {
            let _ = self.manager.close_session(&id);
        }
    }
}
