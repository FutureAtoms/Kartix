// src-tauri/src/session/checkpoint.rs
//
// Session checkpointing: periodic snapshots of terminal state for
// recovery after unexpected termination.
//
// This module is a stub — the full implementation will land once the
// scrollback buffer and screen state are captured from the PTY.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// A point-in-time snapshot of a terminal session's state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionCheckpoint {
    /// The session this checkpoint belongs to.
    pub session_id: String,
    /// When the checkpoint was taken.
    pub created_at: DateTime<Utc>,
    /// Terminal dimensions at checkpoint time.
    pub cols: u16,
    /// Terminal dimensions at checkpoint time.
    pub rows: u16,
    /// Working directory at checkpoint time.
    pub working_dir: String,
    /// Scrollback buffer snapshot (last N lines), base64-encoded.
    /// None until the capture pipeline is implemented.
    pub scrollback_b64: Option<String>,
    /// Environment variables to restore (key-value pairs).
    pub env_snapshot: Vec<(String, String)>,
}

/// Configuration for the checkpoint subsystem.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckpointConfig {
    /// Whether checkpointing is enabled.
    pub enabled: bool,
    /// Interval between automatic checkpoints, in seconds.
    pub interval_secs: u64,
    /// Maximum number of checkpoints to retain per session.
    pub max_per_session: usize,
}

impl Default for CheckpointConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            interval_secs: 30,
            max_per_session: 5,
        }
    }
}

// ---------------------------------------------------------------------------
// Placeholder API
// ---------------------------------------------------------------------------

/// Save a checkpoint to persistent storage. (Stub.)
#[allow(dead_code)]
pub fn save_checkpoint(_checkpoint: &SessionCheckpoint) {
    // TODO: serialize and write to the database or filesystem.
    tracing::debug!(
        session_id = %_checkpoint.session_id,
        "checkpoint saved (stub)"
    );
}

/// Load the most recent checkpoint for a session. (Stub.)
#[allow(dead_code)]
pub fn load_latest_checkpoint(_session_id: &str) -> Option<SessionCheckpoint> {
    // TODO: query persistent storage.
    None
}

/// Delete all checkpoints for a session. (Stub.)
#[allow(dead_code)]
pub fn clear_checkpoints(_session_id: &str) {
    // TODO: clean up storage.
    tracing::debug!(
        session_id = %_session_id,
        "checkpoints cleared (stub)"
    );
}
