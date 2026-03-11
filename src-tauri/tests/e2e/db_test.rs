// tests/e2e/db_test.rs
//
// End-to-end tests for the SQLite persistence layer:
// - Database path resolution
// - Init + migration
// - CRUD on sessions, command_history, tab_state, app_state tables

use kartix_lib::db;
use serial_test::serial;
use sqlx::Row;

// =========================================================================
// Path resolution
// =========================================================================

#[test]
#[serial]
fn db_path_contains_app_qualifier() {
    let path = db::db_path();
    let path_str = path.to_string_lossy();
    assert!(
        path_str.contains("com.kartix.terminal"),
        "db path should contain app qualifier: {path_str}"
    );
    assert!(
        path_str.ends_with("kartix.db"),
        "db path should end with kartix.db: {path_str}"
    );
}

// =========================================================================
// Init + migration
// =========================================================================

#[tokio::test]
#[serial]
async fn init_db_creates_pool_and_tables() {
    let pool = db::init_db().await.expect("init_db should succeed");

    // Verify all four tables exist by querying sqlite_master
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' AND name != '_sqlx_migrations' ORDER BY name",
    )
    .fetch_all(&pool)
    .await
    .expect("should query sqlite_master");

    assert!(
        tables.contains(&"sessions".to_string()),
        "sessions table should exist, got: {tables:?}"
    );
    assert!(
        tables.contains(&"command_history".to_string()),
        "command_history table should exist"
    );
    assert!(
        tables.contains(&"tab_state".to_string()),
        "tab_state table should exist"
    );
    assert!(
        tables.contains(&"app_state".to_string()),
        "app_state table should exist"
    );
}

// =========================================================================
// CRUD: sessions table
// =========================================================================

#[tokio::test]
#[serial]
async fn sessions_insert_and_query() {
    let pool = db::init_db().await.unwrap();

    // Insert a test session
    sqlx::query(
        "INSERT OR REPLACE INTO sessions (id, created_at, last_active, working_dir, shell) VALUES (?, ?, ?, ?, ?)",
    )
    .bind("test-session-001")
    .bind("2026-03-09T10:00:00Z")
    .bind("2026-03-09T10:05:00Z")
    .bind("/tmp")
    .bind("/bin/zsh")
    .execute(&pool)
    .await
    .expect("insert should succeed");

    // Query it back
    let row = sqlx::query("SELECT id, working_dir, shell FROM sessions WHERE id = ?")
        .bind("test-session-001")
        .fetch_one(&pool)
        .await
        .expect("should find the session");

    let id: String = row.get("id");
    let working_dir: String = row.get("working_dir");
    let shell: String = row.get("shell");

    assert_eq!(id, "test-session-001");
    assert_eq!(working_dir, "/tmp");
    assert_eq!(shell, "/bin/zsh");

    // Cleanup
    sqlx::query("DELETE FROM sessions WHERE id = ?")
        .bind("test-session-001")
        .execute(&pool)
        .await
        .unwrap();
}

// =========================================================================
// CRUD: command_history table
// =========================================================================

#[tokio::test]
#[serial]
async fn command_history_insert_and_query() {
    let pool = db::init_db().await.unwrap();

    // Need a parent session first (FK constraint)
    sqlx::query(
        "INSERT OR REPLACE INTO sessions (id, created_at, last_active, working_dir, shell) VALUES (?, ?, ?, ?, ?)",
    )
    .bind("test-session-hist")
    .bind("2026-03-09T10:00:00Z")
    .bind("2026-03-09T10:05:00Z")
    .bind("/tmp")
    .bind("/bin/zsh")
    .execute(&pool)
    .await
    .unwrap();

    // Insert command
    sqlx::query(
        "INSERT OR REPLACE INTO command_history (id, session_id, command, exit_code, started_at, working_dir) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind("cmd-001")
    .bind("test-session-hist")
    .bind("ls -la")
    .bind(0i32)
    .bind("2026-03-09T10:01:00Z")
    .bind("/tmp")
    .execute(&pool)
    .await
    .expect("insert command should succeed");

    // Query it back
    let row = sqlx::query("SELECT command, exit_code FROM command_history WHERE id = ?")
        .bind("cmd-001")
        .fetch_one(&pool)
        .await
        .unwrap();

    let command: String = row.get("command");
    let exit_code: i32 = row.get("exit_code");

    assert_eq!(command, "ls -la");
    assert_eq!(exit_code, 0);

    // Cleanup (cascade should handle command_history)
    sqlx::query("DELETE FROM command_history WHERE id = ?")
        .bind("cmd-001")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("DELETE FROM sessions WHERE id = ?")
        .bind("test-session-hist")
        .execute(&pool)
        .await
        .unwrap();
}

// =========================================================================
// CRUD: tab_state table
// =========================================================================

#[tokio::test]
#[serial]
async fn tab_state_insert_and_query() {
    let pool = db::init_db().await.unwrap();

    sqlx::query(
        "INSERT OR REPLACE INTO tab_state (id, position, working_dir, is_active, split_layout) VALUES (?, ?, ?, ?, ?)",
    )
    .bind("tab-001")
    .bind(0i32)
    .bind("/Users/test")
    .bind(true)
    .bind(serde_json::json!(null).to_string())
    .execute(&pool)
    .await
    .expect("insert tab should succeed");

    let row = sqlx::query("SELECT position, is_active FROM tab_state WHERE id = ?")
        .bind("tab-001")
        .fetch_one(&pool)
        .await
        .unwrap();

    let position: i32 = row.get("position");
    let is_active: bool = row.get("is_active");

    assert_eq!(position, 0);
    assert!(is_active);

    // Cleanup
    sqlx::query("DELETE FROM tab_state WHERE id = ?")
        .bind("tab-001")
        .execute(&pool)
        .await
        .unwrap();
}

// =========================================================================
// CRUD: app_state table
// =========================================================================

#[tokio::test]
#[serial]
async fn app_state_key_value_roundtrip() {
    let pool = db::init_db().await.unwrap();

    // Insert
    sqlx::query("INSERT OR REPLACE INTO app_state (key, value) VALUES (?, ?)")
        .bind("test_theme")
        .bind("dark")
        .execute(&pool)
        .await
        .expect("insert app_state should succeed");

    // Read
    let row = sqlx::query("SELECT value FROM app_state WHERE key = ?")
        .bind("test_theme")
        .fetch_one(&pool)
        .await
        .unwrap();

    let value: String = row.get("value");
    assert_eq!(value, "dark");

    // Update
    sqlx::query("INSERT OR REPLACE INTO app_state (key, value) VALUES (?, ?)")
        .bind("test_theme")
        .bind("light")
        .execute(&pool)
        .await
        .unwrap();

    let row = sqlx::query("SELECT value FROM app_state WHERE key = ?")
        .bind("test_theme")
        .fetch_one(&pool)
        .await
        .unwrap();

    let value: String = row.get("value");
    assert_eq!(value, "light");

    // Delete
    sqlx::query("DELETE FROM app_state WHERE key = ?")
        .bind("test_theme")
        .execute(&pool)
        .await
        .unwrap();

    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM app_state WHERE key = ?")
        .bind("test_theme")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
}

// =========================================================================
// Command history module API
// =========================================================================

#[tokio::test]
#[serial]
async fn command_history_api_record_and_recent() {
    use chrono::Utc;
    use kartix_lib::session::history;

    let pool = db::init_db().await.unwrap();

    // Record two commands via the API with distinct timestamps
    let earlier = chrono::DateTime::parse_from_rfc3339("2026-03-10T10:00:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let later = chrono::DateTime::parse_from_rfc3339("2026-03-10T10:01:00Z")
        .unwrap()
        .with_timezone(&Utc);
    let record1 = history::CommandRecord {
        id: "api-cmd-1".to_string(),
        session_id: "api-hist-session".to_string(),
        command: "cargo build".to_string(),
        exit_code: Some(0),
        started_at: earlier,
        ended_at: Some(earlier),
        working_dir: "/tmp/project".to_string(),
    };
    let record2 = history::CommandRecord {
        id: "api-cmd-2".to_string(),
        session_id: "api-hist-session".to_string(),
        command: "cargo test --all".to_string(),
        exit_code: Some(1),
        started_at: later,
        ended_at: None,
        working_dir: "/tmp/project".to_string(),
    };

    history::record_command(&pool, &record1)
        .await
        .expect("should record command 1");
    history::record_command(&pool, &record2)
        .await
        .expect("should record command 2");

    let session_row = sqlx::query("SELECT working_dir, shell FROM sessions WHERE id = ?")
        .bind("api-hist-session")
        .fetch_one(&pool)
        .await
        .expect("history API should ensure the parent session row");

    let working_dir: String = session_row.get("working_dir");
    let shell: String = session_row.get("shell");
    assert_eq!(working_dir, "/tmp/project");
    assert!(
        !shell.trim().is_empty(),
        "history API should persist a non-empty session shell placeholder"
    );

    // Query recent commands
    let recent = history::recent_commands(&pool, "api-hist-session", 10)
        .await
        .expect("should fetch recent commands");

    assert_eq!(recent.len(), 2, "should have 2 commands");
    // Most-recent first
    assert_eq!(recent[0].command, "cargo test --all");
    assert_eq!(recent[0].exit_code, Some(1));
    assert_eq!(recent[1].command, "cargo build");
    assert_eq!(recent[1].exit_code, Some(0));

    // Search
    let found = history::search_commands(&pool, "cargo test", 10)
        .await
        .expect("search should work");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].command, "cargo test --all");

    // Clear
    history::clear_session_history(&pool, "api-hist-session")
        .await
        .expect("clear should work");
    let after_clear = history::recent_commands(&pool, "api-hist-session", 10)
        .await
        .expect("should fetch after clear");
    assert!(after_clear.is_empty(), "should be empty after clear");

    // Cleanup
    sqlx::query("DELETE FROM sessions WHERE id = ?")
        .bind("api-hist-session")
        .execute(&pool)
        .await
        .unwrap();
}

// =========================================================================
// Re-init is idempotent
// =========================================================================

#[tokio::test]
#[serial]
async fn init_db_is_idempotent() {
    let pool1 = db::init_db().await.expect("first init should succeed");
    drop(pool1);

    let pool2 = db::init_db().await.expect("second init should succeed");

    // Should still have the tables
    let count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name = 'sessions'",
    )
    .fetch_one(&pool2)
    .await
    .unwrap();

    assert_eq!(count, 1, "sessions table should exist after re-init");
}
