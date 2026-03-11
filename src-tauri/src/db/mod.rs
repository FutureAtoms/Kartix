// src-tauri/src/db/mod.rs
//
// SQLite database initialization and connection pool management.

use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::path::PathBuf;
use std::str::FromStr;
use thiserror::Error;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Error)]
pub enum DbError {
    #[error("database error: {0}")]
    Sqlx(#[from] sqlx::Error),

    #[error("migration error: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),

    #[error("failed to create database directory: {0}")]
    DirCreation(#[from] std::io::Error),
}

pub type DbResult<T> = Result<T, DbError>;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const APP_QUALIFIER: &str = "com.kartix.terminal";
const DB_FILENAME: &str = "kartix.db";

// ---------------------------------------------------------------------------
// Path helper
// ---------------------------------------------------------------------------

/// Returns the default database file path.
///
/// macOS:  `~/Library/Application Support/com.kartix.terminal/kartix.db`
/// Linux:  `~/.local/share/com.kartix.terminal/kartix.db`
/// Windows: `{FOLDERID_RoamingAppData}\com.kartix.terminal\kartix.db`
pub fn db_path() -> PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join(APP_QUALIFIER).join(DB_FILENAME)
}

// ---------------------------------------------------------------------------
// Initialization
// ---------------------------------------------------------------------------

/// Create (or open) the SQLite database and run all pending migrations.
///
/// Returns a connection pool ready for use.
pub async fn init_db() -> DbResult<SqlitePool> {
    let path = db_path();

    // Ensure parent directory exists.
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    let db_url = format!("sqlite:{}?mode=rwc", path.display());

    let connect_options = SqliteConnectOptions::from_str(&db_url)?
        .create_if_missing(true)
        .journal_mode(sqlx::sqlite::SqliteJournalMode::Wal);

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(connect_options)
        .await?;

    // Run embedded migrations.
    sqlx::migrate!("src/db/migrations").run(&pool).await?;

    tracing::info!(path = %path.display(), "database initialized");

    Ok(pool)
}
