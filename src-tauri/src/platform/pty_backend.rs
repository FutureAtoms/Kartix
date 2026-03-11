// src-tauri/src/platform/pty_backend.rs
//
// Platform-agnostic trait for PTY (pseudo-terminal) operations.

use std::collections::HashMap;
use thiserror::Error;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum PtyError {
    #[error("failed to spawn process: {0}")]
    SpawnFailed(String),

    #[error("pty read error: {0}")]
    ReadFailed(String),

    #[error("pty write error: {0}")]
    WriteFailed(String),

    #[error("resize failed: {0}")]
    ResizeFailed(String),

    #[error("process already terminated")]
    AlreadyTerminated,

    #[error("pty not found for id {0}")]
    NotFound(u32),

    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

pub type PtyResult<T> = Result<T, PtyError>;

// ---------------------------------------------------------------------------
// Value types
// ---------------------------------------------------------------------------

/// Mirrors `portable_pty::PtySize`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PtySize {
    pub rows: u16,
    pub cols: u16,
    pub pixel_width: u16,
    pub pixel_height: u16,
}

impl Default for PtySize {
    fn default() -> Self {
        Self {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        }
    }
}

/// Parameters for spawning a new PTY process.
#[derive(Debug, Clone)]
pub struct SpawnRequest {
    /// The program to execute (e.g. `/bin/zsh`).
    pub program: String,
    /// Arguments passed to the program.
    pub args: Vec<String>,
    /// Optional working directory; if `None`, inherits the current dir.
    pub cwd: Option<String>,
    /// Extra environment variables merged on top of the inherited env.
    pub env: HashMap<String, String>,
    /// Initial terminal size.
    pub size: PtySize,
}

/// Handle returned after a successful spawn.
#[derive(Debug, Clone)]
pub struct PtyHandle {
    /// Opaque identifier for this PTY instance.
    pub id: u32,
    /// PID of the child process.
    pub pid: u32,
}

// ---------------------------------------------------------------------------
// Trait
// ---------------------------------------------------------------------------

pub trait PtyBackend: Send + Sync + 'static {
    /// Spawn a new PTY child process and return a handle.
    fn spawn(&self, request: SpawnRequest) -> PtyResult<PtyHandle>;

    /// Read available bytes from the PTY output.
    /// Returns an empty `Vec` if no data is available yet (non-blocking
    /// semantics are implementation-defined).
    fn read(&self, id: u32) -> PtyResult<Vec<u8>>;

    /// Write bytes into the PTY input.
    fn write(&self, id: u32, data: &[u8]) -> PtyResult<()>;

    /// Resize the PTY to new dimensions.
    fn resize(&self, id: u32, size: PtySize) -> PtyResult<()>;

    /// Terminate (kill) the PTY child process.
    fn terminate(&self, id: u32) -> PtyResult<()>;

    /// Check whether the child process is still running.
    fn is_alive(&self, id: u32) -> PtyResult<bool>;
}
