-- 001_initial.sql
-- Initial database schema for Kartix terminal.

-- Active and historical terminal sessions.
CREATE TABLE IF NOT EXISTS sessions (
    id            TEXT PRIMARY KEY,
    created_at    TEXT NOT NULL,
    last_active   TEXT NOT NULL,
    working_dir   TEXT NOT NULL,
    shell         TEXT NOT NULL
);

-- Per-session command history.
CREATE TABLE IF NOT EXISTS command_history (
    id            TEXT PRIMARY KEY,
    session_id    TEXT NOT NULL,
    command       TEXT NOT NULL,
    exit_code     INTEGER,
    started_at    TEXT NOT NULL,
    ended_at      TEXT,
    working_dir   TEXT NOT NULL,
    FOREIGN KEY (session_id) REFERENCES sessions(id) ON DELETE CASCADE
);

-- Current tab layout state (persisted for crash recovery).
CREATE TABLE IF NOT EXISTS tab_state (
    id            TEXT PRIMARY KEY,
    position      INTEGER NOT NULL,
    working_dir   TEXT NOT NULL,
    is_active     BOOLEAN NOT NULL DEFAULT 0,
    split_layout  TEXT
);

-- Generic key-value store for misc app state.
CREATE TABLE IF NOT EXISTS app_state (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
