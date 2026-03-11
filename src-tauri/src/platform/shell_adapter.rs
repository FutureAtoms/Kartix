// src-tauri/src/platform/shell_adapter.rs
//
// Trait for detecting the user's default shell and related configuration.

use async_trait::async_trait;
use std::collections::HashMap;
use std::path::PathBuf;
use thiserror::Error;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum ShellError {
    #[error("could not detect default shell: {0}")]
    DetectionFailed(String),

    #[error("rc file not found for shell `{0}`")]
    RcFileNotFound(String),

    #[error("failed to read shell environment: {0}")]
    EnvReadFailed(String),

    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

pub type ShellResult<T> = Result<T, ShellError>;

// ---------------------------------------------------------------------------
// Value types
// ---------------------------------------------------------------------------

/// Information about the detected shell.
#[derive(Debug, Clone)]
pub struct ShellInfo {
    /// Absolute path to the shell binary (e.g. `/bin/zsh`).
    pub path: PathBuf,
    /// Shell name / kind (e.g. `zsh`, `bash`, `fish`, `powershell`).
    pub name: String,
}

// ---------------------------------------------------------------------------
// Trait
// ---------------------------------------------------------------------------

#[async_trait]
pub trait ShellAdapter: Send + Sync + 'static {
    /// Detect the user's default interactive shell.
    async fn default_shell(&self) -> ShellResult<ShellInfo>;

    /// Return the path to the shell's main rc/profile file
    /// (e.g. `~/.zshrc`, `~/.bashrc`).
    async fn rc_file_path(&self, shell: &ShellInfo) -> ShellResult<PathBuf>;

    /// Collect the shell's environment variables by spawning a login shell
    /// and printing its env.  This is used to "repair" PATH and other vars
    /// that Tauri might not inherit when launched from the Dock / Finder.
    async fn shell_env(&self) -> ShellResult<HashMap<String, String>>;
}
