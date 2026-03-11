use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use kartix_lib::workflow::{
    execute_workflow, list_workflow_runs, list_workflow_steps, WorkflowRunRequest,
    WorkflowStageExecution, WorkflowStageRequest, WorkflowStepRequest, WorkflowStepRunRequest,
    WorkflowStepRunResult, WorkflowStepRunner,
};
use sqlx::sqlite::SqlitePoolOptions;
use sqlx::SqlitePool;
use tokio::sync::Barrier;

struct ScriptedRunner {
    outputs: HashMap<String, String>,
    errors: HashMap<String, String>,
    agent_run_ids: HashMap<String, String>,
    calls: Mutex<Vec<WorkflowStepRunRequest>>,
    barriers: HashMap<String, Arc<Barrier>>,
}

#[async_trait]
impl WorkflowStepRunner for ScriptedRunner {
    async fn run_step(
        &self,
        request: WorkflowStepRunRequest,
    ) -> Result<WorkflowStepRunResult, String> {
        self.calls
            .lock()
            .expect("lock poisoned")
            .push(request.clone());
        if let Some(barrier) = self.barriers.get(&request.stage_id) {
            barrier.wait().await;
        }
        if let Some(error) = self.errors.get(&request.step_id) {
            return Err(error.clone());
        }
        Ok(WorkflowStepRunResult {
            output: self
                .outputs
                .get(&request.step_id)
                .cloned()
                .unwrap_or_else(|| format!("output from {}", request.provider_id)),
            agent_run_id: self.agent_run_ids.get(&request.step_id).cloned(),
        })
    }
}

async fn test_pool() -> SqlitePool {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .expect("in-memory sqlite should open");
    sqlx::migrate!("src/db/migrations")
        .run(&pool)
        .await
        .expect("migrations should succeed");
    pool
}

async fn insert_agent_run_fixture(pool: &SqlitePool, run_id: &str, provider_id: &str) {
    sqlx::query(
        r#"
        INSERT INTO agent_runs (id, provider_id, session_id, prompt, status, approval_mode, cwd, started_at, ended_at, exit_code, error)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(run_id)
    .bind(provider_id)
    .bind(Some("pane-1"))
    .bind("fixture prompt")
    .bind("completed")
    .bind("review")
    .bind("/tmp/project")
    .bind("2026-03-10T12:00:00Z")
    .bind(Some("2026-03-10T12:00:01Z"))
    .bind(Some(0_i64))
    .bind(None::<String>)
    .execute(pool)
    .await
    .expect("agent run fixture should insert");
}

#[tokio::test]
async fn workflow_sequential_smoke_passes_prior_handoff_to_next_stage() {
    let pool = test_pool().await;
    insert_agent_run_fixture(&pool, "agent-run-2", "codex_cli").await;
    let runner = Arc::new(ScriptedRunner {
        outputs: HashMap::from([
            ("plan".to_string(), "Plan: inspect the repo".to_string()),
            ("implement".to_string(), "Done".to_string()),
        ]),
        errors: HashMap::new(),
        agent_run_ids: HashMap::from([("implement".to_string(), "agent-run-2".to_string())]),
        calls: Mutex::new(Vec::new()),
        barriers: HashMap::new(),
    });

    let summary = execute_workflow(
        Some(pool.clone()),
        runner.clone(),
        WorkflowRunRequest {
            prompt: "Ship the fix".to_string(),
            session_id: Some("pane-1".to_string()),
            working_dir: Some("/tmp/project".to_string()),
            stages: vec![
                WorkflowStageRequest {
                    id: "analysis".to_string(),
                    execution: WorkflowStageExecution::Sequential,
                    steps: vec![WorkflowStepRequest {
                        id: "plan".to_string(),
                        provider_id: "claude_code_cli".to_string(),
                        prompt_template: "{{workflow.prompt}}".to_string(),
                        approval_mode: Some("review".to_string()),
                    }],
                },
                WorkflowStageRequest {
                    id: "apply".to_string(),
                    execution: WorkflowStageExecution::Sequential,
                    steps: vec![WorkflowStepRequest {
                        id: "implement".to_string(),
                        provider_id: "codex_cli".to_string(),
                        prompt_template: "Use baton:\n{{stage.previous.output}}".to_string(),
                        approval_mode: Some("review".to_string()),
                    }],
                },
            ],
        },
    )
    .await
    .expect("workflow should succeed");

    assert_eq!(summary.status, "completed");

    let runs = list_workflow_runs(Some(&pool), 10)
        .await
        .expect("workflow runs should load");
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].run_id, summary.run_id);

    let steps = list_workflow_steps(Some(&pool), &summary.run_id)
        .await
        .expect("workflow steps should load");
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[0].status, "completed");
    assert_eq!(steps[1].status, "completed");
    assert_eq!(steps[1].agent_run_id.as_deref(), Some("agent-run-2"));
    let resolved_prompt = steps[1]
        .resolved_prompt
        .as_deref()
        .expect("second step should persist resolved prompt");
    assert!(resolved_prompt.contains("Stage `analysis` handoff:"));
    assert!(resolved_prompt.contains("Plan: inspect the repo"));
}

#[tokio::test]
async fn workflow_parallel_smoke_runs_fanout_before_join_step() {
    let pool = test_pool().await;
    let runner = Arc::new(ScriptedRunner {
        outputs: HashMap::from([
            ("audit_a".to_string(), "A findings".to_string()),
            ("audit_b".to_string(), "B findings".to_string()),
            ("join".to_string(), "Joined".to_string()),
        ]),
        errors: HashMap::new(),
        agent_run_ids: HashMap::new(),
        calls: Mutex::new(Vec::new()),
        barriers: HashMap::from([("fanout".to_string(), Arc::new(Barrier::new(2)))]),
    });

    let summary = execute_workflow(
        Some(pool.clone()),
        runner.clone(),
        WorkflowRunRequest {
            prompt: "Audit the codebase".to_string(),
            session_id: None,
            working_dir: Some("/tmp/project".to_string()),
            stages: vec![
                WorkflowStageRequest {
                    id: "fanout".to_string(),
                    execution: WorkflowStageExecution::Parallel,
                    steps: vec![
                        WorkflowStepRequest {
                            id: "audit_a".to_string(),
                            provider_id: "claude_code_cli".to_string(),
                            prompt_template: "{{workflow.prompt}}".to_string(),
                            approval_mode: Some("review".to_string()),
                        },
                        WorkflowStepRequest {
                            id: "audit_b".to_string(),
                            provider_id: "gemini_cli".to_string(),
                            prompt_template: "{{workflow.prompt}}".to_string(),
                            approval_mode: Some("review".to_string()),
                        },
                    ],
                },
                WorkflowStageRequest {
                    id: "join".to_string(),
                    execution: WorkflowStageExecution::Sequential,
                    steps: vec![WorkflowStepRequest {
                        id: "join".to_string(),
                        provider_id: "codex_cli".to_string(),
                        prompt_template: "Combine:\n{{stage.previous.output}}".to_string(),
                        approval_mode: Some("review".to_string()),
                    }],
                },
            ],
        },
    )
    .await
    .expect("workflow should succeed");

    assert_eq!(summary.status, "completed");

    {
        let calls = runner.calls.lock().expect("lock poisoned");
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[2].step_id, "join");
    }

    let steps = list_workflow_steps(Some(&pool), &summary.run_id)
        .await
        .expect("workflow steps should load");
    assert_eq!(steps.len(), 3);
    let join_prompt = steps[2]
        .resolved_prompt
        .as_deref()
        .expect("join step should persist resolved prompt");
    assert!(join_prompt.contains("A findings"));
    assert!(join_prompt.contains("B findings"));
}

#[tokio::test]
async fn workflow_sequential_failure_marks_run_failed_and_skips_remaining_steps() {
    let pool = test_pool().await;
    let runner = Arc::new(ScriptedRunner {
        outputs: HashMap::from([("review".to_string(), "Review complete".to_string())]),
        errors: HashMap::from([("apply".to_string(), "executor crashed".to_string())]),
        agent_run_ids: HashMap::new(),
        calls: Mutex::new(Vec::new()),
        barriers: HashMap::new(),
    });

    let error = execute_workflow(
        Some(pool.clone()),
        runner,
        WorkflowRunRequest {
            prompt: "Land the patch".to_string(),
            session_id: Some("pane-2".to_string()),
            working_dir: Some("/tmp/project".to_string()),
            stages: vec![
                WorkflowStageRequest {
                    id: "review".to_string(),
                    execution: WorkflowStageExecution::Sequential,
                    steps: vec![WorkflowStepRequest {
                        id: "review".to_string(),
                        provider_id: "claude_code_cli".to_string(),
                        prompt_template: "{{workflow.prompt}}".to_string(),
                        approval_mode: Some("review".to_string()),
                    }],
                },
                WorkflowStageRequest {
                    id: "execute".to_string(),
                    execution: WorkflowStageExecution::Sequential,
                    steps: vec![
                        WorkflowStepRequest {
                            id: "apply".to_string(),
                            provider_id: "codex_cli".to_string(),
                            prompt_template: "{{stage.previous.output}}".to_string(),
                            approval_mode: Some("edit".to_string()),
                        },
                        WorkflowStepRequest {
                            id: "verify".to_string(),
                            provider_id: "codex_cli".to_string(),
                            prompt_template: "{{step.previous.output}}".to_string(),
                            approval_mode: Some("edit".to_string()),
                        },
                    ],
                },
            ],
        },
    )
    .await
    .expect_err("workflow should fail");

    assert!(error.contains("executor crashed"));

    let runs = list_workflow_runs(Some(&pool), 10)
        .await
        .expect("workflow runs should load");
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, "failed");
    assert_eq!(runs[0].error.as_deref(), Some("executor crashed"));

    let steps = list_workflow_steps(Some(&pool), &runs[0].run_id)
        .await
        .expect("workflow steps should load");
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[0].status, "completed");
    assert_eq!(steps[1].status, "failed");
    assert_eq!(steps[1].error.as_deref(), Some("executor crashed"));
    assert_eq!(steps[2].status, "skipped");
}

#[tokio::test]
async fn workflow_parallel_failure_marks_join_stage_skipped() {
    let pool = test_pool().await;
    let runner = Arc::new(ScriptedRunner {
        outputs: HashMap::from([("review_a".to_string(), "A findings".to_string())]),
        errors: HashMap::from([("review_b".to_string(), "gemini timed out".to_string())]),
        agent_run_ids: HashMap::new(),
        calls: Mutex::new(Vec::new()),
        barriers: HashMap::from([("fanout".to_string(), Arc::new(Barrier::new(2)))]),
    });

    let error = execute_workflow(
        Some(pool.clone()),
        runner,
        WorkflowRunRequest {
            prompt: "Compare two reviews".to_string(),
            session_id: None,
            working_dir: Some("/tmp/project".to_string()),
            stages: vec![
                WorkflowStageRequest {
                    id: "fanout".to_string(),
                    execution: WorkflowStageExecution::Parallel,
                    steps: vec![
                        WorkflowStepRequest {
                            id: "review_a".to_string(),
                            provider_id: "claude_code_cli".to_string(),
                            prompt_template: "{{workflow.prompt}}".to_string(),
                            approval_mode: Some("review".to_string()),
                        },
                        WorkflowStepRequest {
                            id: "review_b".to_string(),
                            provider_id: "gemini_cli".to_string(),
                            prompt_template: "{{workflow.prompt}}".to_string(),
                            approval_mode: Some("review".to_string()),
                        },
                    ],
                },
                WorkflowStageRequest {
                    id: "join".to_string(),
                    execution: WorkflowStageExecution::Sequential,
                    steps: vec![WorkflowStepRequest {
                        id: "join".to_string(),
                        provider_id: "codex_cli".to_string(),
                        prompt_template: "{{stage.previous.output}}".to_string(),
                        approval_mode: Some("review".to_string()),
                    }],
                },
            ],
        },
    )
    .await
    .expect_err("workflow should fail");

    assert!(error.contains("gemini timed out"));

    let runs = list_workflow_runs(Some(&pool), 10)
        .await
        .expect("workflow runs should load");
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].status, "failed");
    assert_eq!(runs[0].error.as_deref(), Some("gemini timed out"));

    let steps = list_workflow_steps(Some(&pool), &runs[0].run_id)
        .await
        .expect("workflow steps should load");
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[0].status, "completed");
    assert_eq!(steps[1].status, "failed");
    assert_eq!(steps[1].error.as_deref(), Some("gemini timed out"));
    assert_eq!(steps[2].status, "skipped");
}
