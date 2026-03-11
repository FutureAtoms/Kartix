-- 002_agent_runs.sql
-- Durable agent operator history for Kartix.

CREATE TABLE IF NOT EXISTS agent_runs (
    id              TEXT PRIMARY KEY,
    provider_id     TEXT NOT NULL,
    session_id      TEXT,
    prompt          TEXT NOT NULL,
    status          TEXT NOT NULL,
    approval_mode   TEXT NOT NULL,
    cwd             TEXT NOT NULL,
    started_at      TEXT NOT NULL,
    ended_at        TEXT,
    exit_code       INTEGER,
    error           TEXT
);

CREATE TABLE IF NOT EXISTS agent_events (
    id              TEXT PRIMARY KEY,
    run_id          TEXT NOT NULL,
    provider_id     TEXT NOT NULL,
    seq             INTEGER NOT NULL,
    event_type      TEXT NOT NULL,
    stream          TEXT NOT NULL,
    text            TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    FOREIGN KEY (run_id) REFERENCES agent_runs(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_agent_runs_started_at
    ON agent_runs(started_at DESC);

CREATE INDEX IF NOT EXISTS idx_agent_events_run_seq
    ON agent_events(run_id, seq);
