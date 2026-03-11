// src-tauri/src/transport/paste.rs
//
// Handles large paste operations by chunking data fed to the PTY,
// detecting bracketed paste mode, and requiring confirmation for
// very large pastes.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use thiserror::Error;

use crate::pty::PtyMultiplexer;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Pastes larger than this are chunked with inter-chunk delays.
const CHUNK_THRESHOLD: usize = 4 * 1024; // 4 KB

/// Pastes larger than this require explicit confirmation from the user.
const CONFIRM_THRESHOLD: usize = 100 * 1024; // 100 KB

/// Size of each chunk when splitting a large paste.
const PASTE_CHUNK_SIZE: usize = 4 * 1024; // 4 KB

/// Delay between paste chunks.
const INTER_CHUNK_DELAY: Duration = Duration::from_millis(1);

/// Bracketed paste mode escape sequences.
const BRACKETED_PASTE_START: &[u8] = b"\x1b[200~";
const BRACKETED_PASTE_END: &[u8] = b"\x1b[201~";

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum PasteError {
    #[error("session not found: {0}")]
    SessionNotFound(String),

    #[error("paste requires confirmation: {size} bytes")]
    ConfirmRequired { size: usize },

    #[error("write failed: {0}")]
    WriteFailed(String),
}

/// Result type for paste operations. The `ConfirmRequired` variant signals
/// the frontend to ask the user before proceeding.
pub type PasteResult<T> = Result<T, PasteError>;

// ---------------------------------------------------------------------------
// PasteHandler
// ---------------------------------------------------------------------------

/// Handles pasting text into a PTY session with chunking and bracketed
/// paste mode support.
pub struct PasteHandler {
    multiplexer: Arc<PtyMultiplexer>,
    /// Whether to wrap pastes with bracketed paste escape sequences.
    pub bracketed_paste: bool,
}

impl PasteHandler {
    /// Create a new paste handler.
    pub fn new(multiplexer: Arc<PtyMultiplexer>) -> Self {
        Self {
            multiplexer,
            bracketed_paste: true,
        }
    }

    /// Handle a paste operation.
    ///
    /// - If the data exceeds 100 KB, returns `PasteError::ConfirmRequired`
    ///   so the frontend can ask the user.
    /// - If the data exceeds 4 KB, it is chunked with 1 ms delays.
    /// - Bracketed paste mode sequences are automatically wrapped if enabled.
    pub fn handle_paste(&self, session_id: &str, data: String) -> PasteResult<()> {
        self.handle_paste_inner(session_id, data, false)
    }

    /// Handle a paste that was previously confirmed by the user (bypasses
    /// the 100 KB confirmation check).
    pub fn handle_paste_confirmed(&self, session_id: &str, data: String) -> PasteResult<()> {
        self.handle_paste_inner(session_id, data, true)
    }

    fn handle_paste_inner(
        &self,
        session_id: &str,
        data: String,
        confirmed: bool,
    ) -> PasteResult<()> {
        let size = data.len();

        // Check confirmation threshold.
        if !confirmed && size > CONFIRM_THRESHOLD {
            return Err(PasteError::ConfirmRequired { size });
        }

        // Verify session exists.
        if self.multiplexer.get_session_status(session_id).is_none() {
            return Err(PasteError::SessionNotFound(session_id.to_string()));
        }

        let raw = data.into_bytes();

        // Wrap with bracketed paste mode if enabled.
        if self.bracketed_paste {
            self.write(session_id, BRACKETED_PASTE_START)?;
        }

        if size <= CHUNK_THRESHOLD {
            // Small paste — send all at once.
            self.write(session_id, &raw)?;
        } else {
            // Large paste — chunk with inter-chunk delays.
            for chunk in raw.chunks(PASTE_CHUNK_SIZE) {
                self.write(session_id, chunk)?;
                thread::sleep(INTER_CHUNK_DELAY);
            }
        }

        if self.bracketed_paste {
            self.write(session_id, BRACKETED_PASTE_END)?;
        }

        tracing::debug!(
            session_id = %session_id,
            bytes = size,
            chunked = size > CHUNK_THRESHOLD,
            "paste completed"
        );

        Ok(())
    }

    fn write(&self, session_id: &str, data: &[u8]) -> PasteResult<()> {
        self.multiplexer
            .write_to_session(session_id, data)
            .map_err(|e| PasteError::WriteFailed(e.to_string()))
    }
}
