// src-tauri/src/supervisor/mod.rs
//
// Sidecar supervisor — manages the lifecycle of external CLI processes
// (Claude Code, Codex, Gemini CLI, etc.) on behalf of the Kartix terminal.

pub mod capability;
pub mod detection;
pub mod lifecycle;

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use thiserror::Error;
use tokio::sync::RwLock;
use tracing::{error, info, warn};

use crate::logging::audit;
use crate::provider::IntegrationSurface;
use crate::supervisor::capability::{build_env_allowlist, validate_spawn_request};
use crate::supervisor::lifecycle::{
    spawn_sidecar, terminate, LifecycleError, SidecarProcess, SidecarStatus,
};

// ---------------------------------------------------------------------------
// Re-exports for convenience
// ---------------------------------------------------------------------------

pub use capability::{CapabilityError, SpawnPolicy};
pub use detection::{CliDetectionResult, DetectionError, DetectionManager};
pub use lifecycle::{
    LifecycleError as SupervisorLifecycleError, SidecarStatus as Status, SpawnIoConfig,
};

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum SupervisorError {
    #[error("no sidecar managed for surface `{0}`")]
    UnknownSurface(String),

    #[error("sidecar `{0}` is already running")]
    AlreadyRunning(String),

    #[error("sidecar `{0}` is not running")]
    NotRunning(String),

    #[error("spawn validation failed: {0}")]
    Validation(#[from] CapabilityError),

    #[error("lifecycle error: {0}")]
    Lifecycle(#[from] LifecycleError),
}

pub type SupervisorResult<T> = Result<T, SupervisorError>;

/// Ephemeral interactive sidecar handle used by operator and workflow runs.
pub struct ManagedSidecar {
    process: SidecarProcess,
}

impl ManagedSidecar {
    pub fn take_stdin(&mut self) -> Option<tokio::process::ChildStdin> {
        self.process.take_stdin()
    }

    pub fn take_stdout(&mut self) -> Option<tokio::process::ChildStdout> {
        self.process.take_stdout()
    }

    pub fn take_stderr(&mut self) -> Option<tokio::process::ChildStderr> {
        self.process.take_stderr()
    }

    pub fn binary_path(&self) -> &Path {
        &self.process.binary_path
    }

    pub async fn wait(&mut self) -> Result<std::process::ExitStatus, std::io::Error> {
        self.process.wait().await
    }

    pub async fn terminate(&mut self) -> Result<(), LifecycleError> {
        terminate(&mut self.process).await
    }
}

// ---------------------------------------------------------------------------
// SupervisorManager
// ---------------------------------------------------------------------------

/// Central manager for all sidecar processes.
///
/// Thread-safe: all access goes through an `Arc<RwLock<...>>` inner map.
/// Designed to be stored as Tauri managed state.
#[derive(Clone)]
pub struct SupervisorManager {
    inner: Arc<RwLock<HashMap<String, SidecarProcess>>>,
    /// Tracks PIDs of interactive sidecars that are caller-managed (not in `inner`).
    /// These are cleaned up on `stop_all()` and reported by `list_all()`.
    interactive_pids: Arc<RwLock<HashMap<String, u32>>>,
    policy: SpawnPolicy,
}

impl SupervisorManager {
    /// Create a new, empty supervisor manager.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(HashMap::new())),
            interactive_pids: Arc::new(RwLock::new(HashMap::new())),
            policy: SpawnPolicy::new(),
        }
    }

    /// Create a manager with a custom spawn policy.
    pub fn with_policy(policy: SpawnPolicy) -> Self {
        Self {
            inner: Arc::new(RwLock::new(HashMap::new())),
            interactive_pids: Arc::new(RwLock::new(HashMap::new())),
            policy,
        }
    }

    // -- Start ---------------------------------------------------------------

    /// Start a sidecar for the given surface id.
    ///
    /// The caller must supply the resolved binary path (from detection), the
    /// integration surface (for building the env allowlist), and optional
    /// arguments / working directory.
    pub async fn start(
        &self,
        surface_id: &str,
        binary_path: &Path,
        surface: &IntegrationSurface,
        args: &[String],
        cwd: Option<&Path>,
    ) -> SupervisorResult<()> {
        // Check for duplicate
        {
            let map = self.inner.read().await;
            if let Some(existing) = map.get(surface_id) {
                if existing.status == SidecarStatus::Running
                    || existing.status == SidecarStatus::Starting
                {
                    return Err(SupervisorError::AlreadyRunning(surface_id.to_owned()));
                }
            }
        }

        // Build environment
        let env = build_env_allowlist(surface, &self.policy);

        // Validate
        validate_spawn_request(binary_path, args, &env)?;

        // Spawn
        let process = spawn_sidecar(
            surface_id,
            binary_path,
            args,
            &env,
            cwd,
            SpawnIoConfig::default(),
        )
        .await?;

        // Audit trail
        audit::audit_sidecar_spawn(surface_id, binary_path, args);

        info!(surface_id, "sidecar started");

        let mut map = self.inner.write().await;
        map.insert(surface_id.to_owned(), process);

        Ok(())
    }

    /// Spawn an interactive sidecar with piped stdin/stdout/stderr for
    /// operator and workflow runs while reusing the shared supervisor policy.
    ///
    /// The returned `ManagedSidecar` is caller-managed, but its PID is tracked
    /// so that `stop_all()` and `list_all()` cover it. Call
    /// `unregister_interactive()` when the process exits.
    pub async fn start_interactive(
        &self,
        process_id: &str,
        binary_path: &Path,
        surface: &IntegrationSurface,
        args: &[String],
        cwd: Option<&Path>,
    ) -> SupervisorResult<ManagedSidecar> {
        let env = build_env_allowlist(surface, &self.policy);
        validate_spawn_request(binary_path, args, &env)?;

        let process = spawn_sidecar(
            process_id,
            binary_path,
            args,
            &env,
            cwd,
            SpawnIoConfig { stdin_piped: true },
        )
        .await?;

        // Track the PID so stop_all() and list_all() cover interactive sidecars.
        if let Some(pid) = process.pid() {
            self.interactive_pids
                .write()
                .await
                .insert(process_id.to_owned(), pid);
        }

        audit::audit_sidecar_spawn(process_id, binary_path, args);
        info!(process_id, provider = %surface.provider, "interactive sidecar started");

        Ok(ManagedSidecar { process })
    }

    // -- Stop ----------------------------------------------------------------

    /// Stop a running sidecar (graceful SIGTERM, then SIGKILL after timeout).
    pub async fn stop(&self, surface_id: &str) -> SupervisorResult<()> {
        let mut map = self.inner.write().await;
        let proc = map
            .get_mut(surface_id)
            .ok_or_else(|| SupervisorError::UnknownSurface(surface_id.to_owned()))?;

        if proc.status == SidecarStatus::Stopped {
            return Err(SupervisorError::NotRunning(surface_id.to_owned()));
        }

        match terminate(proc).await {
            Ok(()) => {
                audit::audit_sidecar_terminate(surface_id);
                info!(surface_id, "sidecar stopped");
                Ok(())
            }
            Err(LifecycleError::ShutdownTimeout(_)) => {
                // Process was killed after timeout — still consider it stopped.
                audit::audit_sidecar_terminate(surface_id);
                warn!(surface_id, "sidecar required SIGKILL");
                Ok(())
            }
            Err(e) => Err(SupervisorError::Lifecycle(e)),
        }
    }

    // -- Restart -------------------------------------------------------------

    /// Restart a sidecar: stop it (if running), wait the exponential-backoff
    /// delay, then start it again.
    pub async fn restart(
        &self,
        surface_id: &str,
        binary_path: &Path,
        surface: &IntegrationSurface,
        args: &[String],
        cwd: Option<&Path>,
    ) -> SupervisorResult<()> {
        let backoff;

        // Stop the existing process and compute backoff
        {
            let mut map = self.inner.write().await;
            if let Some(proc) = map.get_mut(surface_id) {
                proc.status = SidecarStatus::Restarting;
                backoff = proc.next_backoff();
                let restart_count = proc.restart_count;

                // Terminate the old process
                if let Err(e) = terminate(proc).await {
                    match e {
                        LifecycleError::ShutdownTimeout(_) => {
                            warn!(surface_id, "old process required SIGKILL during restart");
                        }
                        _ => {
                            error!(surface_id, error = %e, "failed to stop old process during restart");
                        }
                    }
                }

                // Remove the old entry (we'll insert a fresh one after spawn)
                map.remove(surface_id);

                info!(
                    surface_id,
                    restart_count,
                    backoff_ms = backoff.as_millis() as u64,
                    "applying restart backoff"
                );

                // Drop the lock before sleeping
                drop(map);

                // Backoff delay
                tokio::time::sleep(backoff).await;

                // Spawn the new process
                let env = build_env_allowlist(surface, &self.policy);
                validate_spawn_request(binary_path, args, &env)?;
                let mut new_proc = spawn_sidecar(
                    surface_id,
                    binary_path,
                    args,
                    &env,
                    cwd,
                    SpawnIoConfig::default(),
                )
                .await?;
                new_proc.restart_count = restart_count + 1;

                let mut map = self.inner.write().await;
                map.insert(surface_id.to_owned(), new_proc);
            } else {
                // Not currently managed — just do a normal start
                drop(map);
                return self
                    .start(surface_id, binary_path, surface, args, cwd)
                    .await;
            }
        }

        info!(surface_id, "sidecar restarted");
        Ok(())
    }

    // -- Interactive tracking ------------------------------------------------

    /// Remove an interactive sidecar from the tracking set.
    ///
    /// Callers should invoke this after the interactive process exits
    /// (either normally or via cancellation).
    pub async fn unregister_interactive(&self, process_id: &str) {
        self.interactive_pids.write().await.remove(process_id);
    }

    // -- Stop all ------------------------------------------------------------

    /// Stop all managed sidecars. Best called during app shutdown.
    ///
    /// Also sends SIGTERM to any tracked interactive sidecars whose PIDs
    /// are still alive.
    pub async fn stop_all(&self) {
        // Terminate fully-managed background sidecars.
        let mut map = self.inner.write().await;
        for (id, proc) in map.iter_mut() {
            if proc.status == SidecarStatus::Stopped {
                continue;
            }
            if let Err(e) = terminate(proc).await {
                error!(surface_id = %id, error = %e, "failed to stop sidecar during stop_all");
            }
        }

        // Best-effort cleanup of interactive sidecars by PID.
        let mut interactive = self.interactive_pids.write().await;
        for (id, pid) in interactive.drain() {
            #[cfg(unix)]
            {
                // SAFETY: sending SIGTERM to a known pid.
                let ret = unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
                if ret == 0 {
                    info!(process_id = %id, pid, "sent SIGTERM to interactive sidecar");
                }
            }
            #[cfg(not(unix))]
            {
                let _ = (id, pid); // avoid unused warnings on non-unix
            }
        }

        info!("all sidecars stopped");
    }

    // -- Status --------------------------------------------------------------

    /// Query the current status of a managed sidecar.
    pub async fn status(&self, surface_id: &str) -> SupervisorResult<SidecarStatus> {
        let mut map = self.inner.write().await;
        let proc = map
            .get_mut(surface_id)
            .ok_or_else(|| SupervisorError::UnknownSurface(surface_id.to_owned()))?;

        // Refresh status by polling the process
        if proc.status == SidecarStatus::Running && !proc.is_alive() {
            proc.status = SidecarStatus::Failed {
                error: "process exited unexpectedly".to_owned(),
            };
        }

        Ok(proc.status.clone())
    }

    /// List all managed surface ids and their statuses, including
    /// interactive sidecars that are tracked by PID.
    pub async fn list_all(&self) -> Vec<(String, SidecarStatus)> {
        let mut map = self.inner.write().await;
        let mut out = Vec::with_capacity(map.len());
        for (id, proc) in map.iter_mut() {
            // Refresh status
            if proc.status == SidecarStatus::Running && !proc.is_alive() {
                proc.status = SidecarStatus::Failed {
                    error: "process exited unexpectedly".to_owned(),
                };
            }
            out.push((id.clone(), proc.status.clone()));
        }

        // Include interactive sidecars (best-effort alive check via kill(0)).
        let interactive = self.interactive_pids.read().await;
        for (id, pid) in interactive.iter() {
            #[cfg(unix)]
            let alive = unsafe { libc::kill(*pid as libc::pid_t, 0) } == 0;
            #[cfg(not(unix))]
            let alive = true; // assume alive on non-unix
            let status = if alive {
                SidecarStatus::Running
            } else {
                SidecarStatus::Stopped
            };
            out.push((id.clone(), status));
        }

        out
    }

    /// Start a background health-check loop that periodically polls all
    /// managed sidecars and logs any unexpected failures.
    ///
    /// The loop runs every `interval` and calls `list_all()` which
    /// refreshes the `is_alive()` status for each managed process.
    pub fn start_health_check(&self, interval: std::time::Duration) {
        let this = self.clone();
        tauri::async_runtime::spawn(async move {
            loop {
                tokio::time::sleep(interval).await;
                let statuses = this.list_all().await;
                for (id, status) in &statuses {
                    if let SidecarStatus::Failed { error } = status {
                        warn!(
                            surface_id = %id,
                            error = %error,
                            "health check: managed sidecar failed"
                        );
                    }
                }
            }
        });
    }
}

impl Default for SupervisorManager {
    fn default() -> Self {
        Self::new()
    }
}
