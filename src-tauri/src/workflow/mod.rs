use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqlitePool};
use tokio::task::JoinSet;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowStageExecution {
    Sequential,
    Parallel,
}

impl WorkflowStageExecution {
    fn as_str(&self) -> &'static str {
        match self {
            Self::Sequential => "sequential",
            Self::Parallel => "parallel",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowStepRequest {
    pub id: String,
    pub provider_id: String,
    pub prompt_template: String,
    pub approval_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowStageRequest {
    pub id: String,
    pub execution: WorkflowStageExecution,
    pub steps: Vec<WorkflowStepRequest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowRunRequest {
    pub prompt: String,
    pub session_id: Option<String>,
    pub working_dir: Option<String>,
    pub stages: Vec<WorkflowStageRequest>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowRunSummary {
    pub run_id: String,
    pub prompt: String,
    pub session_id: Option<String>,
    pub cwd: String,
    pub status: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowStepSummary {
    pub id: String,
    pub workflow_run_id: String,
    pub stage_id: String,
    pub stage_index: i64,
    pub step_id: String,
    pub step_index: i64,
    pub provider_id: String,
    pub execution_mode: String,
    pub prompt_template: String,
    pub resolved_prompt: Option<String>,
    pub status: String,
    pub output_summary: Option<String>,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    pub error: Option<String>,
    pub agent_run_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct WorkflowStepRunRequest {
    pub workflow_run_id: String,
    pub stage_id: String,
    pub stage_index: usize,
    pub step_id: String,
    pub step_index: usize,
    pub provider_id: String,
    pub prompt: String,
    pub session_id: Option<String>,
    pub working_dir: Option<String>,
    pub approval_mode: Option<String>,
}

#[derive(Debug, Clone)]
pub struct WorkflowStepRunResult {
    pub output: String,
    pub agent_run_id: Option<String>,
}

#[async_trait]
pub trait WorkflowStepRunner: Send + Sync {
    async fn run_step(
        &self,
        request: WorkflowStepRunRequest,
    ) -> Result<WorkflowStepRunResult, String>;
}

#[derive(Clone)]
struct PreparedStep {
    row_id: String,
    stage_id: String,
    stage_index: usize,
    step_index: usize,
    execution: WorkflowStageExecution,
    definition: WorkflowStepRequest,
}

#[derive(Clone)]
struct CompletedStep {
    step_id: String,
    provider_id: String,
    output: String,
}

pub async fn execute_workflow(
    db_pool: Option<SqlitePool>,
    runner: Arc<dyn WorkflowStepRunner>,
    request: WorkflowRunRequest,
) -> Result<WorkflowRunSummary, String> {
    validate_request(&request)?;

    let cwd = resolve_working_dir(request.working_dir.as_deref())?;
    let started_at = Utc::now().to_rfc3339();
    let run_id = Uuid::new_v4().to_string();
    let mut summary = WorkflowRunSummary {
        run_id: run_id.clone(),
        prompt: request.prompt.clone(),
        session_id: request.session_id.clone(),
        cwd: cwd.display().to_string(),
        status: "running".to_string(),
        started_at: started_at.clone(),
        ended_at: None,
        error: None,
    };

    insert_workflow_run(db_pool.as_ref(), &summary).await?;
    let prepared_steps = prepare_and_persist_steps(db_pool.as_ref(), &run_id, &request).await?;

    let mut previous_stage_output = String::new();
    let mut all_stage_outputs: Vec<String> = Vec::new();

    for stage in &request.stages {
        let stage_steps = prepared_steps
            .iter()
            .filter(|step| step.stage_id == stage.id)
            .cloned()
            .collect::<Vec<_>>();

        let stage_result = match stage.execution {
            WorkflowStageExecution::Sequential => {
                run_sequential_stage(
                    db_pool.clone(),
                    runner.clone(),
                    &run_id,
                    &request,
                    &cwd,
                    &previous_stage_output,
                    &all_stage_outputs,
                    stage_steps,
                )
                .await
            }
            WorkflowStageExecution::Parallel => {
                run_parallel_stage(
                    db_pool.clone(),
                    runner.clone(),
                    &run_id,
                    &request,
                    &cwd,
                    &previous_stage_output,
                    &all_stage_outputs,
                    stage_steps,
                )
                .await
            }
        };

        match stage_result {
            Ok(completed_steps) => {
                let handoff = format_stage_handoff(&stage.id, &completed_steps);
                previous_stage_output = handoff.clone();
                all_stage_outputs.push(handoff);
            }
            Err(error) => {
                mark_pending_steps_skipped(db_pool.as_ref(), &run_id).await?;
                summary.status = "failed".to_string();
                summary.ended_at = Some(Utc::now().to_rfc3339());
                summary.error = Some(error.clone());
                update_workflow_run_completion(
                    db_pool.as_ref(),
                    &run_id,
                    &summary.status,
                    summary.ended_at.as_deref(),
                    summary.error.as_deref(),
                )
                .await?;
                return Err(error);
            }
        }
    }

    summary.status = "completed".to_string();
    summary.ended_at = Some(Utc::now().to_rfc3339());
    update_workflow_run_completion(
        db_pool.as_ref(),
        &run_id,
        &summary.status,
        summary.ended_at.as_deref(),
        None,
    )
    .await?;

    Ok(summary)
}

#[allow(clippy::too_many_arguments)]
async fn run_sequential_stage(
    db_pool: Option<SqlitePool>,
    runner: Arc<dyn WorkflowStepRunner>,
    run_id: &str,
    request: &WorkflowRunRequest,
    cwd: &std::path::Path,
    previous_stage_output: &str,
    all_stage_outputs: &[String],
    stage_steps: Vec<PreparedStep>,
) -> Result<Vec<CompletedStep>, String> {
    let mut completed = Vec::with_capacity(stage_steps.len());
    let mut previous_step_output = String::new();

    for step in stage_steps {
        let resolved_prompt = render_prompt(
            &step.definition.prompt_template,
            &request.prompt,
            previous_stage_output,
            &all_stage_outputs.join("\n\n"),
            &previous_step_output,
        );

        let started_at = Utc::now().to_rfc3339();
        update_workflow_step_started(
            db_pool.as_ref(),
            &step.row_id,
            &resolved_prompt,
            &started_at,
        )
        .await?;

        let result = runner
            .run_step(WorkflowStepRunRequest {
                workflow_run_id: run_id.to_string(),
                stage_id: step.stage_id.clone(),
                stage_index: step.stage_index,
                step_id: step.definition.id.clone(),
                step_index: step.step_index,
                provider_id: step.definition.provider_id.clone(),
                prompt: resolved_prompt,
                session_id: request.session_id.clone(),
                working_dir: Some(cwd.display().to_string()),
                approval_mode: step.definition.approval_mode.clone(),
            })
            .await;

        match result {
            Ok(result) => {
                let ended_at = Utc::now().to_rfc3339();
                update_workflow_step_completed(
                    db_pool.as_ref(),
                    &step.row_id,
                    &result.output,
                    result.agent_run_id.as_deref(),
                    &ended_at,
                )
                .await?;
                previous_step_output = result.output.clone();
                completed.push(CompletedStep {
                    step_id: step.definition.id,
                    provider_id: step.definition.provider_id,
                    output: result.output,
                });
            }
            Err(error) => {
                let ended_at = Utc::now().to_rfc3339();
                update_workflow_step_failed(db_pool.as_ref(), &step.row_id, &error, &ended_at)
                    .await?;
                return Err(error);
            }
        }
    }

    Ok(completed)
}

#[allow(clippy::too_many_arguments)]
async fn run_parallel_stage(
    db_pool: Option<SqlitePool>,
    runner: Arc<dyn WorkflowStepRunner>,
    run_id: &str,
    request: &WorkflowRunRequest,
    cwd: &std::path::Path,
    previous_stage_output: &str,
    all_stage_outputs: &[String],
    stage_steps: Vec<PreparedStep>,
) -> Result<Vec<CompletedStep>, String> {
    let all_stage_output = all_stage_outputs.join("\n\n");
    let mut join_set = JoinSet::new();

    for step in &stage_steps {
        let resolved_prompt = render_prompt(
            &step.definition.prompt_template,
            &request.prompt,
            previous_stage_output,
            &all_stage_output,
            "",
        );
        let started_at = Utc::now().to_rfc3339();
        update_workflow_step_started(
            db_pool.as_ref(),
            &step.row_id,
            &resolved_prompt,
            &started_at,
        )
        .await?;

        let runner = runner.clone();
        let step = step.clone();
        let request = request.clone();
        let cwd = cwd.display().to_string();
        let run_id = run_id.to_string();
        join_set.spawn(async move {
            let result = runner
                .run_step(WorkflowStepRunRequest {
                    workflow_run_id: run_id,
                    stage_id: step.stage_id.clone(),
                    stage_index: step.stage_index,
                    step_id: step.definition.id.clone(),
                    step_index: step.step_index,
                    provider_id: step.definition.provider_id.clone(),
                    prompt: resolved_prompt,
                    session_id: request.session_id,
                    working_dir: Some(cwd),
                    approval_mode: step.definition.approval_mode.clone(),
                })
                .await;
            (step, result)
        });
    }

    let mut joined = Vec::with_capacity(stage_steps.len());
    while let Some(result) = join_set.join_next().await {
        let (step, result) = result.map_err(|error| error.to_string())?;
        joined.push((step, result));
    }

    joined.sort_by_key(|(step, _)| (step.stage_index, step.step_index));

    let mut completed = Vec::with_capacity(joined.len());
    let mut first_error = None;
    for (step, result) in joined {
        match result {
            Ok(result) => {
                let ended_at = Utc::now().to_rfc3339();
                update_workflow_step_completed(
                    db_pool.as_ref(),
                    &step.row_id,
                    &result.output,
                    result.agent_run_id.as_deref(),
                    &ended_at,
                )
                .await?;
                completed.push(CompletedStep {
                    step_id: step.definition.id,
                    provider_id: step.definition.provider_id,
                    output: result.output,
                });
            }
            Err(error) => {
                let ended_at = Utc::now().to_rfc3339();
                update_workflow_step_failed(db_pool.as_ref(), &step.row_id, &error, &ended_at)
                    .await?;
                if first_error.is_none() {
                    first_error = Some(error);
                }
            }
        }
    }

    if let Some(error) = first_error {
        return Err(error);
    }

    Ok(completed)
}

fn validate_request(request: &WorkflowRunRequest) -> Result<(), String> {
    if request.prompt.trim().is_empty() {
        return Err("Workflow prompt cannot be empty".to_string());
    }
    if request.stages.is_empty() {
        return Err("Workflow must include at least one stage".to_string());
    }

    let mut seen_stage_ids = HashSet::new();
    for stage in &request.stages {
        if stage.id.trim().is_empty() {
            return Err("Workflow stage id cannot be empty".to_string());
        }
        if !seen_stage_ids.insert(stage.id.clone()) {
            return Err(format!("Duplicate workflow stage id `{}`", stage.id));
        }
        if stage.steps.is_empty() {
            return Err(format!("Workflow stage `{}` has no steps", stage.id));
        }

        let mut seen_step_ids = HashSet::new();
        for step in &stage.steps {
            if step.id.trim().is_empty() {
                return Err(format!(
                    "Workflow stage `{}` has an empty step id",
                    stage.id
                ));
            }
            if !seen_step_ids.insert(step.id.clone()) {
                return Err(format!(
                    "Workflow stage `{}` contains duplicate step id `{}`",
                    stage.id, step.id
                ));
            }
            if step.provider_id.trim().is_empty() {
                return Err(format!(
                    "Workflow step `{}` in stage `{}` must declare a provider id",
                    step.id, stage.id
                ));
            }
            if step.prompt_template.trim().is_empty() {
                return Err(format!(
                    "Workflow step `{}` in stage `{}` must declare a prompt template",
                    step.id, stage.id
                ));
            }
            if matches!(stage.execution, WorkflowStageExecution::Parallel)
                && step.approval_mode.as_deref() != Some("review")
            {
                return Err(format!(
                    "Parallel stage `{}` currently requires explicit `review` approval mode for every step",
                    stage.id
                ));
            }
        }
    }

    Ok(())
}

fn resolve_working_dir(raw: Option<&str>) -> Result<PathBuf, String> {
    match raw {
        Some(path) if !path.trim().is_empty() => Ok(PathBuf::from(path)),
        _ => std::env::current_dir().map_err(|error| error.to_string()),
    }
}

fn render_prompt(
    template: &str,
    workflow_prompt: &str,
    previous_stage_output: &str,
    all_stage_output: &str,
    previous_step_output: &str,
) -> String {
    template
        .replace("{{workflow.prompt}}", workflow_prompt)
        .replace("{{stage.previous.output}}", previous_stage_output)
        .replace("{{stage.all.output}}", all_stage_output)
        .replace("{{step.previous.output}}", previous_step_output)
}

fn format_stage_handoff(stage_id: &str, steps: &[CompletedStep]) -> String {
    let mut handoff = format!("Stage `{stage_id}` handoff:\n");
    for step in steps {
        handoff.push_str(&format!(
            "- step `{}` via `{}`\n{}\n",
            step.step_id,
            step.provider_id,
            step.output.trim()
        ));
    }
    handoff.trim_end().to_string()
}

async fn prepare_and_persist_steps(
    db_pool: Option<&SqlitePool>,
    run_id: &str,
    request: &WorkflowRunRequest,
) -> Result<Vec<PreparedStep>, String> {
    let mut prepared = Vec::new();
    for (stage_index, stage) in request.stages.iter().enumerate() {
        for (step_index, step) in stage.steps.iter().enumerate() {
            let row_id = Uuid::new_v4().to_string();
            let prepared_step = PreparedStep {
                row_id: row_id.clone(),
                stage_id: stage.id.clone(),
                stage_index,
                step_index,
                execution: stage.execution.clone(),
                definition: step.clone(),
            };
            insert_workflow_step(db_pool, run_id, &prepared_step).await?;
            prepared.push(prepared_step);
        }
    }
    Ok(prepared)
}

async fn insert_workflow_run(
    db_pool: Option<&SqlitePool>,
    summary: &WorkflowRunSummary,
) -> Result<(), String> {
    let Some(pool) = db_pool else {
        return Ok(());
    };

    sqlx::query(
        r#"
        INSERT INTO workflow_runs (id, prompt, session_id, cwd, status, started_at, ended_at, error)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&summary.run_id)
    .bind(&summary.prompt)
    .bind(&summary.session_id)
    .bind(&summary.cwd)
    .bind(&summary.status)
    .bind(&summary.started_at)
    .bind(&summary.ended_at)
    .bind(&summary.error)
    .execute(pool)
    .await
    .map_err(|error| error.to_string())?;

    Ok(())
}

async fn insert_workflow_step(
    db_pool: Option<&SqlitePool>,
    run_id: &str,
    step: &PreparedStep,
) -> Result<(), String> {
    let Some(pool) = db_pool else {
        return Ok(());
    };

    sqlx::query(
        r#"
        INSERT INTO workflow_steps (
            id, workflow_run_id, stage_id, stage_index, step_id, step_index, provider_id,
            execution_mode, prompt_template, resolved_prompt, status, output_summary, started_at,
            ended_at, error, agent_run_id
        )
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, 'pending', NULL, NULL, NULL, NULL, NULL)
        "#,
    )
    .bind(&step.row_id)
    .bind(run_id)
    .bind(&step.stage_id)
    .bind(step.stage_index as i64)
    .bind(&step.definition.id)
    .bind(step.step_index as i64)
    .bind(&step.definition.provider_id)
    .bind(step.execution.as_str())
    .bind(&step.definition.prompt_template)
    .execute(pool)
    .await
    .map_err(|error| error.to_string())?;

    Ok(())
}

async fn update_workflow_step_started(
    db_pool: Option<&SqlitePool>,
    step_row_id: &str,
    resolved_prompt: &str,
    started_at: &str,
) -> Result<(), String> {
    let Some(pool) = db_pool else {
        return Ok(());
    };

    sqlx::query(
        r#"
        UPDATE workflow_steps
        SET resolved_prompt = ?, status = 'running', started_at = ?
        WHERE id = ?
        "#,
    )
    .bind(resolved_prompt)
    .bind(started_at)
    .bind(step_row_id)
    .execute(pool)
    .await
    .map_err(|error| error.to_string())?;

    Ok(())
}

async fn update_workflow_step_completed(
    db_pool: Option<&SqlitePool>,
    step_row_id: &str,
    output_summary: &str,
    agent_run_id: Option<&str>,
    ended_at: &str,
) -> Result<(), String> {
    let Some(pool) = db_pool else {
        return Ok(());
    };

    sqlx::query(
        r#"
        UPDATE workflow_steps
        SET status = 'completed', output_summary = ?, agent_run_id = ?, ended_at = ?
        WHERE id = ?
        "#,
    )
    .bind(output_summary)
    .bind(agent_run_id)
    .bind(ended_at)
    .bind(step_row_id)
    .execute(pool)
    .await
    .map_err(|error| error.to_string())?;

    Ok(())
}

async fn update_workflow_step_failed(
    db_pool: Option<&SqlitePool>,
    step_row_id: &str,
    error: &str,
    ended_at: &str,
) -> Result<(), String> {
    let Some(pool) = db_pool else {
        return Ok(());
    };

    sqlx::query(
        r#"
        UPDATE workflow_steps
        SET status = 'failed', error = ?, ended_at = ?
        WHERE id = ?
        "#,
    )
    .bind(error)
    .bind(ended_at)
    .bind(step_row_id)
    .execute(pool)
    .await
    .map_err(|error| error.to_string())?;

    Ok(())
}

async fn mark_pending_steps_skipped(
    db_pool: Option<&SqlitePool>,
    run_id: &str,
) -> Result<(), String> {
    let Some(pool) = db_pool else {
        return Ok(());
    };

    let ended_at = Utc::now().to_rfc3339();
    sqlx::query(
        r#"
        UPDATE workflow_steps
        SET status = 'skipped', ended_at = ?
        WHERE workflow_run_id = ? AND status = 'pending'
        "#,
    )
    .bind(ended_at)
    .bind(run_id)
    .execute(pool)
    .await
    .map_err(|error| error.to_string())?;

    Ok(())
}

async fn update_workflow_run_completion(
    db_pool: Option<&SqlitePool>,
    run_id: &str,
    status: &str,
    ended_at: Option<&str>,
    error: Option<&str>,
) -> Result<(), String> {
    let Some(pool) = db_pool else {
        return Ok(());
    };

    sqlx::query(
        r#"
        UPDATE workflow_runs
        SET status = ?, ended_at = ?, error = ?
        WHERE id = ?
        "#,
    )
    .bind(status)
    .bind(ended_at)
    .bind(error)
    .bind(run_id)
    .execute(pool)
    .await
    .map_err(|error| error.to_string())?;

    Ok(())
}

pub async fn list_workflow_runs(
    db_pool: Option<&SqlitePool>,
    limit: usize,
) -> Result<Vec<WorkflowRunSummary>, String> {
    let Some(pool) = db_pool else {
        return Err("Workflow history requires SQLite persistence".to_string());
    };

    let rows = sqlx::query(
        r#"
        SELECT id, prompt, session_id, cwd, status, started_at, ended_at, error
        FROM workflow_runs
        ORDER BY started_at DESC
        LIMIT ?
        "#,
    )
    .bind(limit as i64)
    .fetch_all(pool)
    .await
    .map_err(|error| error.to_string())?;

    Ok(rows
        .into_iter()
        .map(|row| WorkflowRunSummary {
            run_id: row.get::<String, _>("id"),
            prompt: row.get::<String, _>("prompt"),
            session_id: row.get::<Option<String>, _>("session_id"),
            cwd: row.get::<String, _>("cwd"),
            status: row.get::<String, _>("status"),
            started_at: row.get::<String, _>("started_at"),
            ended_at: row.get::<Option<String>, _>("ended_at"),
            error: row.get::<Option<String>, _>("error"),
        })
        .collect())
}

pub async fn list_workflow_steps(
    db_pool: Option<&SqlitePool>,
    workflow_run_id: &str,
) -> Result<Vec<WorkflowStepSummary>, String> {
    let Some(pool) = db_pool else {
        return Err("Workflow step history requires SQLite persistence".to_string());
    };

    let rows = sqlx::query(
        r#"
        SELECT id, workflow_run_id, stage_id, stage_index, step_id, step_index, provider_id,
               execution_mode, prompt_template, resolved_prompt, status, output_summary,
               started_at, ended_at, error, agent_run_id
        FROM workflow_steps
        WHERE workflow_run_id = ?
        ORDER BY stage_index ASC, step_index ASC
        "#,
    )
    .bind(workflow_run_id)
    .fetch_all(pool)
    .await
    .map_err(|error| error.to_string())?;

    Ok(rows
        .into_iter()
        .map(|row| WorkflowStepSummary {
            id: row.get::<String, _>("id"),
            workflow_run_id: row.get::<String, _>("workflow_run_id"),
            stage_id: row.get::<String, _>("stage_id"),
            stage_index: row.get::<i64, _>("stage_index"),
            step_id: row.get::<String, _>("step_id"),
            step_index: row.get::<i64, _>("step_index"),
            provider_id: row.get::<String, _>("provider_id"),
            execution_mode: row.get::<String, _>("execution_mode"),
            prompt_template: row.get::<String, _>("prompt_template"),
            resolved_prompt: row.get::<Option<String>, _>("resolved_prompt"),
            status: row.get::<String, _>("status"),
            output_summary: row.get::<Option<String>, _>("output_summary"),
            started_at: row.get::<Option<String>, _>("started_at"),
            ended_at: row.get::<Option<String>, _>("ended_at"),
            error: row.get::<Option<String>, _>("error"),
            agent_run_id: row.get::<Option<String>, _>("agent_run_id"),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    struct FakeRunner {
        calls: Mutex<Vec<WorkflowStepRunRequest>>,
    }

    #[async_trait]
    impl WorkflowStepRunner for FakeRunner {
        async fn run_step(
            &self,
            request: WorkflowStepRunRequest,
        ) -> Result<WorkflowStepRunResult, String> {
            self.calls
                .lock()
                .expect("lock poisoned")
                .push(request.clone());
            Ok(WorkflowStepRunResult {
                output: format!("output from {}", request.provider_id),
                agent_run_id: None,
            })
        }
    }

    #[tokio::test]
    async fn sequential_stage_passes_previous_step_output() {
        let runner = Arc::new(FakeRunner {
            calls: Mutex::new(Vec::new()),
        });

        let request = WorkflowRunRequest {
            prompt: "Ship feature".to_string(),
            session_id: None,
            working_dir: Some("/tmp/project".to_string()),
            stages: vec![WorkflowStageRequest {
                id: "baton".to_string(),
                execution: WorkflowStageExecution::Sequential,
                steps: vec![
                    WorkflowStepRequest {
                        id: "plan".to_string(),
                        provider_id: "claude_code_cli".to_string(),
                        prompt_template: "{{workflow.prompt}}".to_string(),
                        approval_mode: Some("review".to_string()),
                    },
                    WorkflowStepRequest {
                        id: "review".to_string(),
                        provider_id: "gemini_cli".to_string(),
                        prompt_template: "Previous: {{step.previous.output}}".to_string(),
                        approval_mode: Some("review".to_string()),
                    },
                ],
            }],
        };

        let summary = execute_workflow(None, runner.clone(), request)
            .await
            .expect("workflow should succeed");
        assert_eq!(summary.status, "completed");

        let calls = runner.calls.lock().expect("lock poisoned");
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].prompt, "Ship feature");
        assert_eq!(calls[1].prompt, "Previous: output from claude_code_cli");
    }

    #[tokio::test]
    async fn parallel_stage_requires_explicit_review_mode() {
        let runner = Arc::new(FakeRunner {
            calls: Mutex::new(Vec::new()),
        });

        let request = WorkflowRunRequest {
            prompt: "Inspect repo".to_string(),
            session_id: None,
            working_dir: Some("/tmp/project".to_string()),
            stages: vec![WorkflowStageRequest {
                id: "fanout".to_string(),
                execution: WorkflowStageExecution::Parallel,
                steps: vec![
                    WorkflowStepRequest {
                        id: "left".to_string(),
                        provider_id: "claude_code_cli".to_string(),
                        prompt_template: "{{workflow.prompt}}".to_string(),
                        approval_mode: Some("review".to_string()),
                    },
                    WorkflowStepRequest {
                        id: "right".to_string(),
                        provider_id: "gemini_cli".to_string(),
                        prompt_template: "{{workflow.prompt}}".to_string(),
                        approval_mode: Some("edit".to_string()),
                    },
                ],
            }],
        };

        let error = execute_workflow(None, runner, request)
            .await
            .expect_err("parallel write stage should be rejected");
        assert!(error.contains("explicit `review` approval mode"));
    }

    #[tokio::test]
    async fn history_queries_require_sqlite_persistence() {
        let runs_error = list_workflow_runs(None, 8)
            .await
            .expect_err("workflow history should fail without SQLite");
        assert_eq!(runs_error, "Workflow history requires SQLite persistence");

        let steps_error = list_workflow_steps(None, "workflow-1")
            .await
            .expect_err("workflow steps should fail without SQLite");
        assert_eq!(
            steps_error,
            "Workflow step history requires SQLite persistence"
        );
    }
}
