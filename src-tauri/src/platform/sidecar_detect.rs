// src-tauri/src/platform/sidecar_detect.rs
//
// 3-tier sidecar binary discovery and version / auth probing.

use async_trait::async_trait;
use std::path::PathBuf;
use thiserror::Error;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum SidecarError {
    #[error("sidecar binary `{0}` not found after exhaustive search")]
    NotFound(String),

    #[error("version check failed for `{path}`: {reason}")]
    VersionCheckFailed { path: String, reason: String },

    #[error("auth probe failed for `{path}`: {reason}")]
    AuthProbeFailed { path: String, reason: String },

    #[error("binary at `{0}` is not executable")]
    NotExecutable(String),

    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

pub type SidecarResult<T> = Result<T, SidecarError>;

// ---------------------------------------------------------------------------
// Value types
// ---------------------------------------------------------------------------

/// Outcome of the version check against a sidecar binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VersionStatus {
    /// The version matches one of the known-good versions.
    KnownGood(String),
    /// The version is newer than any known-good version — probably fine.
    UnknownButNewer(String),
    /// The version is on the explicit deny-list.
    KnownBad(String),
    /// The version is older than the minimum supported version.
    TooOld(String),
}

/// Outcome of the auth probe (e.g. `claude --version` succeeding means the
/// binary is at least runnable; some CLIs expose a `whoami` sub-command).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthStatus {
    /// The user is authenticated (API key / OAuth token valid).
    Authenticated,
    /// The binary runs but the user is not authenticated.
    Unauthenticated,
    /// Auth status could not be determined.
    Unknown,
}

/// Which discovery tier found the binary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscoveryTier {
    /// Found via an explicit, user-configured path.
    ExplicitPath,
    /// Found by reusing a previously verified auto-detected absolute path.
    BootstrapSnapshot,
    /// Found on the (repaired) login-shell `$PATH`.
    LoginShellPath,
    /// Found by scanning well-known installation locations.
    KnownLocationScan,
}

/// Full result of a successful sidecar detection.
#[derive(Debug, Clone)]
pub struct DetectionResult {
    /// Absolute path to the sidecar binary.
    pub path: PathBuf,
    /// How the binary was discovered.
    pub tier: DiscoveryTier,
    /// Version assessment.
    pub version: VersionStatus,
    /// Auth assessment.
    pub auth: AuthStatus,
}

// ---------------------------------------------------------------------------
// Trait
// ---------------------------------------------------------------------------

#[async_trait]
pub trait SidecarDetector: Send + Sync + 'static {
    /// Run the full 3-tier discovery pipeline for the named sidecar binary.
    ///
    /// Discovery order:
    /// 1. **Explicit path** — check `explicit_path` (if `Some`).
    /// 2. **Login-shell PATH repair** — spawn a login shell, collect its
    ///    `$PATH`, and search for `binary_name` on it.
    /// 3. **Known-location scan** — iterate over a platform-specific list of
    ///    common install directories (e.g. `/usr/local/bin`,
    ///    `~/.local/bin`, Homebrew prefixes, …).
    ///
    /// After finding a candidate the detector probes its version and auth
    /// status before returning.
    async fn detect(
        &self,
        binary_name: &str,
        explicit_path: Option<&str>,
    ) -> SidecarResult<DetectionResult>;

    /// Check the version of a binary at the given path.
    async fn check_version(&self, binary_path: &str) -> SidecarResult<VersionStatus>;

    /// Probe whether the binary is currently authenticated.
    async fn probe_auth(&self, binary_path: &str) -> SidecarResult<AuthStatus>;
}
