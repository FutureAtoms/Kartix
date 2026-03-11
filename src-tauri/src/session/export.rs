// src-tauri/src/session/export.rs
//
// Session export: convert persisted terminal session history into portable
// formats for handoff, documentation, or archival.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use std::path::Path;

use super::history::CommandRecord;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Markdown,
    PlainText,
    Json,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportMetadata {
    pub session_id: String,
    pub started_at: DateTime<Utc>,
    pub exported_at: DateTime<Utc>,
    pub shell: String,
    pub working_dir: String,
    pub command_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub format: ExportFormat,
    pub metadata: ExportMetadata,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionExportDocument {
    metadata: ExportMetadata,
    commands: Vec<CommandRecord>,
}

async fn load_session_metadata(
    pool: &SqlitePool,
    session_id: &str,
) -> Result<(String, DateTime<Utc>, String, String), String> {
    let row = sqlx::query_as::<_, (String, String, String, String)>(
        "SELECT id, created_at, shell, working_dir
         FROM sessions
         WHERE id = ?",
    )
    .bind(session_id)
    .fetch_optional(pool)
    .await
    .map_err(|e| format!("failed to load session metadata: {e}"))?
    .ok_or_else(|| format!("Session `{session_id}` has no persisted history metadata"))?;

    let started_at = DateTime::parse_from_rfc3339(&row.1)
        .map(|dt| dt.with_timezone(&Utc))
        .map_err(|e| format!("invalid session created_at: {e}"))?;

    Ok((row.0, started_at, row.2, row.3))
}

async fn load_session_commands(
    pool: &SqlitePool,
    session_id: &str,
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
         ORDER BY started_at ASC",
    )
    .bind(session_id)
    .fetch_all(pool)
    .await
    .map_err(|e| format!("failed to load session commands: {e}"))?;

    rows.into_iter()
        .map(|(id, sid, cmd, exit_code, started, ended, wd)| {
            let started_at = DateTime::parse_from_rfc3339(&started)
                .map(|dt| dt.with_timezone(&Utc))
                .map_err(|e| format!("invalid started_at: {e}"))?;
            let ended_at = ended
                .map(|value| {
                    DateTime::parse_from_rfc3339(&value)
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

fn format_duration(record: &CommandRecord) -> String {
    match record.ended_at {
        Some(ended_at) => {
            let duration = ended_at - record.started_at;
            format!("{} ms", duration.num_milliseconds())
        }
        None => "running".to_string(),
    }
}

fn render_markdown(metadata: &ExportMetadata, commands: &[CommandRecord]) -> String {
    let mut out = String::new();
    out.push_str("# Kartix Session Export\n\n");
    out.push_str(&format!("- Session: `{}`\n", metadata.session_id));
    out.push_str(&format!(
        "- Started: `{}`\n",
        metadata.started_at.to_rfc3339()
    ));
    out.push_str(&format!(
        "- Exported: `{}`\n",
        metadata.exported_at.to_rfc3339()
    ));
    out.push_str(&format!("- Shell: `{}`\n", metadata.shell));
    out.push_str(&format!(
        "- Working directory: `{}`\n",
        metadata.working_dir
    ));
    out.push_str(&format!("- Commands: `{}`\n\n", metadata.command_count));
    out.push_str("## Command Timeline\n\n");

    if commands.is_empty() {
        out.push_str("_No persisted commands recorded for this session._\n");
        return out;
    }

    for (index, record) in commands.iter().enumerate() {
        out.push_str(&format!("### {}. `{}`\n", index + 1, record.command));
        out.push_str(&format!(
            "- Started: `{}`\n",
            record.started_at.to_rfc3339()
        ));
        out.push_str(&format!(
            "- Ended: `{}`\n",
            record
                .ended_at
                .map(|value| value.to_rfc3339())
                .unwrap_or_else(|| "running".to_string())
        ));
        out.push_str(&format!("- Duration: `{}`\n", format_duration(record)));
        out.push_str(&format!(
            "- Exit code: `{}`\n",
            record
                .exit_code
                .map(|value| value.to_string())
                .unwrap_or_else(|| "n/a".to_string())
        ));
        out.push_str(&format!(
            "- Working directory: `{}`\n\n",
            record.working_dir
        ));
        out.push_str("```sh\n");
        out.push_str(&record.command);
        out.push_str("\n```\n\n");
    }

    out
}

fn render_plain_text(metadata: &ExportMetadata, commands: &[CommandRecord]) -> String {
    let mut lines = vec![
        format!("Kartix Session Export"),
        format!("Session: {}", metadata.session_id),
        format!("Started: {}", metadata.started_at.to_rfc3339()),
        format!("Exported: {}", metadata.exported_at.to_rfc3339()),
        format!("Shell: {}", metadata.shell),
        format!("Working directory: {}", metadata.working_dir),
        format!("Commands: {}", metadata.command_count),
        String::new(),
    ];

    if commands.is_empty() {
        lines.push("No persisted commands recorded for this session.".to_string());
        return lines.join("\n");
    }

    lines.push("Command Timeline:".to_string());
    for record in commands {
        lines.push(format!(
            "[{}] cwd={} exit={} duration={} {}",
            record.started_at.to_rfc3339(),
            record.working_dir,
            record
                .exit_code
                .map(|value| value.to_string())
                .unwrap_or_else(|| "n/a".to_string()),
            format_duration(record),
            record.command
        ));
    }

    lines.join("\n")
}

pub async fn export_session(
    pool: &SqlitePool,
    session_id: &str,
    format: ExportFormat,
) -> Result<ExportResult, String> {
    let (session_id, started_at, shell, working_dir) =
        load_session_metadata(pool, session_id).await?;
    let commands = load_session_commands(pool, &session_id).await?;
    let metadata = ExportMetadata {
        session_id,
        started_at,
        exported_at: Utc::now(),
        shell,
        working_dir,
        command_count: commands.len(),
    };

    let content = match format {
        ExportFormat::Markdown => render_markdown(&metadata, &commands),
        ExportFormat::PlainText => render_plain_text(&metadata, &commands),
        ExportFormat::Json => serde_json::to_string_pretty(&SessionExportDocument {
            metadata: metadata.clone(),
            commands,
        })
        .map_err(|e| format!("failed to serialize session export: {e}"))?,
    };

    Ok(ExportResult {
        format,
        metadata,
        content,
    })
}

pub async fn export_session_to_file(
    pool: &SqlitePool,
    session_id: &str,
    format: ExportFormat,
    path: &Path,
) -> Result<(), String> {
    let export = export_session(pool, session_id, format).await?;
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await.map_err(|e| {
            format!(
                "failed to create export directory {}: {e}",
                parent.display()
            )
        })?;
    }
    tokio::fs::write(path, export.content)
        .await
        .map_err(|e| format!("failed to write session export {}: {e}", path.display()))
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

    async fn seed_session(pool: &SqlitePool) {
        let created_at = Utc::now() - chrono::Duration::minutes(5);
        sqlx::query(
            "INSERT INTO sessions (id, created_at, last_active, working_dir, shell)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind("session-1")
        .bind(created_at.to_rfc3339())
        .bind(created_at.to_rfc3339())
        .bind("/tmp/project")
        .bind("/bin/zsh")
        .execute(pool)
        .await
        .expect("session insert should succeed");

        sqlx::query(
            "INSERT INTO command_history (id, session_id, command, exit_code, started_at, ended_at, working_dir)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind("cmd-1")
        .bind("session-1")
        .bind("cargo test")
        .bind(0)
        .bind(created_at.to_rfc3339())
        .bind(Utc::now().to_rfc3339())
        .bind("/tmp/project")
        .execute(pool)
        .await
        .expect("history insert should succeed");
    }

    #[test]
    fn export_result_serializes_with_camel_case_keys() {
        let result = ExportResult {
            format: ExportFormat::Json,
            metadata: ExportMetadata {
                session_id: "session-1".to_string(),
                started_at: DateTime::parse_from_rfc3339("2026-03-11T10:00:00Z")
                    .expect("valid started_at")
                    .with_timezone(&Utc),
                exported_at: DateTime::parse_from_rfc3339("2026-03-11T10:05:00Z")
                    .expect("valid exported_at")
                    .with_timezone(&Utc),
                shell: "/bin/zsh".to_string(),
                working_dir: "/tmp/project".to_string(),
                command_count: 1,
            },
            content: "{}".to_string(),
        };

        let serialized = serde_json::to_value(&result).expect("export result should serialize");

        assert_eq!(
            serialized,
            json!({
                "format": "json",
                "metadata": {
                    "sessionId": "session-1",
                    "startedAt": "2026-03-11T10:00:00Z",
                    "exportedAt": "2026-03-11T10:05:00Z",
                    "shell": "/bin/zsh",
                    "workingDir": "/tmp/project",
                    "commandCount": 1,
                },
                "content": "{}",
            })
        );
    }

    #[tokio::test]
    async fn export_session_renders_markdown_timeline() {
        let pool = test_pool().await;
        seed_session(&pool).await;

        let export = export_session(&pool, "session-1", ExportFormat::Markdown)
            .await
            .expect("markdown export should succeed");

        assert_eq!(export.format, ExportFormat::Markdown);
        assert!(export.content.contains("# Kartix Session Export"));
        assert!(export.content.contains("cargo test"));
        assert!(export.content.contains("Command Timeline"));
    }

    #[tokio::test]
    async fn export_session_renders_json_document() {
        let pool = test_pool().await;
        seed_session(&pool).await;

        let export = export_session(&pool, "session-1", ExportFormat::Json)
            .await
            .expect("json export should succeed");

        let document: SessionExportDocument =
            serde_json::from_str(&export.content).expect("json export should parse");
        assert_eq!(document.metadata.session_id, "session-1");
        assert_eq!(document.commands.len(), 1);
        assert_eq!(document.commands[0].command, "cargo test");
    }

    #[tokio::test]
    async fn export_session_rejects_unknown_session() {
        let pool = test_pool().await;
        let error = export_session(&pool, "missing", ExportFormat::PlainText)
            .await
            .expect_err("missing session should fail");
        assert!(error.contains("missing"));
    }
}
