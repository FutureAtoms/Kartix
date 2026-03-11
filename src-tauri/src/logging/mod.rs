// src-tauri/src/logging/mod.rs
//
// Structured logging initialization with file rotation and redaction utilities.

pub mod audit;
pub mod recovery;
pub mod redaction;

use std::path::PathBuf;
use thiserror::Error;
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::fmt;
use tracing_subscriber::prelude::*;
use tracing_subscriber::EnvFilter;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum LoggingError {
    #[error("failed to create log directory: {0}")]
    DirCreation(#[from] std::io::Error),

    #[error("failed to initialize logging: {0}")]
    InitFailed(String),
}

pub type LoggingResult<T> = Result<T, LoggingError>;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const APP_QUALIFIER: &str = "com.kartix.terminal";
const LOG_DIR_NAME: &str = "logs";

// ---------------------------------------------------------------------------
// Path helper
// ---------------------------------------------------------------------------

/// Returns the default log directory path.
///
/// macOS:  `~/Library/Application Support/com.kartix.terminal/logs/`
/// Linux:  `~/.local/share/com.kartix.terminal/logs/`
/// Windows: `{FOLDERID_RoamingAppData}\com.kartix.terminal\logs\`
pub fn log_dir() -> PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join(APP_QUALIFIER).join(LOG_DIR_NAME)
}

// ---------------------------------------------------------------------------
// Initialization
// ---------------------------------------------------------------------------

/// Initialize the global tracing subscriber with:
/// - A file appender with daily rotation (files kept under the log directory)
/// - JSON-formatted structured output
/// - `RUST_LOG` / `KARTIX_LOG` env-filter for level control
///
/// Call this once at application startup.
pub fn init_logging() -> LoggingResult<()> {
    let dir = log_dir();
    std::fs::create_dir_all(&dir)?;

    // Daily rotation; tracing_appender keeps the 5 most recent files via the
    // file naming scheme.  (True size-based capping is not natively supported
    // by tracing_appender, but daily rotation with the max-log-files feature
    // gives a reasonable approximation.)
    let file_appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("kartix")
        .filename_suffix("log")
        .max_log_files(5)
        .build(&dir)
        .map_err(|e| LoggingError::InitFailed(e.to_string()))?;

    // Build the env-filter, falling back to `info` if nothing is set.
    let env_filter = EnvFilter::try_from_env("KARTIX_LOG")
        .or_else(|_| EnvFilter::try_from_default_env())
        .unwrap_or_else(|_| EnvFilter::new("info"));

    // JSON layer writing to the rolling file.
    let file_layer = fmt::layer()
        .json()
        .with_writer(file_appender)
        .with_target(true)
        .with_thread_ids(true)
        .with_file(true)
        .with_line_number(true);

    // Pretty layer for stderr (useful during development).
    let stderr_layer = fmt::layer().with_writer(std::io::stderr).with_target(true);

    tracing_subscriber::registry()
        .with(env_filter)
        .with(file_layer)
        .with(stderr_layer)
        .try_init()
        .map_err(|e| LoggingError::InitFailed(e.to_string()))?;

    tracing::info!(log_dir = %dir.display(), "logging initialized");

    // Enforce size cap on startup
    enforce_size_cap(&dir);

    Ok(())
}

/// Maximum total size of log files (50 MB).
const MAX_LOG_SIZE_BYTES: u64 = 50 * 1024 * 1024;

/// Delete oldest log files until total size is under the cap.
fn enforce_size_cap(log_dir: &std::path::Path) {
    let entries: Vec<_> = match std::fs::read_dir(log_dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.path()
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.starts_with("kartix") && n.ends_with(".log"))
                    .unwrap_or(false)
            })
            .collect(),
        Err(_) => return,
    };

    // Collect (path, modified, size)
    let mut files: Vec<(PathBuf, std::time::SystemTime, u64)> = entries
        .into_iter()
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            let modified = meta.modified().ok()?;
            Some((e.path(), modified, meta.len()))
        })
        .collect();

    let total_size: u64 = files.iter().map(|(_, _, s)| s).sum();
    if total_size <= MAX_LOG_SIZE_BYTES {
        return;
    }

    // Sort oldest first
    files.sort_by_key(|(_, modified, _)| *modified);

    let mut current_size = total_size;
    for (path, _, size) in &files {
        if current_size <= MAX_LOG_SIZE_BYTES {
            break;
        }
        if std::fs::remove_file(path).is_ok() {
            current_size -= size;
            tracing::debug!(path = %path.display(), "removed old log file to enforce size cap");
        }
    }
}
