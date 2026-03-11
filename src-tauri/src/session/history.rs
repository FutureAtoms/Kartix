// src-tauri/src/session/history.rs
//
// Command history tracking for terminal sessions.
//
// Each command executed in a PTY session is recorded with its metadata
// so it can be searched, replayed, or exported later.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

const UNKNOWN_SESSION_SHELL: &str = "(unknown)";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// A single command execution record.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandRecord {
    /// Unique record identifier (UUID v4).
    pub id: String,
    /// The PTY session this command was executed in.
    pub session_id: String,
    /// The command string as entered by the user.
    pub command: String,
    /// Exit code of the command, if it has finished.
    pub exit_code: Option<i32>,
    /// When the command started executing.
    pub started_at: DateTime<Utc>,
    /// When the command finished executing (None if still running).
    pub ended_at: Option<DateTime<Utc>>,
    /// The working directory at the time the command was executed.
    pub working_dir: String,
}

// ---------------------------------------------------------------------------
// Database-backed API
// ---------------------------------------------------------------------------

/// Ensure the parent `sessions` row exists and reflects the latest known
/// metadata so `command_history` writes do not trip the FK on live sessions.
pub async fn ensure_session_row(
    pool: &SqlitePool,
    session_id: &str,
    working_dir: &str,
    shell: Option<&str>,
    observed_at: DateTime<Utc>,
) -> Result<(), String> {
    let observed_at = observed_at.to_rfc3339();
    let shell = shell.filter(|value| !value.trim().is_empty());

    sqlx::query(
        "INSERT OR IGNORE INTO sessions (id, created_at, last_active, working_dir, shell)
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(session_id)
    .bind(&observed_at)
    .bind(&observed_at)
    .bind(working_dir)
    .bind(shell.unwrap_or(UNKNOWN_SESSION_SHELL))
    .execute(pool)
    .await
    .map_err(|e| format!("failed to ensure session row: {e}"))?;

    match shell {
        Some(shell) => {
            sqlx::query(
                "UPDATE sessions
                 SET last_active = ?, working_dir = ?, shell = ?
                 WHERE id = ?",
            )
            .bind(&observed_at)
            .bind(working_dir)
            .bind(shell)
            .bind(session_id)
            .execute(pool)
            .await
            .map_err(|e| format!("failed to refresh session row: {e}"))?;
        }
        None => {
            sqlx::query(
                "UPDATE sessions
                 SET last_active = ?, working_dir = ?
                 WHERE id = ?",
            )
            .bind(&observed_at)
            .bind(working_dir)
            .bind(session_id)
            .execute(pool)
            .await
            .map_err(|e| format!("failed to refresh session row: {e}"))?;
        }
    }

    Ok(())
}

/// Record a new command execution into the `command_history` table.
pub async fn record_command(pool: &SqlitePool, record: &CommandRecord) -> Result<(), String> {
    let ended_at_str = record.ended_at.map(|dt| dt.to_rfc3339());
    let observed_at = record
        .ended_at
        .as_ref()
        .unwrap_or(&record.started_at)
        .to_owned();

    ensure_session_row(
        pool,
        &record.session_id,
        &record.working_dir,
        None,
        observed_at,
    )
    .await?;

    sqlx::query(
        "INSERT INTO command_history (id, session_id, command, exit_code, started_at, ended_at, working_dir)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&record.id)
    .bind(&record.session_id)
    .bind(&record.command)
    .bind(record.exit_code)
    .bind(record.started_at.to_rfc3339())
    .bind(&ended_at_str)
    .bind(&record.working_dir)
    .execute(pool)
    .await
    .map_err(|e| format!("failed to record command: {e}"))?;

    let redacted_command = crate::logging::redaction::redact_for_log(&record.command);
    tracing::debug!(
        session_id = %record.session_id,
        command = %redacted_command,
        "command recorded"
    );
    Ok(())
}

/// Fetch recent commands for a session, most-recent first.
pub async fn recent_commands(
    pool: &SqlitePool,
    session_id: &str,
    limit: usize,
) -> Result<Vec<CommandRecord>, String> {
    let rows = sqlx::query_as::<
        _,
        (
            String,
            String,
            String,
            Option<i32>,
            String,
            Option<String>,
            String,
        ),
    >(
        "SELECT id, session_id, command, exit_code, started_at, ended_at, working_dir
         FROM command_history
         WHERE session_id = ?
         ORDER BY started_at DESC
         LIMIT ?",
    )
    .bind(session_id)
    .bind(limit as i64)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("failed to fetch recent commands: {e}"))?;

    rows.into_iter()
        .map(|(id, sid, cmd, exit_code, started, ended, wd)| {
            let started_at = DateTime::parse_from_rfc3339(&started)
                .map(|dt| dt.with_timezone(&Utc))
                .map_err(|e| format!("invalid started_at: {e}"))?;
            let ended_at = ended
                .map(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .map(|dt| dt.with_timezone(&Utc))
                        .map_err(|e| format!("invalid ended_at: {e}"))
                })
                .transpose()?;
            Ok(CommandRecord {
                id,
                session_id: sid,
                command: cmd,
                exit_code,
                started_at,
                ended_at,
                working_dir: wd,
            })
        })
        .collect()
}

/// Fetch recent commands across all sessions, most-recent first.
pub async fn recent_commands_all(
    pool: &SqlitePool,
    limit: usize,
) -> Result<Vec<CommandRecord>, String> {
    let rows = sqlx::query_as::<
        _,
        (
            String,
            String,
            String,
            Option<i32>,
            String,
            Option<String>,
            String,
        ),
    >(
        "SELECT id, session_id, command, exit_code, started_at, ended_at, working_dir
         FROM command_history
         ORDER BY started_at DESC
         LIMIT ?",
    )
    .bind(limit as i64)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("failed to fetch recent commands: {e}"))?;

    rows.into_iter()
        .map(|(id, sid, cmd, exit_code, started, ended, wd)| {
            let started_at = DateTime::parse_from_rfc3339(&started)
                .map(|dt| dt.with_timezone(&Utc))
                .map_err(|e| format!("invalid started_at: {e}"))?;
            let ended_at = ended
                .map(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .map(|dt| dt.with_timezone(&Utc))
                        .map_err(|e| format!("invalid ended_at: {e}"))
                })
                .transpose()?;
            Ok(CommandRecord {
                id,
                session_id: sid,
                command: cmd,
                exit_code,
                started_at,
                ended_at,
                working_dir: wd,
            })
        })
        .collect()
}

/// Search command history across all sessions by substring.
pub async fn search_commands(
    pool: &SqlitePool,
    query: &str,
    limit: usize,
) -> Result<Vec<CommandRecord>, String> {
    let pattern = format!("%{query}%");
    let rows = sqlx::query_as::<
        _,
        (
            String,
            String,
            String,
            Option<i32>,
            String,
            Option<String>,
            String,
        ),
    >(
        "SELECT id, session_id, command, exit_code, started_at, ended_at, working_dir
         FROM command_history
         WHERE command LIKE ?
         ORDER BY started_at DESC
         LIMIT ?",
    )
    .bind(&pattern)
    .bind(limit as i64)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("failed to search commands: {e}"))?;

    rows.into_iter()
        .map(|(id, sid, cmd, exit_code, started, ended, wd)| {
            let started_at = DateTime::parse_from_rfc3339(&started)
                .map(|dt| dt.with_timezone(&Utc))
                .map_err(|e| format!("invalid started_at: {e}"))?;
            let ended_at = ended
                .map(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .map(|dt| dt.with_timezone(&Utc))
                        .map_err(|e| format!("invalid ended_at: {e}"))
                })
                .transpose()?;
            Ok(CommandRecord {
                id,
                session_id: sid,
                command: cmd,
                exit_code,
                started_at,
                ended_at,
                working_dir: wd,
            })
        })
        .collect()
}

/// Search command history inside a single session by substring.
pub async fn search_commands_in_session(
    pool: &SqlitePool,
    session_id: &str,
    query: &str,
    limit: usize,
) -> Result<Vec<CommandRecord>, String> {
    let pattern = format!("%{query}%");
    let rows = sqlx::query_as::<
        _,
        (
            String,
            String,
            String,
            Option<i32>,
            String,
            Option<String>,
            String,
        ),
    >(
        "SELECT id, session_id, command, exit_code, started_at, ended_at, working_dir
         FROM command_history
         WHERE session_id = ? AND command LIKE ?
         ORDER BY started_at DESC
         LIMIT ?",
    )
    .bind(session_id)
    .bind(&pattern)
    .bind(limit as i64)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("failed to search commands: {e}"))?;

    rows.into_iter()
        .map(|(id, sid, cmd, exit_code, started, ended, wd)| {
            let started_at = DateTime::parse_from_rfc3339(&started)
                .map(|dt| dt.with_timezone(&Utc))
                .map_err(|e| format!("invalid started_at: {e}"))?;
            let ended_at = ended
                .map(|s| {
                    DateTime::parse_from_rfc3339(&s)
                        .map(|dt| dt.with_timezone(&Utc))
                        .map_err(|e| format!("invalid ended_at: {e}"))
                })
                .transpose()?;
            Ok(CommandRecord {
                id,
                session_id: sid,
                command: cmd,
                exit_code,
                started_at,
                ended_at,
                working_dir: wd,
            })
        })
        .collect()
}

/// Delete all history for a given session.
pub async fn clear_session_history(pool: &SqlitePool, session_id: &str) -> Result<(), String> {
    sqlx::query("DELETE FROM command_history WHERE session_id = ?")
        .bind(session_id)
        .execute(pool)
        .await
        .map_err(|e| format!("failed to clear session history: {e}"))?;

    tracing::debug!(session_id = %session_id, "session history cleared");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use sqlx::sqlite::SqlitePoolOptions;

    async fn test_pool() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("in-memory sqlite should open");

        sqlx::query(
            r#"
            CREATE TABLE sessions (
                id TEXT PRIMARY KEY,
                created_at TEXT NOT NULL,
                last_active TEXT NOT NULL,
                working_dir TEXT NOT NULL,
                shell TEXT NOT NULL
            )
            "#,
        )
        .execute(&pool)
        .await
        .expect("sessions table should be created");

        sqlx::query(
            r#"
            CREATE TABLE command_history (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                command TEXT NOT NULL,
                exit_code INTEGER,
                started_at TEXT NOT NULL,
                ended_at TEXT,
                working_dir TEXT NOT NULL,
                FOREIGN KEY (session_id) REFERENCES sessions(id) ON DELETE CASCADE
            )
            "#,
        )
        .execute(&pool)
        .await
        .expect("command_history table should be created");

        pool
    }

    #[test]
    fn command_record_serializes_with_camel_case_keys() {
        let record = CommandRecord {
            id: "cmd-1".to_string(),
            session_id: "session-1".to_string(),
            command: "cargo test".to_string(),
            exit_code: Some(0),
            started_at: DateTime::parse_from_rfc3339("2026-03-11T10:00:00Z")
                .expect("valid started_at")
                .with_timezone(&Utc),
            ended_at: Some(
                DateTime::parse_from_rfc3339("2026-03-11T10:00:01Z")
                    .expect("valid ended_at")
                    .with_timezone(&Utc),
            ),
            working_dir: "/tmp/project".to_string(),
        };

        let serialized = serde_json::to_value(&record).expect("command record should serialize");

        assert_eq!(
            serialized,
            json!({
                "id": "cmd-1",
                "sessionId": "session-1",
                "command": "cargo test",
                "exitCode": 0,
                "startedAt": "2026-03-11T10:00:00Z",
                "endedAt": "2026-03-11T10:00:01Z",
                "workingDir": "/tmp/project",
            })
        );
    }

    #[tokio::test]
    async fn record_command_backfills_missing_session_row() {
        let pool = test_pool().await;

        record_command(
            &pool,
            &CommandRecord {
                id: "cmd-1".to_string(),
                session_id: "session-1".to_string(),
                command: "pwd".to_string(),
                exit_code: Some(0),
                started_at: Utc::now(),
                ended_at: Some(Utc::now()),
                working_dir: "/tmp/project".to_string(),
            },
        )
        .await
        .expect("recording should succeed without a pre-existing session row");

        let session_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions WHERE id = ?")
            .bind("session-1")
            .fetch_one(&pool)
            .await
            .expect("session row count should be queryable");
        let history_count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM command_history WHERE session_id = ?")
                .bind("session-1")
                .fetch_one(&pool)
                .await
                .expect("history row count should be queryable");

        assert_eq!(session_count, 1);
        assert_eq!(history_count, 1);
    }

    #[tokio::test]
    async fn recent_commands_all_returns_commands_across_sessions() {
        let pool = test_pool().await;
        let first_started_at = Utc::now() - chrono::Duration::minutes(2);
        let second_started_at = Utc::now();

        record_command(
            &pool,
            &CommandRecord {
                id: "cmd-1".to_string(),
                session_id: "session-1".to_string(),
                command: "pwd".to_string(),
                exit_code: Some(0),
                started_at: first_started_at,
                ended_at: Some(first_started_at),
                working_dir: "/tmp/one".to_string(),
            },
        )
        .await
        .expect("recording first command should succeed");

        record_command(
            &pool,
            &CommandRecord {
                id: "cmd-2".to_string(),
                session_id: "session-2".to_string(),
                command: "ls".to_string(),
                exit_code: Some(0),
                started_at: second_started_at,
                ended_at: Some(second_started_at),
                working_dir: "/tmp/two".to_string(),
            },
        )
        .await
        .expect("recording second command should succeed");

        let commands = recent_commands_all(&pool, 8)
            .await
            .expect("recent commands across sessions should load");
        assert_eq!(commands.len(), 2);
        assert_eq!(commands[0].session_id, "session-2");
        assert_eq!(commands[1].session_id, "session-1");
    }

    #[tokio::test]
    async fn search_commands_in_session_scopes_to_requested_session() {
        let pool = test_pool().await;

        record_command(
            &pool,
            &CommandRecord {
                id: "cmd-1".to_string(),
                session_id: "session-1".to_string(),
                command: "git status".to_string(),
                exit_code: Some(0),
                started_at: Utc::now(),
                ended_at: Some(Utc::now()),
                working_dir: "/tmp/one".to_string(),
            },
        )
        .await
        .expect("recording first command should succeed");

        record_command(
            &pool,
            &CommandRecord {
                id: "cmd-2".to_string(),
                session_id: "session-2".to_string(),
                command: "git status".to_string(),
                exit_code: Some(0),
                started_at: Utc::now(),
                ended_at: Some(Utc::now()),
                working_dir: "/tmp/two".to_string(),
            },
        )
        .await
        .expect("recording second command should succeed");

        let commands = search_commands_in_session(&pool, "session-1", "git", 8)
            .await
            .expect("scoped search should load");
        assert_eq!(commands.len(), 1);
        assert_eq!(commands[0].session_id, "session-1");
    }
}
