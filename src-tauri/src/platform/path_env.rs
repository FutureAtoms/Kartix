// src-tauri/src/platform/path_env.rs
//
// Platform-specific path conventions (separators, well-known dirs, line
// endings).

use std::path::PathBuf;
use thiserror::Error;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum PathEnvError {
    #[error("home directory could not be determined")]
    HomeDirNotFound,

    #[error("platform directory could not be determined: {0}")]
    DirNotFound(String),

    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

pub type PathEnvResult<T> = Result<T, PathEnvError>;

// ---------------------------------------------------------------------------
// Trait
// ---------------------------------------------------------------------------

/// Platform-specific path and environment helpers.
///
/// This trait is intentionally *not* async because every method returns cheap,
/// already-known values.
pub trait PathEnv: Send + Sync + 'static {
    /// The character used to separate entries in the `PATH` variable
    /// (`:` on Unix, `;` on Windows).
    fn path_separator(&self) -> char;

    /// The user's home directory.
    fn home_dir(&self) -> PathEnvResult<PathBuf>;

    /// The system temporary directory.
    fn temp_dir(&self) -> PathBuf;

    /// Platform-conventional configuration directory
    /// (e.g. `~/Library/Application Support` on macOS,
    /// `~/.config` on Linux, `%APPDATA%` on Windows).
    fn config_dir(&self) -> PathEnvResult<PathBuf>;

    /// Platform-conventional cache directory.
    fn cache_dir(&self) -> PathEnvResult<PathBuf>;

    /// The line ending convention for this platform
    /// (`\n` on Unix, `\r\n` on Windows).
    fn line_ending(&self) -> &'static str;
}
