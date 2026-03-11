// src-tauri/src/error.rs
//
// Structured IPC error type for Tauri command handlers. Every command
// returns `Result<T, CommandError>` so the frontend receives a typed
// JSON payload instead of an opaque string.

use serde::Serialize;

// ---------------------------------------------------------------------------
// CommandError
// ---------------------------------------------------------------------------

/// Structured error returned from Tauri commands over IPC.
///
/// The frontend can inspect `code` and `severity` to decide whether to
/// retry, display a toast, or show a fatal modal.
#[derive(Debug, Clone, Serialize)]
pub struct CommandError {
    /// Machine-readable error code, e.g. "session_not_found", "db_initializing".
    pub code: String,
    /// Human-readable error message.
    pub message: String,
    /// Severity level: "fatal", "recoverable", or "info".
    pub severity: String,
    /// Optional hint for the frontend on how/when to retry.
    pub retry_hint: Option<String>,
}

// ---------------------------------------------------------------------------
// Display / Error trait impls
// ---------------------------------------------------------------------------

impl std::fmt::Display for CommandError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for CommandError {}

// ---------------------------------------------------------------------------
// Conversion into tauri::ipc::InvokeError
// ---------------------------------------------------------------------------
//
// CommandError implements Serialize, so `tauri::ipc::InvokeError::from(T)`
// automatically handles the conversion via the blanket `impl<T: Serialize>
// From<T> for InvokeError`. No explicit impl needed.

// ---------------------------------------------------------------------------
// Helper constructors
// ---------------------------------------------------------------------------

impl CommandError {
    /// Create a fatal error (non-recoverable).
    pub fn fatal(code: impl Into<String>, msg: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: msg.into(),
            severity: "fatal".to_string(),
            retry_hint: None,
        }
    }

    /// Create a recoverable error (the frontend may retry).
    pub fn recoverable(code: impl Into<String>, msg: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: msg.into(),
            severity: "recoverable".to_string(),
            retry_hint: None,
        }
    }

    /// Create an informational error (not a real failure, e.g. "no results").
    pub fn info(code: impl Into<String>, msg: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: msg.into(),
            severity: "info".to_string(),
            retry_hint: None,
        }
    }

    /// Attach a retry hint to this error.
    pub fn with_retry_hint(mut self, hint: impl Into<String>) -> Self {
        self.retry_hint = Some(hint.into());
        self
    }
}
