// src-tauri/src/supervisor/lifecycle.rs
//
// Sidecar process lifecycle: spawn, health-check, terminate, restart with
// exponential backoff.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use thiserror::Error;
use tokio::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command};
use tracing::{debug, error, info, warn};

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum LifecycleError {
    #[error("failed to spawn sidecar `{surface_id}`: {reason}")]
    SpawnFailed { surface_id: String, reason: String },

    #[error("sidecar `{0}` is not running")]
    NotRunning(String),

    #[error("graceful shutdown timed out for `{0}`, sent SIGKILL")]
    ShutdownTimeout(String),

    #[error("sidecar `{0}` already running")]
    AlreadyRunning(String),

    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub type LifecycleResult<T> = Result<T, LifecycleError>;

// ---------------------------------------------------------------------------
// SidecarStatus
// ---------------------------------------------------------------------------

/// Runtime status of a managed sidecar process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidecarStatus {
    Starting,
    Running,
    Stopping,
    Stopped,
    Failed { error: String },
    Restarting,
}

impl std::fmt::Display for SidecarStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Starting => write!(f, "starting"),
            Self::Running => write!(f, "running"),
            Self::Stopping => write!(f, "stopping"),
            Self::Stopped => write!(f, "stopped"),
            Self::Failed { error } => write!(f, "failed: {error}"),
            Self::Restarting => write!(f, "restarting"),
        }
    }
}

// ---------------------------------------------------------------------------
// Backoff constants
// ---------------------------------------------------------------------------

/// Base delay for exponential backoff (doubles each restart).
const BACKOFF_BASE: Duration = Duration::from_secs(1);
/// Maximum backoff cap.
const BACKOFF_MAX: Duration = Duration::from_secs(60);
/// Timeout before escalating SIGTERM to SIGKILL.
const GRACEFUL_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);

/// I/O mode for a spawned sidecar.
#[derive(Debug, Clone, Copy, Default)]
pub struct SpawnIoConfig {
    /// Pipe stdin so the caller can stream a prompt into the child process.
    pub stdin_piped: bool,
}

// ---------------------------------------------------------------------------
// SidecarProcess
// ---------------------------------------------------------------------------

/// Handle to a running (or recently-exited) sidecar child process.
pub struct SidecarProcess {
    /// The tokio child process handle.
    child: Child,
    /// Which integration surface this sidecar belongs to.
    pub surface_id: String,
    /// Absolute path to the binary that was spawned.
    pub binary_path: PathBuf,
    /// Arguments used when spawning.
    pub args: Vec<String>,
    /// Environment variables passed to the child.
    pub env: HashMap<String, String>,
    /// Working directory.
    pub cwd: Option<PathBuf>,
    /// When the current process instance was spawned.
    pub start_time: Instant,
    /// Number of times this sidecar has been restarted.
    pub restart_count: u32,
    /// Current status.
    pub status: SidecarStatus,
}

impl SidecarProcess {
    // -- Health check --------------------------------------------------------

    /// Returns `true` if the child process is still alive.
    pub fn is_alive(&mut self) -> bool {
        match self.child.try_wait() {
            Ok(None) => true, // still running
            Ok(Some(_)) => false,
            Err(e) => {
                warn!(
                    surface_id = %self.surface_id,
                    "error polling child process: {e}"
                );
                false
            }
        }
    }

    /// Compute the backoff delay for the next restart attempt based on the
    /// current `restart_count`.
    pub fn next_backoff(&self) -> Duration {
        let delay = BACKOFF_BASE
            .checked_mul(2u32.saturating_pow(self.restart_count))
            .unwrap_or(BACKOFF_MAX);
        std::cmp::min(delay, BACKOFF_MAX)
    }

    /// Return the child's OS process ID, if still available.
    pub fn pid(&self) -> Option<u32> {
        self.child.id()
    }

    /// Take ownership of the child's stdin pipe.
    pub fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.child.stdin.take()
    }

    /// Take ownership of the child's stdout pipe.
    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.child.stdout.take()
    }

    /// Take ownership of the child's stderr pipe.
    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.child.stderr.take()
    }

    /// Wait for the child process to exit.
    pub async fn wait(&mut self) -> Result<std::process::ExitStatus, std::io::Error> {
        self.child.wait().await
    }
}

// ---------------------------------------------------------------------------
// spawn_sidecar
// ---------------------------------------------------------------------------

/// Spawn a new sidecar child process.
///
/// The `binary_path` **must** be absolute — callers should validate this via
/// `capability::validate_spawn_request` before invoking this function.
pub async fn spawn_sidecar(
    surface_id: &str,
    binary_path: &Path,
    args: &[String],
    env: &HashMap<String, String>,
    cwd: Option<&Path>,
    io: SpawnIoConfig,
) -> LifecycleResult<SidecarProcess> {
    info!(
        surface_id,
        path = %binary_path.display(),
        "spawning sidecar"
    );

    let mut cmd = Command::new(binary_path);
    cmd.args(args);

    // Clear inherited environment, then apply only the allowlisted vars.
    cmd.env_clear();
    for (k, v) in env {
        cmd.env(k, v);
    }

    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }

    // Interactive operator/workflow runs need a piped stdin so the prompt can
    // be written after spawn. Background sidecars keep stdin detached.
    if io.stdin_piped {
        cmd.stdin(std::process::Stdio::piped());
    } else {
        cmd.stdin(std::process::Stdio::null());
    }
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::piped());

    let child = cmd.spawn().map_err(|e| LifecycleError::SpawnFailed {
        surface_id: surface_id.to_owned(),
        reason: e.to_string(),
    })?;

    debug!(surface_id, pid = ?child.id(), "sidecar process spawned");

    Ok(SidecarProcess {
        child,
        surface_id: surface_id.to_owned(),
        binary_path: binary_path.to_owned(),
        args: args.to_vec(),
        env: env.clone(),
        cwd: cwd.map(Path::to_owned),
        start_time: Instant::now(),
        restart_count: 0,
        status: SidecarStatus::Running,
    })
}

// ---------------------------------------------------------------------------
// terminate
// ---------------------------------------------------------------------------

/// Gracefully terminate a sidecar process.
///
/// Sends SIGTERM (Unix) or calls `kill()` (Windows), then waits up to
/// `GRACEFUL_SHUTDOWN_TIMEOUT`. If the process hasn't exited by then, it is
/// forcefully killed (SIGKILL / TerminateProcess).
pub async fn terminate(proc: &mut SidecarProcess) -> LifecycleResult<()> {
    info!(surface_id = %proc.surface_id, "terminating sidecar");
    proc.status = SidecarStatus::Stopping;

    // --- Platform-specific graceful signal ---
    #[cfg(unix)]
    {
        if let Some(pid) = proc.child.id() {
            // SAFETY: we are sending a standard POSIX signal to a known pid.
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGTERM);
            }
        }
    }
    #[cfg(not(unix))]
    {
        // On Windows, there is no SIGTERM equivalent — start_kill sends
        // TerminateProcess immediately, but we still give the child a moment.
        let _ = proc.child.start_kill();
    }

    // Wait for the child to exit within the timeout.
    let deadline = tokio::time::sleep(GRACEFUL_SHUTDOWN_TIMEOUT);
    tokio::pin!(deadline);

    tokio::select! {
        result = proc.child.wait() => {
            match result {
                Ok(exit) => {
                    info!(
                        surface_id = %proc.surface_id,
                        exit_code = ?exit.code(),
                        "sidecar exited gracefully"
                    );
                    proc.status = SidecarStatus::Stopped;
                    Ok(())
                }
                Err(e) => {
                    error!(surface_id = %proc.surface_id, "error waiting for sidecar: {e}");
                    proc.status = SidecarStatus::Failed { error: e.to_string() };
                    Err(LifecycleError::Io(e))
                }
            }
        }
        _ = &mut deadline => {
            warn!(surface_id = %proc.surface_id, "graceful shutdown timed out, sending SIGKILL");
            proc.child.kill().await.map_err(LifecycleError::Io)?;
            proc.status = SidecarStatus::Stopped;
            Err(LifecycleError::ShutdownTimeout(proc.surface_id.clone()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_formula() {
        // Directly test the formula used in next_backoff.
        let base = Duration::from_secs(1);
        let max = Duration::from_secs(60);
        for (count, expected_secs) in [(0, 1), (1, 2), (2, 4), (3, 8), (4, 16), (5, 32), (6, 60)] {
            let delay = base.checked_mul(2u32.saturating_pow(count)).unwrap_or(max);
            let delay = std::cmp::min(delay, max);
            assert_eq!(
                delay,
                Duration::from_secs(expected_secs),
                "restart_count={count}"
            );
        }
    }
}
