-- 003_workflow_runs.sql
-- Local workflow orchestration state for sequential and parallel provider runs.

CREATE TABLE IF NOT EXISTS workflow_runs (
    id            TEXT PRIMARY KEY,
    prompt        TEXT NOT NULL,
    session_id    TEXT,
    cwd           TEXT NOT NULL,
    status        TEXT NOT NULL,
    started_at    TEXT NOT NULL,
    ended_at      TEXT,
    error         TEXT
);

CREATE TABLE IF NOT EXISTS workflow_steps (
    id               TEXT PRIMARY KEY,
    workflow_run_id  TEXT NOT NULL,
    stage_id         TEXT NOT NULL,
    stage_index      INTEGER NOT NULL,
    step_id          TEXT NOT NULL,
    step_index       INTEGER NOT NULL,
    provider_id      TEXT NOT NULL,
    execution_mode   TEXT NOT NULL,
    prompt_template  TEXT NOT NULL,
    resolved_prompt  TEXT,
    status           TEXT NOT NULL,
    output_summary   TEXT,
    started_at       TEXT,
    ended_at         TEXT,
    error            TEXT,
    agent_run_id     TEXT,
    FOREIGN KEY (workflow_run_id) REFERENCES workflow_runs(id) ON DELETE CASCADE,
    FOREIGN KEY (agent_run_id) REFERENCES agent_runs(id) ON DELETE SET NULL
);

CREATE INDEX IF NOT EXISTS idx_workflow_runs_started_at
    ON workflow_runs(started_at DESC);

CREATE INDEX IF NOT EXISTS idx_workflow_steps_run_order
    ON workflow_steps(workflow_run_id, stage_index, step_index);
