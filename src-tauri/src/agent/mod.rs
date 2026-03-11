use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::{Row, SqlitePool};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStderr, ChildStdout};
use tokio::sync::{watch, RwLock};
use tokio::task::JoinHandle;
use uuid::Uuid;

use crate::config::schema::KartixConfig;
use crate::logging::audit;
use crate::provider::{ensure_available_cli_surface, registry::Registry};
use crate::supervisor::detection::DetectionManager;
use crate::supervisor::{SupervisorLifecycleError, SupervisorManager};

const AGENT_RUN_EVENT_NAME: &str = "agent-run-event";
const LIVE_AGENT_EVENT_QUEUE_CAPACITY: usize = 128;
const LIVE_AGENT_DEGRADATION_MESSAGE: &str =
    "Live output is under pressure. Older events remain in transcript history while the operator panel catches up.";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalMode {
    Review,
    Edit,
    FullAuto,
}

impl Default for ApprovalMode {
    fn default() -> Self {
        Self::Edit
    }
}

impl ApprovalMode {
    fn from_wire(value: Option<&str>, config: &KartixConfig) -> Self {
        let candidate = value.unwrap_or(config.agents.default_approval_mode.as_str());
        match candidate {
            "review" => Self::Review,
            "full_auto" => Self::FullAuto,
            _ => Self::Edit,
        }
    }

    fn as_str(&self) -> &'static str {
        match self {
            Self::Review => "review",
            Self::Edit => "edit",
            Self::FullAuto => "full_auto",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartAgentRunRequest {
    pub provider_id: String,
    pub prompt: String,
    pub session_id: Option<String>,
    pub working_dir: Option<String>,
    pub approval_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentRunSummary {
    pub run_id: String,
    pub provider_id: String,
    pub session_id: Option<String>,
    pub prompt: String,
    pub status: String,
    pub approval_mode: String,
    pub cwd: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub exit_code: Option<i32>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentRunEvent {
    pub id: String,
    pub run_id: String,
    pub provider_id: String,
    pub seq: i64,
    pub event_type: String,
    pub stream: String,
    pub text: String,
    pub created_at: String,
}

#[derive(Clone, Default)]
pub struct AgentRunManager {
    active_runs: Arc<RwLock<HashMap<String, ActiveRunHandle>>>,
}

#[derive(Debug, Clone)]
pub struct BlockingAgentRunResult {
    pub summary: AgentRunSummary,
    pub output: String,
}

#[derive(Clone)]
struct ActiveRunHandle {
    cancel_tx: watch::Sender<bool>,
}

struct CommandSpec {
    args: Vec<String>,
    stdin_prompt: String,
    warnings: Vec<String>,
}

struct EventSeed {
    event_type: &'static str,
    stream: &'static str,
    text: String,
}

#[derive(Clone)]
struct LiveRunDispatcher {
    db_pool: Option<SqlitePool>,
    app_handle: AppHandle,
    seq_counter: Arc<AtomicI64>,
    queue: LiveEventQueue,
    run_id: String,
    provider_id: String,
}

#[derive(Clone)]
struct LiveEventQueue {
    capacity: usize,
    state: Arc<tokio::sync::Mutex<LiveEventQueueState>>,
    notify: Arc<tokio::sync::Notify>,
    degradation_emitted: Arc<std::sync::atomic::AtomicBool>,
}

struct LiveEventQueueState {
    queue: VecDeque<AgentRunEvent>,
    closed: bool,
}

impl AgentRunManager {
    pub fn new() -> Self {
        Self::default()
    }

    async fn register(&self, run_id: String, handle: ActiveRunHandle) {
        self.active_runs.write().await.insert(run_id, handle);
    }

    async fn unregister(&self, run_id: &str) {
        self.active_runs.write().await.remove(run_id);
    }

    pub async fn cancel(&self, run_id: &str) -> bool {
        let sender = self
            .active_runs
            .read()
            .await
            .get(run_id)
            .map(|handle| handle.cancel_tx.clone());

        if let Some(cancel_tx) = sender {
            let _ = cancel_tx.send(true);
            true
        } else {
            false
        }
    }
}

impl LiveRunDispatcher {
    fn new(
        db_pool: Option<SqlitePool>,
        app_handle: AppHandle,
        run_id: String,
        provider_id: String,
        seq_counter: Arc<AtomicI64>,
    ) -> (Self, JoinHandle<()>) {
        let queue = LiveEventQueue::new(LIVE_AGENT_EVENT_QUEUE_CAPACITY);
        let drain_task = spawn_live_event_pump(queue.clone(), app_handle.clone());
        (
            Self {
                db_pool,
                app_handle,
                seq_counter,
                queue,
                run_id,
                provider_id,
            },
            drain_task,
        )
    }

    async fn dispatch(&self, event: AgentRunEvent) {
        persist_event(self.db_pool.as_ref(), &event).await;
        if self.queue.enqueue(event).await {
            let degradation_event = AgentRunEvent {
                id: Uuid::new_v4().to_string(),
                run_id: self.run_id.clone(),
                provider_id: self.provider_id.clone(),
                seq: next_sequence(&self.seq_counter),
                event_type: "degradation".to_string(),
                stream: "system".to_string(),
                text: LIVE_AGENT_DEGRADATION_MESSAGE.to_string(),
                created_at: Utc::now().to_rfc3339(),
            };
            persist_and_optionally_emit_event(
                self.db_pool.as_ref(),
                Some(&self.app_handle),
                degradation_event,
            )
            .await;
        }
    }

    async fn close(&self) {
        self.queue.close().await;
    }
}

impl LiveEventQueue {
    fn new(capacity: usize) -> Self {
        Self {
            capacity,
            state: Arc::new(tokio::sync::Mutex::new(LiveEventQueueState {
                queue: VecDeque::with_capacity(capacity),
                closed: false,
            })),
            notify: Arc::new(tokio::sync::Notify::new()),
            degradation_emitted: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    async fn enqueue(&self, event: AgentRunEvent) -> bool {
        let mut state = self.state.lock().await;
        let overflowed = state.queue.len() >= self.capacity;
        if overflowed {
            state.queue.pop_front();
        }
        state.queue.push_back(event);
        drop(state);
        self.notify.notify_one();
        overflowed && !self.degradation_emitted.swap(true, Ordering::Relaxed)
    }

    async fn next_event(&self) -> Option<AgentRunEvent> {
        loop {
            let notified = {
                let mut state = self.state.lock().await;
                if let Some(event) = state.queue.pop_front() {
                    return Some(event);
                }
                if state.closed {
                    return None;
                }
                self.notify.notified()
            };
            notified.await;
        }
    }

    async fn close(&self) {
        let mut state = self.state.lock().await;
        state.closed = true;
        drop(state);
        self.notify.notify_waiters();
    }
}

pub async fn start_agent_run(
    manager: &AgentRunManager,
    supervisor_manager: &SupervisorManager,
    app_handle: AppHandle,
    detection_manager: &DetectionManager,
    config: &KartixConfig,
    db_pool: Option<SqlitePool>,
    request: StartAgentRunRequest,
) -> Result<AgentRunSummary, String> {
    if request.prompt.trim().is_empty() {
        return Err("Prompt cannot be empty".to_string());
    }

    let registry = Registry::load();
    let surface = registry
        .get_surface(&request.provider_id)
        .ok_or_else(|| format!("Unknown provider: {}", request.provider_id))?;
    ensure_available_cli_surface(&request.provider_id, surface, "operator runs")?;

    let detection = detection_manager.detect_cli(&request.provider_id).await;
    let detection_result = detection
        .detection_result
        .ok_or_else(|| format!("Provider `{}` is not detected", request.provider_id))?;

    let cwd = resolve_working_dir(request.working_dir.as_deref())?;
    let approval_mode = ApprovalMode::from_wire(request.approval_mode.as_deref(), config);
    let command_spec = build_command_spec(
        &request.provider_id,
        &cwd,
        approval_mode.clone(),
        request.prompt.clone(),
    )?;

    let started_at = Utc::now().to_rfc3339();
    let run_id = Uuid::new_v4().to_string();
    let seq_counter = Arc::new(AtomicI64::new(1));
    let mut run_summary = AgentRunSummary {
        run_id: run_id.clone(),
        provider_id: request.provider_id.clone(),
        session_id: request.session_id.clone(),
        prompt: request.prompt.clone(),
        status: "running".to_string(),
        approval_mode: approval_mode.as_str().to_string(),
        cwd: cwd.display().to_string(),
        started_at: started_at.clone(),
        ended_at: None,
        exit_code: None,
        error: None,
    };

    insert_run(db_pool.as_ref(), &run_summary).await?;

    let process_id = format!("agent-run:{run_id}");
    let mut sidecar = match supervisor_manager
        .start_interactive(
            &process_id,
            &detection_result.path,
            surface,
            &command_spec.args,
            Some(&cwd),
        )
        .await
    {
        Ok(sidecar) => sidecar,
        Err(error) => {
            let message = error.to_string();
            mark_run_start_failure(db_pool.as_ref(), &mut run_summary, &message).await?;
            return Err(message);
        }
    };
    audit::audit_agent_invocation(&request.provider_id, "natural_language_run");

    if let Some(mut stdin) = sidecar.take_stdin() {
        let prompt = command_spec.stdin_prompt.clone();
        tokio::spawn(async move {
            let _ = stdin.write_all(prompt.as_bytes()).await;
            let _ = stdin.shutdown().await;
        });
    }

    let stdout = sidecar.take_stdout();
    let stderr = sidecar.take_stderr();
    let (cancel_tx, mut cancel_rx) = watch::channel(false);
    manager
        .register(
            run_id.clone(),
            ActiveRunHandle {
                cancel_tx: cancel_tx.clone(),
            },
        )
        .await;

    let (live_dispatcher, live_drain_task) = LiveRunDispatcher::new(
        db_pool.clone(),
        app_handle.clone(),
        run_id.clone(),
        request.provider_id.clone(),
        Arc::clone(&seq_counter),
    );

    for warning in command_spec.warnings {
        live_dispatcher
            .dispatch(AgentRunEvent {
                id: Uuid::new_v4().to_string(),
                run_id: run_id.clone(),
                provider_id: request.provider_id.clone(),
                seq: next_sequence(&seq_counter),
                event_type: "status".to_string(),
                stream: "system".to_string(),
                text: warning,
                created_at: Utc::now().to_rfc3339(),
            })
            .await;
    }

    let stdout_task = stdout.map(|stdout| {
        spawn_output_reader(
            live_dispatcher.clone(),
            run_id.clone(),
            request.provider_id.clone(),
            Arc::clone(&seq_counter),
            "stdout",
            stdout,
        )
    });

    let stderr_task = stderr.map(|stderr| {
        spawn_error_reader(
            live_dispatcher.clone(),
            run_id.clone(),
            request.provider_id.clone(),
            Arc::clone(&seq_counter),
            stderr,
        )
    });

    let manager_for_wait = manager.clone();
    let supervisor_for_wait = supervisor_manager.clone();
    let process_id_for_wait = process_id.clone();
    let db_pool_for_wait = db_pool.clone();
    let provider_id_for_wait = request.provider_id.clone();
    let path_for_wait = sidecar.binary_path().to_path_buf();
    let app_handle_for_wait = app_handle.clone();
    tokio::spawn(async move {
        let mut final_status = "completed".to_string();
        let mut exit_code = None;
        let mut error = None;
        let mut canceled = false;

        let wait_result: Result<Option<std::process::ExitStatus>, String> = tokio::select! {
            _ = cancel_rx.changed() => {
                canceled = true;
                // 3.8: Emit cancel_acknowledged immediately so the frontend
                // knows the signal was received before the process terminates.
                live_dispatcher
                    .dispatch(AgentRunEvent {
                        id: Uuid::new_v4().to_string(),
                        run_id: run_id.clone(),
                        provider_id: provider_id_for_wait.clone(),
                        seq: next_sequence(&seq_counter),
                        event_type: "cancel_acknowledged".to_string(),
                        stream: "system".to_string(),
                        text: "Cancel signal received, terminating provider".to_string(),
                        created_at: Utc::now().to_rfc3339(),
                    })
                    .await;
                match sidecar.terminate().await {
                    Ok(()) | Err(SupervisorLifecycleError::ShutdownTimeout(_)) => Ok(None),
                    Err(err) => Err(err.to_string()),
                }
            }
            status = sidecar.wait() => status.map(Some).map_err(|err| err.to_string()),
        };

        match wait_result {
            Ok(Some(status)) => {
                exit_code = status.code();
                if canceled {
                    final_status = "canceled".to_string();
                    audit::audit_sidecar_terminate(&provider_id_for_wait);
                } else if !status.success() {
                    final_status = "failed".to_string();
                    error = Some(format!(
                        "Provider exited with status {}",
                        status
                            .code()
                            .map(|code| code.to_string())
                            .unwrap_or_else(|| "unknown".to_string())
                    ));
                    audit::audit_sidecar_terminate(&provider_id_for_wait);
                } else {
                    audit::audit_sidecar_terminate(&provider_id_for_wait);
                }
            }
            Ok(None) => {
                final_status = "canceled".to_string();
                audit::audit_sidecar_terminate(&provider_id_for_wait);
            }
            Err(err) => {
                final_status = "failed".to_string();
                error = Some(err);
                audit::audit_sidecar_terminate(&provider_id_for_wait);
            }
        }

        if let Some(task) = stdout_task {
            let _ = await_reader_task(task).await;
        }
        if let Some(task) = stderr_task {
            let _ = await_reader_task(task).await;
        }

        manager_for_wait.unregister(&run_id).await;
        supervisor_for_wait
            .unregister_interactive(&process_id_for_wait)
            .await;

        let ended_at = Utc::now().to_rfc3339();
        let completion_text = if canceled {
            "Run canceled".to_string()
        } else if let Some(message) = error.clone() {
            message
        } else {
            match exit_code {
                Some(code) => format!("Run completed with exit code {code}"),
                None => "Run completed".to_string(),
            }
        };

        live_dispatcher
            .dispatch(AgentRunEvent {
                id: Uuid::new_v4().to_string(),
                run_id: run_id.clone(),
                provider_id: provider_id_for_wait.clone(),
                seq: next_sequence(&seq_counter),
                event_type: "completion".to_string(),
                stream: "system".to_string(),
                text: completion_text,
                created_at: ended_at.clone(),
            })
            .await;

        let _ = update_run_completion(
            db_pool_for_wait.as_ref(),
            &run_id,
            &final_status,
            Some(&ended_at),
            exit_code,
            error.as_deref(),
        )
        .await;

        tracing::info!(
            run_id = %run_id,
            provider_id = %provider_id_for_wait,
            binary_path = %path_for_wait.display(),
            status = %final_status,
                "agent run finished"
        );

        // Send a native notification if the window is not focused
        let should_notify = app_handle_for_wait
            .get_webview_window("main")
            .and_then(|w| w.is_focused().ok())
            .map(|focused| !focused)
            .unwrap_or(false);

        if should_notify {
            use tauri_plugin_notification::NotificationExt;
            let title = if final_status == "completed" {
                "Agent run completed"
            } else {
                "Agent run finished"
            };
            let body = format!("{} run {}", provider_id_for_wait, final_status);
            let _ = app_handle_for_wait
                .notification()
                .builder()
                .title(title)
                .body(body)
                .show();
        }

        live_dispatcher.close().await;
        let _ = live_drain_task.await;
    });

    Ok(run_summary)
}

pub async fn execute_agent_run_blocking(
    supervisor_manager: &SupervisorManager,
    detection_manager: &DetectionManager,
    config: &KartixConfig,
    db_pool: Option<SqlitePool>,
    request: StartAgentRunRequest,
) -> Result<BlockingAgentRunResult, String> {
    if request.prompt.trim().is_empty() {
        return Err("Prompt cannot be empty".to_string());
    }

    let registry = Registry::load();
    let surface = registry
        .get_surface(&request.provider_id)
        .ok_or_else(|| format!("Unknown provider: {}", request.provider_id))?;
    ensure_available_cli_surface(&request.provider_id, surface, "workflow runs")?;

    let detection = detection_manager.detect_cli(&request.provider_id).await;
    let detection_result = detection
        .detection_result
        .ok_or_else(|| format!("Provider `{}` is not detected", request.provider_id))?;

    let cwd = resolve_working_dir(request.working_dir.as_deref())?;
    let approval_mode = ApprovalMode::from_wire(request.approval_mode.as_deref(), config);
    let command_spec = build_command_spec(
        &request.provider_id,
        &cwd,
        approval_mode.clone(),
        request.prompt.clone(),
    )?;

    let started_at = Utc::now().to_rfc3339();
    let run_id = Uuid::new_v4().to_string();
    let mut run_summary = AgentRunSummary {
        run_id: run_id.clone(),
        provider_id: request.provider_id.clone(),
        session_id: request.session_id.clone(),
        prompt: request.prompt.clone(),
        status: "running".to_string(),
        approval_mode: approval_mode.as_str().to_string(),
        cwd: cwd.display().to_string(),
        started_at,
        ended_at: None,
        exit_code: None,
        error: None,
    };

    insert_run(db_pool.as_ref(), &run_summary).await?;

    let process_id = format!("workflow-run:{run_id}");
    let mut sidecar = match supervisor_manager
        .start_interactive(
            &process_id,
            &detection_result.path,
            surface,
            &command_spec.args,
            Some(&cwd),
        )
        .await
    {
        Ok(sidecar) => sidecar,
        Err(error) => {
            let message = error.to_string();
            mark_run_start_failure(db_pool.as_ref(), &mut run_summary, &message).await?;
            return Err(message);
        }
    };

    audit::audit_agent_invocation(&request.provider_id, "workflow_step_run");

    if let Some(mut stdin) = sidecar.take_stdin() {
        let prompt = command_spec.stdin_prompt.clone();
        tokio::spawn(async move {
            let _ = stdin.write_all(prompt.as_bytes()).await;
            let _ = stdin.shutdown().await;
        });
    }

    let seq_counter = Arc::new(AtomicI64::new(1));
    for warning in command_spec.warnings {
        persist_and_optionally_emit_event(
            db_pool.as_ref(),
            None,
            AgentRunEvent {
                id: Uuid::new_v4().to_string(),
                run_id: run_id.clone(),
                provider_id: request.provider_id.clone(),
                seq: next_sequence(&seq_counter),
                event_type: "status".to_string(),
                stream: "system".to_string(),
                text: warning,
                created_at: Utc::now().to_rfc3339(),
            },
        )
        .await;
    }

    let stdout_task = sidecar.take_stdout().map(|stdout| {
        spawn_blocking_output_reader(
            db_pool.clone(),
            run_id.clone(),
            request.provider_id.clone(),
            Arc::clone(&seq_counter),
            stdout,
        )
    });
    let stderr_task = sidecar.take_stderr().map(|stderr| {
        spawn_blocking_error_reader(
            db_pool.clone(),
            run_id.clone(),
            request.provider_id.clone(),
            Arc::clone(&seq_counter),
            stderr,
        )
    });

    let wait_result = sidecar.wait().await;
    let mut collected_events = Vec::new();
    if let Some(task) = stdout_task {
        collected_events.extend(await_collected_events(task).await?);
    }
    if let Some(task) = stderr_task {
        collected_events.extend(await_collected_events(task).await?);
    }
    collected_events.sort_by_key(|event| event.seq);

    let ended_at = Utc::now().to_rfc3339();
    let mut final_status = "completed".to_string();
    let mut exit_code = None;
    let mut error = None;

    match wait_result {
        Ok(status) => {
            exit_code = status.code();
            if !status.success() {
                final_status = "failed".to_string();
                error = Some(format!(
                    "Provider exited with status {}",
                    status
                        .code()
                        .map(|code| code.to_string())
                        .unwrap_or_else(|| "unknown".to_string())
                ));
            }
        }
        Err(wait_error) => {
            final_status = "failed".to_string();
            error = Some(wait_error.to_string());
        }
    }

    let completion_text = error.clone().unwrap_or_else(|| match exit_code {
        Some(code) => format!("Run completed with exit code {code}"),
        None => "Run completed".to_string(),
    });

    let completion_event = AgentRunEvent {
        id: Uuid::new_v4().to_string(),
        run_id: run_id.clone(),
        provider_id: request.provider_id.clone(),
        seq: next_sequence(&seq_counter),
        event_type: "completion".to_string(),
        stream: "system".to_string(),
        text: completion_text,
        created_at: ended_at.clone(),
    };
    persist_and_optionally_emit_event(db_pool.as_ref(), None, completion_event.clone()).await;
    collected_events.push(completion_event);
    collected_events.sort_by_key(|event| event.seq);

    run_summary.status = final_status;
    run_summary.ended_at = Some(ended_at);
    run_summary.exit_code = exit_code;
    run_summary.error = error.clone();

    update_run_completion(
        db_pool.as_ref(),
        &run_id,
        &run_summary.status,
        run_summary.ended_at.as_deref(),
        run_summary.exit_code,
        run_summary.error.as_deref(),
    )
    .await?;

    supervisor_manager.unregister_interactive(&process_id).await;

    if run_summary.status != "completed" {
        return Err(run_summary
            .error
            .clone()
            .unwrap_or_else(|| "Provider run failed".to_string()));
    }

    Ok(BlockingAgentRunResult {
        output: extract_run_output(&collected_events, &run_summary),
        summary: run_summary,
    })
}

pub async fn cancel_agent_run(manager: &AgentRunManager, run_id: &str) -> Result<(), String> {
    if manager.cancel(run_id).await {
        Ok(())
    } else {
        Err(format!("No active run found for {}", run_id))
    }
}

pub async fn list_agent_runs(
    db_pool: Option<&SqlitePool>,
    limit: usize,
) -> Result<Vec<AgentRunSummary>, String> {
    let Some(pool) = db_pool else {
        return Err("Agent run history requires SQLite persistence".to_string());
    };

    let rows = sqlx::query(
        r#"
        SELECT id, provider_id, session_id, prompt, status, approval_mode, cwd, started_at, ended_at, exit_code, error
        FROM agent_runs
        ORDER BY started_at DESC
        LIMIT ?
        "#,
    )
    .bind(limit as i64)
    .fetch_all(pool)
    .await
    .map_err(|err| err.to_string())?;

    Ok(rows
        .into_iter()
        .map(|row| AgentRunSummary {
            run_id: row.get::<String, _>("id"),
            provider_id: row.get::<String, _>("provider_id"),
            session_id: row.get::<Option<String>, _>("session_id"),
            prompt: row.get::<String, _>("prompt"),
            status: row.get::<String, _>("status"),
            approval_mode: row.get::<String, _>("approval_mode"),
            cwd: row.get::<String, _>("cwd"),
            started_at: row.get::<String, _>("started_at"),
            ended_at: row.get::<Option<String>, _>("ended_at"),
            exit_code: row.get::<Option<i32>, _>("exit_code"),
            error: row.get::<Option<String>, _>("error"),
        })
        .collect())
}

pub async fn get_agent_run_events(
    db_pool: Option<&SqlitePool>,
    run_id: &str,
) -> Result<Vec<AgentRunEvent>, String> {
    let Some(pool) = db_pool else {
        return Err("Agent run transcripts require SQLite persistence".to_string());
    };

    let rows = sqlx::query(
        r#"
        SELECT id, run_id, provider_id, seq, event_type, stream, text, created_at
        FROM agent_events
        WHERE run_id = ?
        ORDER BY seq ASC
        "#,
    )
    .bind(run_id)
    .fetch_all(pool)
    .await
    .map_err(|err| err.to_string())?;

    Ok(rows
        .into_iter()
        .map(|row| AgentRunEvent {
            id: row.get::<String, _>("id"),
            run_id: row.get::<String, _>("run_id"),
            provider_id: row.get::<String, _>("provider_id"),
            seq: row.get::<i64, _>("seq"),
            event_type: row.get::<String, _>("event_type"),
            stream: row.get::<String, _>("stream"),
            text: row.get::<String, _>("text"),
            created_at: row.get::<String, _>("created_at"),
        })
        .collect())
}

fn build_command_spec(
    provider_id: &str,
    cwd: &Path,
    approval_mode: ApprovalMode,
    prompt: String,
) -> Result<CommandSpec, String> {
    let cwd_string = cwd.display().to_string();
    let mut warnings = Vec::new();
    let args = match provider_id {
        "claude_code_cli" => {
            let permission_mode = match approval_mode {
                ApprovalMode::Review => "plan",
                ApprovalMode::Edit => "acceptEdits",
                ApprovalMode::FullAuto => "bypassPermissions",
            };

            vec![
                "-p".to_string(),
                "--verbose".to_string(),
                "--output-format".to_string(),
                "stream-json".to_string(),
                "--permission-mode".to_string(),
                permission_mode.to_string(),
                "--add-dir".to_string(),
                cwd_string,
            ]
        }
        "codex_cli" => {
            let mut args = Vec::new();
            match approval_mode {
                ApprovalMode::Review => {
                    args.extend([
                        "-a".to_string(),
                        "never".to_string(),
                        "-s".to_string(),
                        "read-only".to_string(),
                    ]);
                }
                ApprovalMode::Edit => {
                    args.extend([
                        "-a".to_string(),
                        "never".to_string(),
                        "-s".to_string(),
                        "workspace-write".to_string(),
                    ]);
                }
                ApprovalMode::FullAuto => {
                    args.push("--dangerously-bypass-approvals-and-sandbox".to_string());
                }
            }
            args.extend([
                "exec".to_string(),
                "-C".to_string(),
                cwd_string,
                "--json".to_string(),
                "-".to_string(),
            ]);
            args
        }
        "gemini_cli" => {
            let approval = match approval_mode {
                ApprovalMode::Review => {
                    warnings.push(
                        "Gemini CLI may fall back from review mode in environments where plan mode is disabled."
                            .to_string(),
                    );
                    "plan"
                }
                ApprovalMode::Edit => "auto_edit",
                ApprovalMode::FullAuto => "yolo",
            };
            vec![
                "-p".to_string(),
                String::new(),
                "--output-format".to_string(),
                "stream-json".to_string(),
                "--approval-mode".to_string(),
                approval.to_string(),
                "--include-directories".to_string(),
                cwd_string,
            ]
        }
        _ => {
            return Err(format!(
                "Provider `{provider_id}` is not supported for operator runs"
            ))
        }
    };

    Ok(CommandSpec {
        args,
        stdin_prompt: prompt,
        warnings,
    })
}

fn resolve_working_dir(working_dir: Option<&str>) -> Result<PathBuf, String> {
    let base = match working_dir {
        Some(path) if !path.trim().is_empty() => PathBuf::from(path),
        _ => std::env::current_dir().map_err(|err| err.to_string())?,
    };

    if base.is_absolute() {
        Ok(base)
    } else {
        std::env::current_dir()
            .map_err(|err| err.to_string())
            .map(|cwd| cwd.join(base))
    }
}

fn spawn_output_reader(
    live_dispatcher: LiveRunDispatcher,
    run_id: String,
    provider_id: String,
    seq_counter: Arc<AtomicI64>,
    stream: &'static str,
    stdout: ChildStdout,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut reader = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            for seed in normalize_line(&provider_id, stream, &line) {
                let event = AgentRunEvent {
                    id: Uuid::new_v4().to_string(),
                    run_id: run_id.clone(),
                    provider_id: provider_id.clone(),
                    seq: next_sequence(&seq_counter),
                    event_type: seed.event_type.to_string(),
                    stream: seed.stream.to_string(),
                    text: seed.text,
                    created_at: Utc::now().to_rfc3339(),
                };
                live_dispatcher.dispatch(event).await;
            }
        }
    })
}

fn spawn_error_reader(
    live_dispatcher: LiveRunDispatcher,
    run_id: String,
    provider_id: String,
    seq_counter: Arc<AtomicI64>,
    stderr: ChildStderr,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        let mut reader = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            let event = AgentRunEvent {
                id: Uuid::new_v4().to_string(),
                run_id: run_id.clone(),
                provider_id: provider_id.clone(),
                seq: next_sequence(&seq_counter),
                event_type: "stderr".to_string(),
                stream: "stderr".to_string(),
                text: trimmed.to_string(),
                created_at: Utc::now().to_rfc3339(),
            };
            live_dispatcher.dispatch(event).await;
        }
    })
}

fn spawn_blocking_output_reader(
    db_pool: Option<SqlitePool>,
    run_id: String,
    provider_id: String,
    seq_counter: Arc<AtomicI64>,
    stdout: ChildStdout,
) -> JoinHandle<Vec<AgentRunEvent>> {
    tokio::spawn(async move {
        let mut collected = Vec::new();
        let mut reader = BufReader::new(stdout).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            for seed in normalize_line(&provider_id, "stdout", &line) {
                let event = AgentRunEvent {
                    id: Uuid::new_v4().to_string(),
                    run_id: run_id.clone(),
                    provider_id: provider_id.clone(),
                    seq: next_sequence(&seq_counter),
                    event_type: seed.event_type.to_string(),
                    stream: seed.stream.to_string(),
                    text: seed.text,
                    created_at: Utc::now().to_rfc3339(),
                };
                persist_and_optionally_emit_event(db_pool.as_ref(), None, event.clone()).await;
                collected.push(event);
            }
        }
        collected
    })
}

fn spawn_blocking_error_reader(
    db_pool: Option<SqlitePool>,
    run_id: String,
    provider_id: String,
    seq_counter: Arc<AtomicI64>,
    stderr: ChildStderr,
) -> JoinHandle<Vec<AgentRunEvent>> {
    tokio::spawn(async move {
        let mut collected = Vec::new();
        let mut reader = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            let event = AgentRunEvent {
                id: Uuid::new_v4().to_string(),
                run_id: run_id.clone(),
                provider_id: provider_id.clone(),
                seq: next_sequence(&seq_counter),
                event_type: "stderr".to_string(),
                stream: "stderr".to_string(),
                text: trimmed.to_string(),
                created_at: Utc::now().to_rfc3339(),
            };
            persist_and_optionally_emit_event(db_pool.as_ref(), None, event.clone()).await;
            collected.push(event);
        }
        collected
    })
}

async fn await_collected_events(
    task: JoinHandle<Vec<AgentRunEvent>>,
) -> Result<Vec<AgentRunEvent>, String> {
    task.await.map_err(|error| error.to_string())
}

async fn await_reader_task(task: JoinHandle<()>) -> Result<(), String> {
    task.await.map_err(|error| error.to_string())
}

fn normalize_line(provider_id: &str, stream: &'static str, line: &str) -> Vec<EventSeed> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    if stream == "stderr" {
        return vec![EventSeed {
            event_type: "stderr",
            stream,
            text: trimmed.to_string(),
        }];
    }

    if let Ok(value) = serde_json::from_str::<Value>(trimmed) {
        return match provider_id {
            "claude_code_cli" => parse_claude_event(&value),
            "codex_cli" => parse_codex_event(&value),
            "gemini_cli" => parse_gemini_event(&value),
            _ => Vec::new(),
        };
    }

    vec![EventSeed {
        event_type: "status",
        stream: "system",
        text: trimmed.to_string(),
    }]
}

fn parse_claude_event(value: &Value) -> Vec<EventSeed> {
    match value.get("type").and_then(Value::as_str) {
        Some("assistant") => {
            // 3.8: Detect phase_change from assistant message stop_reason or
            // tool_use content blocks (thinking → coding → reviewing).
            let mut seeds = Vec::new();

            let stop_reason = value
                .get("message")
                .and_then(|m| m.get("stop_reason"))
                .and_then(Value::as_str);
            let has_tool_use = value
                .get("message")
                .and_then(|m| m.get("content"))
                .and_then(Value::as_array)
                .map(|parts| {
                    parts
                        .iter()
                        .any(|p| p.get("type").and_then(Value::as_str) == Some("tool_use"))
                })
                .unwrap_or(false);

            // Infer phase from content shape
            let phase = if has_tool_use {
                Some("coding")
            } else if stop_reason == Some("end_turn") {
                Some("reviewing")
            } else {
                None
            };

            if let Some(phase_name) = phase {
                seeds.push(EventSeed {
                    event_type: "phase_change",
                    stream: "system",
                    text: phase_name.to_string(),
                });
            }

            let text = value
                .get("message")
                .and_then(|message| message.get("content"))
                .and_then(Value::as_array)
                .map(|parts| {
                    parts
                        .iter()
                        .filter_map(|part| {
                            if part.get("type").and_then(Value::as_str) == Some("text") {
                                part.get("text").and_then(Value::as_str)
                            } else {
                                None
                            }
                        })
                        .collect::<Vec<_>>()
                        .join("")
                })
                .unwrap_or_default();

            if !text.trim().is_empty() {
                seeds.push(EventSeed {
                    event_type: "assistant_output",
                    stream: "stdout",
                    text,
                });
            }

            seeds
        }
        // 3.8: approval_requested — Claude Code emits a "tool_use_request"
        // or similar event when it needs operator approval in non-auto modes.
        Some("tool_use_request") | Some("permission_request") => {
            let tool_name = value
                .get("tool")
                .and_then(Value::as_str)
                .or_else(|| value.get("name").and_then(Value::as_str))
                .unwrap_or("unknown");
            vec![EventSeed {
                event_type: "approval_requested",
                stream: "system",
                text: format!("Approval requested for: {tool_name}"),
            }]
        }
        Some("result") => Vec::new(),
        _ => Vec::new(),
    }
}

fn parse_codex_event(value: &Value) -> Vec<EventSeed> {
    match value.get("type").and_then(Value::as_str) {
        Some("item.completed") => {
            let item_type = value
                .get("item")
                .and_then(|item| item.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("");

            match item_type {
                "agent_message" => {
                    let text = value
                        .get("item")
                        .and_then(|item| item.get("text"))
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    if text.trim().is_empty() {
                        Vec::new()
                    } else {
                        vec![EventSeed {
                            event_type: "assistant_output",
                            stream: "stdout",
                            text: text.to_string(),
                        }]
                    }
                }
                // 3.8: Codex emits tool_call items when executing code
                "tool_call" | "function_call" => {
                    vec![EventSeed {
                        event_type: "phase_change",
                        stream: "system",
                        text: "coding".to_string(),
                    }]
                }
                _ => Vec::new(),
            }
        }
        // 3.8: Codex approval events
        Some("approval_requested") | Some("tool_approval") => {
            let tool_name = value
                .get("tool")
                .and_then(Value::as_str)
                .or_else(|| value.get("name").and_then(Value::as_str))
                .unwrap_or("unknown");
            vec![EventSeed {
                event_type: "approval_requested",
                stream: "system",
                text: format!("Approval requested for: {tool_name}"),
            }]
        }
        _ => Vec::new(),
    }
}

fn parse_gemini_event(value: &Value) -> Vec<EventSeed> {
    match value.get("type").and_then(Value::as_str) {
        Some("message") if value.get("role").and_then(Value::as_str) == Some("assistant") => {
            let text = value
                .get("content")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if text.trim().is_empty() {
                Vec::new()
            } else {
                vec![EventSeed {
                    event_type: "assistant_output",
                    stream: "stdout",
                    text: text.to_string(),
                }]
            }
        }
        Some("result") => Vec::new(),
        _ => Vec::new(),
    }
}

async fn insert_run(db_pool: Option<&SqlitePool>, summary: &AgentRunSummary) -> Result<(), String> {
    let Some(pool) = db_pool else {
        return Ok(());
    };

    sqlx::query(
        r#"
        INSERT INTO agent_runs (
            id, provider_id, session_id, prompt, status, approval_mode, cwd, started_at, ended_at, exit_code, error
        ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&summary.run_id)
    .bind(&summary.provider_id)
    .bind(&summary.session_id)
    .bind(&summary.prompt)
    .bind(&summary.status)
    .bind(&summary.approval_mode)
    .bind(&summary.cwd)
    .bind(&summary.started_at)
    .bind(&summary.ended_at)
    .bind(summary.exit_code)
    .bind(&summary.error)
    .execute(pool)
    .await
    .map_err(|err| err.to_string())?;

    Ok(())
}

async fn update_run_completion(
    db_pool: Option<&SqlitePool>,
    run_id: &str,
    status: &str,
    ended_at: Option<&str>,
    exit_code: Option<i32>,
    error: Option<&str>,
) -> Result<(), String> {
    let Some(pool) = db_pool else {
        return Ok(());
    };

    sqlx::query(
        r#"
        UPDATE agent_runs
        SET status = ?, ended_at = ?, exit_code = ?, error = ?
        WHERE id = ?
        "#,
    )
    .bind(status)
    .bind(ended_at)
    .bind(exit_code)
    .bind(error)
    .bind(run_id)
    .execute(pool)
    .await
    .map_err(|err| err.to_string())?;

    Ok(())
}

async fn mark_run_start_failure(
    db_pool: Option<&SqlitePool>,
    summary: &mut AgentRunSummary,
    error: &str,
) -> Result<(), String> {
    summary.status = "failed".to_string();
    summary.ended_at = Some(Utc::now().to_rfc3339());
    summary.error = Some(error.to_string());
    update_run_completion(
        db_pool,
        &summary.run_id,
        &summary.status,
        summary.ended_at.as_deref(),
        None,
        summary.error.as_deref(),
    )
    .await
}

fn next_sequence(counter: &Arc<AtomicI64>) -> i64 {
    counter.fetch_add(1, Ordering::Relaxed)
}

fn extract_run_output(events: &[AgentRunEvent], summary: &AgentRunSummary) -> String {
    let assistant_output = events
        .iter()
        .filter(|event| event.event_type == "assistant_output")
        .filter_map(|event| {
            let trimmed = event.text.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        })
        .collect::<Vec<_>>();
    if !assistant_output.is_empty() {
        return assistant_output.join("\n\n");
    }

    let stderr_output = events
        .iter()
        .filter(|event| event.event_type == "stderr")
        .filter_map(|event| {
            let trimmed = event.text.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_string())
        })
        .collect::<Vec<_>>();
    if !stderr_output.is_empty() {
        return stderr_output.join("\n");
    }

    summary.error.clone().unwrap_or_else(|| {
        events
            .iter()
            .rev()
            .find(|event| event.event_type == "completion" || event.event_type == "status")
            .map(|event| event.text.clone())
            .unwrap_or_default()
    })
}

async fn persist_and_optionally_emit_event(
    db_pool: Option<&SqlitePool>,
    app_handle: Option<&AppHandle>,
    event: AgentRunEvent,
) {
    persist_event(db_pool, &event).await;
    emit_live_event(app_handle, &event);
}

async fn persist_event(db_pool: Option<&SqlitePool>, event: &AgentRunEvent) {
    if let Some(pool) = db_pool {
        let _ = sqlx::query(
            r#"
            INSERT INTO agent_events (
                id, run_id, provider_id, seq, event_type, stream, text, created_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)
            "#,
        )
        .bind(&event.id)
        .bind(&event.run_id)
        .bind(&event.provider_id)
        .bind(event.seq)
        .bind(&event.event_type)
        .bind(&event.stream)
        .bind(&event.text)
        .bind(&event.created_at)
        .execute(pool)
        .await;
    }
}

fn emit_live_event(app_handle: Option<&AppHandle>, event: &AgentRunEvent) {
    if let Some(app_handle) = app_handle {
        let _ = app_handle.emit(AGENT_RUN_EVENT_NAME, event);
    }
}

fn spawn_live_event_pump(queue: LiveEventQueue, app_handle: AppHandle) -> JoinHandle<()> {
    tokio::spawn(async move {
        while let Some(event) = queue.next_event().await {
            emit_live_event(Some(&app_handle), &event);
        }
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::platform::{
        AuthStatus, DetectionResult, DiscoveryTier, SidecarDetector, SidecarError, SidecarResult,
        VersionStatus,
    };
    use crate::supervisor::detection::DetectionManager;
    use async_trait::async_trait;
    use sqlx::sqlite::SqlitePoolOptions;

    #[derive(Default)]
    struct StubDetector {
        detection: Option<DetectionResult>,
    }

    #[async_trait]
    impl SidecarDetector for StubDetector {
        async fn detect(
            &self,
            binary_name: &str,
            _explicit_path: Option<&str>,
        ) -> SidecarResult<DetectionResult> {
            self.detection
                .clone()
                .ok_or_else(|| SidecarError::NotFound(binary_name.to_string()))
        }

        async fn check_version(&self, binary_path: &str) -> SidecarResult<VersionStatus> {
            match &self.detection {
                Some(result) if result.path == PathBuf::from(binary_path) => {
                    Ok(result.version.clone())
                }
                _ => Err(SidecarError::NotFound(binary_path.to_string())),
            }
        }

        async fn probe_auth(&self, binary_path: &str) -> SidecarResult<AuthStatus> {
            match &self.detection {
                Some(result) if result.path == PathBuf::from(binary_path) => {
                    Ok(result.auth.clone())
                }
                _ => Err(SidecarError::NotFound(binary_path.to_string())),
            }
        }
    }

    fn write_test_script(name: &str, body: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kartix-agent-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();

        let path = dir.join(name);
        fs::write(&path, body).unwrap();

        let mut perms = fs::metadata(&path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&path, perms).unwrap();
        path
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

    fn test_agent_event(seq: i64) -> AgentRunEvent {
        AgentRunEvent {
            id: Uuid::new_v4().to_string(),
            run_id: "run-1".to_string(),
            provider_id: "codex_cli".to_string(),
            seq,
            event_type: "assistant_output".to_string(),
            stream: "stdout".to_string(),
            text: format!("chunk-{seq}"),
            created_at: Utc::now().to_rfc3339(),
        }
    }

    #[test]
    fn builds_safe_codex_command_spec() {
        let cwd = PathBuf::from("/tmp/project");
        let spec = build_command_spec(
            "codex_cli",
            &cwd,
            ApprovalMode::Edit,
            "Explain the failing test".to_string(),
        )
        .expect("codex command spec should build");

        assert_eq!(
            spec.args,
            vec![
                "-a",
                "never",
                "-s",
                "workspace-write",
                "exec",
                "-C",
                "/tmp/project",
                "--json",
                "-",
            ]
        );
        assert_eq!(spec.stdin_prompt, "Explain the failing test");
    }

    #[test]
    fn parses_gemini_assistant_json() {
        let events = normalize_line(
            "gemini_cli",
            "stdout",
            r#"{"type":"message","role":"assistant","content":"OK","delta":true}"#,
        );

        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_type, "assistant_output");
        assert_eq!(events[0].text, "OK");
    }

    #[tokio::test]
    async fn live_event_queue_drops_oldest_and_reports_degradation_once() {
        let queue = LiveEventQueue::new(2);

        assert!(!queue.enqueue(test_agent_event(1)).await);
        assert!(!queue.enqueue(test_agent_event(2)).await);
        assert!(queue.enqueue(test_agent_event(3)).await);
        assert!(!queue.enqueue(test_agent_event(4)).await);

        queue.close().await;

        let first = queue
            .next_event()
            .await
            .expect("queue should keep newer event");
        let second = queue
            .next_event()
            .await
            .expect("queue should keep newest event");

        assert_eq!(first.seq, 3);
        assert_eq!(second.seq, 4);
        assert!(queue.next_event().await.is_none());
    }

    #[tokio::test]
    async fn execute_agent_run_blocking_uses_explicit_path_override_and_persists_events() {
        let script = write_test_script(
            "codex",
            r#"#!/bin/sh
if [ "$1" = "--version" ]; then
  echo "codex 0.1.0"
  exit 0
fi
cat >/dev/null
echo '{"type":"item.completed","item":{"type":"agent_message","text":"Workflow-ready output"}}'
"#,
        );
        let working_dir = script
            .parent()
            .expect("script should have a parent directory")
            .to_string_lossy()
            .to_string();
        let pool = test_pool().await;
        let platform = crate::platform::create_platform();
        let manager = DetectionManager::new(platform.sidecar, None);
        let supervisor_manager = SupervisorManager::new();
        manager
            .set_explicit_paths(HashMap::from([(
                "codex_cli".to_string(),
                script.display().to_string(),
            )]))
            .await;

        let result = execute_agent_run_blocking(
            &supervisor_manager,
            &manager,
            &KartixConfig::default(),
            Some(pool.clone()),
            StartAgentRunRequest {
                provider_id: "codex_cli".to_string(),
                prompt: "Explain the patch".to_string(),
                session_id: Some("pane-1".to_string()),
                working_dir: Some(working_dir),
                approval_mode: Some("review".to_string()),
            },
        )
        .await
        .expect("blocking agent run should succeed");

        assert_eq!(result.summary.status, "completed");
        assert_eq!(result.summary.provider_id, "codex_cli");
        assert_eq!(result.output, "Workflow-ready output");

        let runs = list_agent_runs(Some(&pool), 10)
            .await
            .expect("agent runs should load");
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].run_id, result.summary.run_id);

        let events = get_agent_run_events(Some(&pool), &result.summary.run_id)
            .await
            .expect("agent events should load");
        assert!(events
            .iter()
            .any(|event| event.event_type == "assistant_output"
                && event.text.contains("Workflow-ready output")));
        assert!(events.iter().any(|event| event.event_type == "completion"
            && event.text.contains("Run completed with exit code 0")));

        let _ = fs::remove_dir_all(script.parent().unwrap());
    }

    #[tokio::test]
    async fn history_queries_require_sqlite_persistence() {
        let runs_error = list_agent_runs(None, 10)
            .await
            .expect_err("history queries should fail without SQLite");
        assert_eq!(runs_error, "Agent run history requires SQLite persistence");

        let events_error = get_agent_run_events(None, "run-1")
            .await
            .expect_err("transcript queries should fail without SQLite");
        assert_eq!(
            events_error,
            "Agent run transcripts require SQLite persistence"
        );
    }

    #[tokio::test]
    async fn execute_agent_run_blocking_rejects_sdk_surfaces_before_detection() {
        let platform = crate::platform::create_platform();
        let manager = DetectionManager::new(platform.sidecar, None);
        let supervisor_manager = SupervisorManager::new();

        let error = execute_agent_run_blocking(
            &supervisor_manager,
            &manager,
            &KartixConfig::default(),
            None,
            StartAgentRunRequest {
                provider_id: "claude_agent_sdk".to_string(),
                prompt: "Explain the failing test".to_string(),
                session_id: None,
                working_dir: None,
                approval_mode: Some("review".to_string()),
            },
        )
        .await
        .expect_err("sdk surfaces must stay outside the CLI run path");

        assert!(error.contains("not a CLI surface"));
    }

    #[tokio::test]
    async fn start_agent_run_marks_spawn_failures_as_failed_in_history() {
        let missing_binary = std::env::temp_dir()
            .join(format!("kartix-missing-sidecar-{}", Uuid::new_v4()))
            .join("codex");
        let detection_manager = DetectionManager::new(
            Box::new(StubDetector {
                detection: Some(DetectionResult {
                    path: missing_binary,
                    tier: DiscoveryTier::ExplicitPath,
                    version: VersionStatus::KnownGood("0.1.0".to_string()),
                    auth: AuthStatus::Authenticated,
                }),
            }),
            None,
        );
        let pool = test_pool().await;
        let supervisor_manager = SupervisorManager::new();

        let error = execute_agent_run_blocking(
            &supervisor_manager,
            &detection_manager,
            &KartixConfig::default(),
            Some(pool.clone()),
            StartAgentRunRequest {
                provider_id: "codex_cli".to_string(),
                prompt: "Explain the failing test".to_string(),
                session_id: Some("pane-1".to_string()),
                working_dir: Some(std::env::temp_dir().display().to_string()),
                approval_mode: Some("review".to_string()),
            },
        )
        .await
        .expect_err("missing sidecar binary should fail to start");

        assert!(error.contains("failed to spawn sidecar"));

        let runs = list_agent_runs(Some(&pool), 10)
            .await
            .expect("failed runs should still be queryable");
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].status, "failed");
        assert!(runs[0].ended_at.is_some());
        assert_eq!(runs[0].error.as_deref(), Some(error.as_str()));
    }
}
