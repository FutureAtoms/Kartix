// src-tauri/src/pty/session.rs
//
// Terminal session lifecycle: spawning, reading, writing, resizing, and
// closing PTY sessions via the platform PTY backend.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;

use chrono::{DateTime, Utc};
use crossbeam_channel::Sender;
use parking_lot::{Mutex, RwLock};
use thiserror::Error;
use uuid::Uuid;

use crate::platform::{self, PtyBackend, PtyError, PtySize, SpawnRequest};

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum SessionError {
    #[error("session not found: {0}")]
    NotFound(String),

    #[error("failed to spawn command: {0}")]
    SpawnFailed(String),

    #[error("write failed: {0}")]
    WriteFailed(String),

    #[error("resize failed: {0}")]
    ResizeFailed(String),

    #[error("close failed: {0}")]
    CloseFailed(String),

    #[error("session already closed: {0}")]
    AlreadyClosed(String),
}

pub type SessionResult<T> = Result<T, SessionError>;

// ---------------------------------------------------------------------------
// Value types
// ---------------------------------------------------------------------------

/// A chunk of data read from a PTY session.
#[derive(Debug, Clone)]
pub struct PtyOutput {
    /// The session that produced this output.
    pub session_id: String,
    /// Raw bytes read from the PTY master.
    pub data: Vec<u8>,
    /// When this chunk was read.
    pub timestamp: DateTime<Utc>,
}

/// Lifecycle status of a PTY session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionStatus {
    /// The session is running and the child process is alive.
    Running,
    /// The child process exited (exit code stored externally).
    Exited,
    /// The session was explicitly closed / killed.
    Closed,
}

// ---------------------------------------------------------------------------
// PtySession
// ---------------------------------------------------------------------------

/// A single PTY session backed by a platform-managed PTY handle.
pub struct PtySession {
    /// Unique session identifier (UUID v4).
    pub id: String,
    /// Opaque backend handle ID used for all PTY operations.
    backend_id: u32,
    /// The working directory the session was started in.
    pub working_dir: PathBuf,
    /// The shell program that was spawned.
    pub shell: String,
    /// When the session was created.
    pub created_at: DateTime<Utc>,
    /// Handle to the background reader thread.
    reader_handle: Mutex<Option<JoinHandle<()>>>,
    /// Signal to tell the reader thread to stop.
    reader_shutdown: Arc<AtomicBool>,
    /// Current status.
    status: Mutex<SessionStatus>,
}

impl std::fmt::Debug for PtySession {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PtySession")
            .field("id", &self.id)
            .field("backend_id", &self.backend_id)
            .field("working_dir", &self.working_dir)
            .field("shell", &self.shell)
            .field("created_at", &self.created_at)
            .field("status", &*self.status.lock())
            .finish_non_exhaustive()
    }
}

// ---------------------------------------------------------------------------
// PtySessionManager
// ---------------------------------------------------------------------------

/// Manages multiple PTY sessions, keyed by session ID.
pub struct PtySessionManager {
    sessions: Arc<RwLock<HashMap<String, Arc<PtySession>>>>,
    backend: Arc<dyn PtyBackend>,
}

impl PtySessionManager {
    /// Create a new, empty session manager.
    pub fn new() -> Self {
        Self::new_with_backend(Arc::from(platform::create_platform().pty))
    }

    /// Create a new session manager using an explicit PTY backend.
    pub fn new_with_backend(backend: Arc<dyn PtyBackend>) -> Self {
        Self {
            sessions: Arc::new(RwLock::new(HashMap::new())),
            backend,
        }
    }

    /// Spawn a new PTY session running `shell` in `working_dir`.
    ///
    /// Returns the session ID on success. A background reader thread is
    /// started that pushes `PtyOutput` chunks into `output_tx`.
    pub fn create_session(
        &self,
        working_dir: PathBuf,
        shell: &str,
        output_tx: Sender<PtyOutput>,
    ) -> SessionResult<String> {
        self.create_session_with_request(
            SpawnRequest {
                program: shell.to_string(),
                args: Vec::new(),
                cwd: Some(working_dir.to_string_lossy().to_string()),
                env: HashMap::new(),
                size: PtySize::default(),
            },
            shell,
            output_tx,
        )
    }

    pub fn create_session_with_request(
        &self,
        request: SpawnRequest,
        display_shell: &str,
        output_tx: Sender<PtyOutput>,
    ) -> SessionResult<String> {
        let session_id = Uuid::new_v4().to_string();
        let working_dir = request
            .cwd
            .as_ref()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"));
        let program = request.program.clone();
        let handle = self
            .backend
            .spawn(request)
            .map_err(|e| SessionError::SpawnFailed(e.to_string()))?;

        let shutdown = Arc::new(AtomicBool::new(false));
        let shutdown_clone = Arc::clone(&shutdown);
        let sid = session_id.clone();
        let backend = Arc::clone(&self.backend);
        let backend_id = handle.id;

        let reader_handle = std::thread::Builder::new()
            .name(format!("pty-reader-{}", &session_id[..8]))
            .spawn(move || loop {
                if shutdown_clone.load(Ordering::Relaxed) {
                    break;
                }

                match backend.read(backend_id) {
                    Ok(data) if data.is_empty() => break,
                    Ok(data) => {
                        let output = PtyOutput {
                            session_id: sid.clone(),
                            data,
                            timestamp: Utc::now(),
                        };
                        if output_tx.send(output).is_err() {
                            break;
                        }
                    }
                    Err(PtyError::NotFound(_) | PtyError::AlreadyTerminated) => break,
                    Err(e) => {
                        tracing::warn!(
                            session_id = %sid,
                            error = %e,
                            "pty reader error, stopping"
                        );
                        break;
                    }
                }
            })
            .map_err(|e| SessionError::SpawnFailed(format!("reader thread: {e}")))?;

        let session = Arc::new(PtySession {
            id: session_id.clone(),
            backend_id,
            working_dir,
            shell: display_shell.to_string(),
            created_at: Utc::now(),
            reader_handle: Mutex::new(Some(reader_handle)),
            reader_shutdown: shutdown,
            status: Mutex::new(SessionStatus::Running),
        });

        self.sessions.write().insert(session_id.clone(), session);

        tracing::info!(
            session_id = %session_id,
            shell = %display_shell,
            program = %program,
            "pty session created"
        );
        Ok(session_id)
    }

    fn get_session(&self, id: &str) -> SessionResult<Arc<PtySession>> {
        self.sessions
            .read()
            .get(id)
            .cloned()
            .ok_or_else(|| SessionError::NotFound(id.to_string()))
    }

    /// Write raw bytes to the PTY master of the given session.
    pub fn write_to_session(&self, id: &str, data: &[u8]) -> SessionResult<()> {
        let session = self.get_session(id)?;

        if *session.status.lock() != SessionStatus::Running {
            return Err(SessionError::AlreadyClosed(id.to_string()));
        }

        self.backend
            .write(session.backend_id, data)
            .map_err(|e| SessionError::WriteFailed(e.to_string()))
    }

    /// Resize the PTY to new dimensions.
    pub fn resize_session(&self, id: &str, cols: u16, rows: u16) -> SessionResult<()> {
        let session = self.get_session(id)?;

        if *session.status.lock() != SessionStatus::Running {
            return Err(SessionError::AlreadyClosed(id.to_string()));
        }

        self.backend
            .resize(
                session.backend_id,
                PtySize {
                    rows,
                    cols,
                    pixel_width: 0,
                    pixel_height: 0,
                },
            )
            .map_err(|e| SessionError::ResizeFailed(e.to_string()))?;

        tracing::debug!(session_id = %id, cols, rows, "pty resized");
        Ok(())
    }

    /// Close (kill) a session: terminates the child process and cleans up.
    pub fn close_session(&self, id: &str) -> SessionResult<()> {
        let session = self.get_session(id)?;

        {
            let mut status = session.status.lock();
            if *status == SessionStatus::Closed {
                return Ok(());
            }
            *status = SessionStatus::Closed;
        }

        session.reader_shutdown.store(true, Ordering::Relaxed);

        match self.backend.terminate(session.backend_id) {
            Ok(()) | Err(PtyError::NotFound(_) | PtyError::AlreadyTerminated) => {}
            Err(e) => return Err(SessionError::CloseFailed(e.to_string())),
        }

        if let Some(handle) = session.reader_handle.lock().take() {
            drop(handle);
        }

        tracing::info!(session_id = %id, "pty session closed");
        Ok(())
    }

    /// Get the current status of a session.
    pub fn get_session_status(&self, id: &str) -> Option<SessionStatus> {
        let session = self.sessions.read().get(id).cloned();
        if let Some(session) = session {
            let mut status = session.status.lock();
            if *status == SessionStatus::Running {
                match self.backend.is_alive(session.backend_id) {
                    Ok(false) | Err(PtyError::NotFound(_) | PtyError::AlreadyTerminated) => {
                        *status = SessionStatus::Exited;
                    }
                    Ok(true) => {}
                    Err(e) => {
                        tracing::warn!(
                            session_id = %id,
                            error = %e,
                            "failed to query pty status"
                        );
                    }
                }
            }
            Some(*status)
        } else {
            None
        }
    }

    /// Close a session and remove it from the map, freeing resources.
    pub fn close_and_remove_session(&self, id: &str) -> SessionResult<()> {
        self.close_session(id)?;
        self.sessions.write().remove(id);
        tracing::debug!(session_id = %id, "session removed from map");
        Ok(())
    }

    /// Return a snapshot of all session IDs.
    pub fn session_ids(&self) -> Vec<String> {
        self.sessions.read().keys().cloned().collect()
    }

    /// Return a reference to the inner session map (for the multiplexer).
    #[allow(dead_code)]
    pub(crate) fn sessions_map(&self) -> &Arc<RwLock<HashMap<String, Arc<PtySession>>>> {
        &self.sessions
    }
}

impl Default for PtySessionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for PtySessionManager {
    fn drop(&mut self) {
        let ids: Vec<String> = self.sessions.read().keys().cloned().collect();
        for id in ids {
            let _ = self.close_session(&id);
        }
    }
}
