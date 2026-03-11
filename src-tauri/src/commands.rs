// src-tauri/src/commands.rs
//
// Tauri command handlers (IPC). These are the bridge between the frontend
// and the Rust backend.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use async_trait::async_trait;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::config::schema::KartixConfig;
use crate::config::schema::PersistedAgentInstallCheck;
use crate::error::CommandError;
use crate::logging::recovery::{self, CrashState};
use crate::platform::sidecar_detect::{AuthStatus, DetectionResult, DiscoveryTier, VersionStatus};
use crate::provider::ensure_available_cli_surface;
use crate::pty::PtyMultiplexer;
use crate::secrets::SecretsManager;
use crate::supervisor::detection::{CliDetectionResult, DetectionManager};
use crate::supervisor::SupervisorManager;
use crate::transport::paste::PasteHandler;
use crate::transport::pty_bridge::{PtyBridge, ResizeCoalescer};
use crate::{agent, agent::AgentRunManager, workflow};

// ---------------------------------------------------------------------------
// Shared app state (managed by Tauri)
// ---------------------------------------------------------------------------

pub struct AppState {
    pub multiplexer: Arc<PtyMultiplexer>,
    pub resize_coalescer: ResizeCoalescer,
    pub paste_handler: PasteHandler,
    pub detection_manager: DetectionManager,
    pub supervisor_manager: SupervisorManager,
    pub agent_run_manager: AgentRunManager,
    pub config: parking_lot::RwLock<KartixConfig>,
    pub resolved_shell: Arc<tokio::sync::OnceCell<String>>,
    pub secrets_manager: SecretsManager,
    pub db_pool: Arc<tokio::sync::OnceCell<sqlx::SqlitePool>>,
    pub recovered_crash_state: parking_lot::Mutex<Option<CrashState>>,
    pub last_frontend_crash_state: parking_lot::Mutex<Option<CrashState>>,
    pub agent_bootstrap_lock: tokio::sync::Mutex<()>,
    #[allow(dead_code)]
    pub bridge: PtyBridge,
}

impl AppState {
    /// Non-blocking access to the database pool. Returns `None` if the
    /// pool has not finished initializing yet.
    pub fn db(&self) -> Option<&sqlx::SqlitePool> {
        self.db_pool.get()
    }

    /// Wait for the resolved default shell. If init has already completed
    /// this returns immediately.
    pub async fn shell(&self) -> &str {
        self.resolved_shell
            .get_or_init(|| async { "/bin/zsh".to_string() })
            .await
    }
}

struct BlockingWorkflowRunner {
    detection_manager: DetectionManager,
    supervisor_manager: SupervisorManager,
    config: KartixConfig,
    db_pool: sqlx::SqlitePool,
}

#[async_trait]
impl workflow::WorkflowStepRunner for BlockingWorkflowRunner {
    async fn run_step(
        &self,
        request: workflow::WorkflowStepRunRequest,
    ) -> Result<workflow::WorkflowStepRunResult, String> {
        let result = agent::execute_agent_run_blocking(
            &self.supervisor_manager,
            &self.detection_manager,
            &self.config,
            Some(self.db_pool.clone()),
            agent::StartAgentRunRequest {
                provider_id: request.provider_id,
                prompt: request.prompt,
                session_id: request.session_id,
                working_dir: request.working_dir,
                approval_mode: request.approval_mode,
            },
        )
        .await?;

        Ok(workflow::WorkflowStepRunResult {
            output: result.output,
            agent_run_id: Some(result.summary.run_id),
        })
    }
}

// ---------------------------------------------------------------------------
// PTY commands
// ---------------------------------------------------------------------------

/// Create a new PTY session. Returns the session ID.
#[tauri::command]
pub async fn create_pty(
    state: State<'_, AppState>,
    working_dir: Option<String>,
) -> Result<String, CommandError> {
    let dir = working_dir
        .map(PathBuf::from)
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")));

    // Use configured shell, falling back to the lazily-resolved default
    let shell = state
        .config
        .read()
        .terminal
        .default_shell
        .clone()
        .unwrap_or_else(|| {
            state
                .resolved_shell
                .get()
                .cloned()
                .unwrap_or_else(|| "/bin/zsh".to_string())
        });
    let launch = crate::pty::shell_bootstrap::build_shell_spawn_request(&shell, &dir)
        .map_err(|e| CommandError::fatal("pty_creation_failed", e))?;

    let session_id = state
        .multiplexer
        .create_session_with_request(launch.request, &launch.display_shell)
        .map_err(|e| CommandError::fatal("pty_creation_failed", e.to_string()))?;

    if let Err(error) =
        register_live_pty_session(state.db(), &session_id, &dir, &launch.display_shell).await
    {
        let _ = state.multiplexer.close_and_remove_session(&session_id);
        return Err(CommandError::fatal("db_error", error));
    }

    Ok(session_id)
}

/// Write data (user input) to a PTY session.
#[tauri::command]
pub fn write_pty(
    state: State<'_, AppState>,
    session_id: String,
    data: String,
) -> Result<(), CommandError> {
    state
        .multiplexer
        .write_to_session(&session_id, data.as_bytes())
        .map_err(|e| CommandError::fatal("session_not_found", e.to_string()))
}

/// Resize a PTY session. Uses resize coalescing (50ms debounce).
#[tauri::command]
pub fn resize_pty(
    state: State<'_, AppState>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), CommandError> {
    state
        .resize_coalescer
        .request_resize(&session_id, cols, rows);
    Ok(())
}

/// Close a PTY session and remove it from the session map.
#[tauri::command]
pub fn close_pty(state: State<'_, AppState>, session_id: String) -> Result<(), CommandError> {
    match state.multiplexer.close_and_remove_session(&session_id) {
        Ok(()) => Ok(()),
        Err(crate::pty::session::SessionError::NotFound(_)) => {
            Err(CommandError::fatal("session_not_found", session_id))
        }
        Err(crate::pty::session::SessionError::CloseFailed(message)) => {
            Err(CommandError::fatal("session_close_failed", message))
        }
        Err(error) => Err(CommandError::fatal(
            "session_close_failed",
            error.to_string(),
        )),
    }
}

// ---------------------------------------------------------------------------
// Paste command
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasteResult {
    pub success: bool,
    pub confirm_required: bool,
    pub size: Option<usize>,
}

/// Paste text into a PTY session with chunking and bracketed paste mode.
/// Returns confirm_required=true if the paste exceeds 100KB and needs user confirmation.
#[tauri::command]
pub fn paste_to_pty(
    state: State<'_, AppState>,
    session_id: String,
    data: String,
    confirmed: Option<bool>,
) -> Result<PasteResult, CommandError> {
    let result = if confirmed.unwrap_or(false) {
        state
            .paste_handler
            .handle_paste_confirmed(&session_id, data)
    } else {
        state.paste_handler.handle_paste(&session_id, data)
    };

    match result {
        Ok(()) => Ok(PasteResult {
            success: true,
            confirm_required: false,
            size: None,
        }),
        Err(crate::transport::paste::PasteError::ConfirmRequired { size }) => Ok(PasteResult {
            success: false,
            confirm_required: true,
            size: Some(size),
        }),
        Err(e) => Err(CommandError::fatal("paste_failed", e.to_string())),
    }
}

// ---------------------------------------------------------------------------
// Agent detection commands
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub id: String,
    pub name: String,
    pub status: String,
    pub version: Option<String>,
    pub auth_status: String,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentSettings {
    pub cli_paths: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub detected_cli_paths: std::collections::HashMap<String, String>,
    #[serde(default)]
    pub install_checks: std::collections::HashMap<String, AgentInstallCheck>,
    #[serde(default)]
    pub bootstrap_completed_at: Option<String>,
    pub default_provider: String,
    pub default_approval_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AgentInstallCheck {
    pub status: String,
    pub auth_status: String,
    pub version: Option<String>,
    pub path: Option<String>,
    pub discovery_tier: Option<String>,
    pub checked_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SessionExportFormat {
    Markdown,
    PlainText,
    Json,
}

/// Detect available AI agents on the system.
/// Uses the actual DetectionManager with lazy 3-tier discovery.
#[tauri::command]
pub async fn detect_agents(state: State<'_, AppState>) -> Result<Vec<AgentInfo>, CommandError> {
    ensure_agent_installation_bootstrap(state.inner()).await?;
    let registry = crate::provider::registry::Registry::load();

    let results = state.detection_manager.detect_all_clis(&registry).await;
    let available_ids = registry
        .list_available_surface_ids()
        .into_iter()
        .filter(|(_, surface)| surface.transport == crate::provider::Transport::Cli)
        .map(|(id, _)| id)
        .collect::<std::collections::HashSet<_>>();

    let agents: Vec<AgentInfo> = results
        .into_iter()
        .filter(|result| available_ids.contains(result.cli_id.as_str()))
        .map(|result| build_agent_info(&registry, result))
        .collect();

    Ok(agents)
}

fn canonical_cli_path_key(key: &str) -> String {
    match key {
        "claude" | "claude_code_cli" => "claude_code_cli".to_string(),
        "codex" | "codex_cli" => "codex_cli".to_string(),
        "gemini" | "gemini_cli" => "gemini_cli".to_string(),
        other => other.to_string(),
    }
}

fn normalize_cli_paths(
    paths: &std::collections::HashMap<String, String>,
) -> Result<std::collections::HashMap<String, String>, String> {
    let mut normalized = std::collections::HashMap::new();
    for (key, value) in paths {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !Path::new(trimmed).is_absolute() {
            return Err(format!(
                "Explicit path override for `{}` must be an absolute path",
                canonical_cli_path_key(key)
            ));
        }
        normalized.insert(canonical_cli_path_key(key), trimmed.to_string());
    }
    Ok(normalized)
}

fn validate_default_provider(provider_id: &str) -> Result<(), String> {
    let registry = crate::provider::registry::Registry::load();
    let surface = registry
        .get_surface(provider_id)
        .ok_or_else(|| format!("Unknown provider `{provider_id}`"))?;
    ensure_available_cli_surface(provider_id, surface, "the default operator")
}

fn validate_workflow_providers(request: &workflow::WorkflowRunRequest) -> Result<(), String> {
    let registry = crate::provider::registry::Registry::load();

    for stage in &request.stages {
        for step in &stage.steps {
            let surface = registry
                .get_surface(&step.provider_id)
                .ok_or_else(|| format!("Unknown provider `{}`", step.provider_id))?;
            ensure_available_cli_surface(&step.provider_id, surface, "workflow runs")?;
        }
    }

    Ok(())
}

fn validate_default_approval_mode(mode: &str) -> Result<(), String> {
    match mode {
        "review" | "edit" | "full_auto" => Ok(()),
        other => Err(format!("Unknown approval mode `{other}`")),
    }
}

fn version_string(version: &VersionStatus) -> String {
    match version {
        VersionStatus::KnownGood(value)
        | VersionStatus::UnknownButNewer(value)
        | VersionStatus::KnownBad(value)
        | VersionStatus::TooOld(value) => value.clone(),
    }
}

fn status_from_version(version: &VersionStatus) -> &'static str {
    match version {
        VersionStatus::KnownGood(_) => "detected",
        VersionStatus::UnknownButNewer(_) => "detected_warn",
        VersionStatus::KnownBad(_) => "version_bad",
        VersionStatus::TooOld(_) => "version_old",
    }
}

fn auth_status_string(auth: &AuthStatus) -> &'static str {
    match auth {
        AuthStatus::Authenticated => "authenticated",
        AuthStatus::Unauthenticated => "unauthenticated",
        AuthStatus::Unknown => "unknown",
    }
}

fn discovery_tier_string(tier: &DiscoveryTier) -> &'static str {
    match tier {
        DiscoveryTier::ExplicitPath => "explicit_path",
        DiscoveryTier::BootstrapSnapshot => "bootstrap_snapshot",
        DiscoveryTier::LoginShellPath => "login_shell_path",
        DiscoveryTier::KnownLocationScan => "known_location_scan",
    }
}

fn build_agent_info(
    registry: &crate::provider::registry::Registry,
    result: CliDetectionResult,
) -> AgentInfo {
    let cli_id = result.cli_id;
    let (status, version, auth_status, path) = match &result.detection_result {
        Some(det) => (
            status_from_version(&det.version).to_string(),
            Some(version_string(&det.version)),
            auth_status_string(&det.auth).to_string(),
            Some(det.path.to_string_lossy().to_string()),
        ),
        None => ("not_found".to_string(), None, "unknown".to_string(), None),
    };

    AgentInfo {
        id: cli_id.clone(),
        name: registry
            .get_surface(&cli_id)
            .map(|surface| surface.display_name.clone())
            .unwrap_or(cli_id),
        status,
        version,
        auth_status,
        path,
    }
}

fn persisted_install_check_from_detection(
    detection: Option<&DetectionResult>,
    checked_at: &str,
) -> PersistedAgentInstallCheck {
    match detection {
        Some(detection) => PersistedAgentInstallCheck {
            status: status_from_version(&detection.version).to_string(),
            auth_status: auth_status_string(&detection.auth).to_string(),
            version: Some(version_string(&detection.version)),
            path: Some(detection.path.to_string_lossy().to_string()),
            discovery_tier: Some(discovery_tier_string(&detection.tier).to_string()),
            checked_at: checked_at.to_string(),
        },
        None => PersistedAgentInstallCheck {
            status: "not_found".to_string(),
            auth_status: "unknown".to_string(),
            version: None,
            path: None,
            discovery_tier: None,
            checked_at: checked_at.to_string(),
        },
    }
}

fn api_install_check_from_persisted(record: &PersistedAgentInstallCheck) -> AgentInstallCheck {
    AgentInstallCheck {
        status: record.status.clone(),
        auth_status: record.auth_status.clone(),
        version: record.version.clone(),
        path: record.path.clone(),
        discovery_tier: record.discovery_tier.clone(),
        checked_at: record.checked_at.clone(),
    }
}

fn available_cli_surface_ids(registry: &crate::provider::registry::Registry) -> Vec<String> {
    registry
        .list_available_surface_ids()
        .into_iter()
        .filter(|(_, surface)| surface.transport == crate::provider::Transport::Cli)
        .map(|(id, _)| id.to_string())
        .collect()
}

fn agent_bootstrap_needed(config: &KartixConfig, available_surface_ids: &[String]) -> bool {
    if config.agents.bootstrap_completed_at.is_none() {
        return true;
    }

    available_surface_ids.iter().any(|id| {
        !config.agents.install_checks.contains_key(id)
            || (!config.agents.detected_cli_paths.contains_key(id)
                && config
                    .agents
                    .install_checks
                    .get(id)
                    .and_then(|entry| entry.path.as_ref())
                    .is_some())
    })
}

fn build_agent_install_snapshot(
    results: &[CliDetectionResult],
    available_surface_ids: &[String],
    checked_at: &str,
) -> (
    std::collections::HashMap<String, String>,
    std::collections::HashMap<String, PersistedAgentInstallCheck>,
) {
    let available = available_surface_ids
        .iter()
        .cloned()
        .collect::<std::collections::HashSet<_>>();
    let mut detected_cli_paths = std::collections::HashMap::new();
    let mut install_checks = std::collections::HashMap::new();

    for result in results {
        if !available.contains(&result.cli_id) {
            continue;
        }

        let install_check =
            persisted_install_check_from_detection(result.detection_result.as_ref(), checked_at);
        if let Some(path) = install_check.path.clone() {
            detected_cli_paths.insert(result.cli_id.clone(), path);
        }
        install_checks.insert(result.cli_id.clone(), install_check);
    }

    for cli_id in available_surface_ids {
        install_checks
            .entry(cli_id.clone())
            .or_insert_with(|| persisted_install_check_from_detection(None, checked_at));
    }

    (detected_cli_paths, install_checks)
}

async fn ensure_agent_installation_bootstrap(state: &AppState) -> Result<(), CommandError> {
    let registry = crate::provider::registry::Registry::load();
    let available_surface_ids = available_cli_surface_ids(&registry);
    {
        let config = state.config.read();
        if !agent_bootstrap_needed(&config, &available_surface_ids) {
            return Ok(());
        }
    }

    let _guard = state.agent_bootstrap_lock.lock().await;
    {
        let config = state.config.read();
        if !agent_bootstrap_needed(&config, &available_surface_ids) {
            return Ok(());
        }
    }

    let checked_at = Utc::now().to_rfc3339();
    let results = state.detection_manager.detect_all_clis(&registry).await;
    let (detected_cli_paths, install_checks) =
        build_agent_install_snapshot(&results, &available_surface_ids, &checked_at);

    let mut next_config = state.config.read().clone();
    next_config.agents.detected_cli_paths = detected_cli_paths.clone();
    next_config.agents.install_checks = install_checks;
    next_config.agents.bootstrap_completed_at = Some(checked_at);
    crate::config::schema::save(&crate::config::schema::config_path(), &next_config)
        .map_err(|error| CommandError::fatal("config_error", error.to_string()))?;

    state
        .detection_manager
        .set_detected_paths(detected_cli_paths)
        .await;
    state.detection_manager.clear_cache().await;
    *state.config.write() = next_config;
    Ok(())
}

fn build_agent_settings(config: &KartixConfig) -> Result<AgentSettings, CommandError> {
    Ok(AgentSettings {
        cli_paths: normalize_cli_paths(&config.agents.cli_paths)
            .map_err(|e| CommandError::fatal("config_error", e))?,
        detected_cli_paths: normalize_cli_paths(&config.agents.detected_cli_paths)
            .map_err(|e| CommandError::fatal("config_error", e))?,
        install_checks: config
            .agents
            .install_checks
            .iter()
            .map(|(provider_id, record)| {
                (
                    canonical_cli_path_key(provider_id),
                    api_install_check_from_persisted(record),
                )
            })
            .collect(),
        bootstrap_completed_at: config.agents.bootstrap_completed_at.clone(),
        default_provider: config.agents.default_provider.clone(),
        default_approval_mode: config.agents.default_approval_mode.clone(),
    })
}

fn resolve_live_session_working_dir(
    multiplexer: &PtyMultiplexer,
    requested_working_dir: Option<&str>,
    session_id: Option<&str>,
) -> Result<Option<String>, String> {
    if let Some(path) = requested_working_dir {
        let trimmed = path.trim();
        if !trimmed.is_empty() && trimmed != "~" {
            return Ok(Some(trimmed.to_string()));
        }
    }

    let Some(session_id) = session_id.filter(|id| !id.trim().is_empty()) else {
        return Ok(None);
    };

    multiplexer
        .manager()
        .sessions_map()
        .read()
        .get(session_id)
        .map(|session| Some(session.working_dir.to_string_lossy().to_string()))
        .ok_or_else(|| {
            format!(
                "Working directory was omitted and active PTY session `{session_id}` was not found"
            )
        })
}

fn hydrate_agent_request_working_dir(
    multiplexer: &PtyMultiplexer,
    mut request: agent::StartAgentRunRequest,
) -> Result<agent::StartAgentRunRequest, String> {
    request.working_dir = resolve_live_session_working_dir(
        multiplexer,
        request.working_dir.as_deref(),
        request.session_id.as_deref(),
    )?;
    Ok(request)
}

fn hydrate_workflow_request_working_dir(
    multiplexer: &PtyMultiplexer,
    mut request: workflow::WorkflowRunRequest,
) -> Result<workflow::WorkflowRunRequest, String> {
    request.working_dir = resolve_live_session_working_dir(
        multiplexer,
        request.working_dir.as_deref(),
        request.session_id.as_deref(),
    )?;
    Ok(request)
}

async fn register_live_pty_session(
    db_pool: Option<&sqlx::SqlitePool>,
    session_id: &str,
    working_dir: &Path,
    shell: &str,
) -> Result<(), String> {
    let Some(pool) = db_pool else {
        return Ok(());
    };

    let working_dir_str = working_dir.to_string_lossy().to_string();
    crate::session::history::ensure_session_row(
        pool,
        session_id,
        &working_dir_str,
        Some(shell),
        Utc::now(),
    )
    .await
}

#[tauri::command]
pub async fn get_agent_settings(state: State<'_, AppState>) -> Result<AgentSettings, CommandError> {
    ensure_agent_installation_bootstrap(state.inner()).await?;
    let config = state.config.read().clone();
    build_agent_settings(&config)
}

#[tauri::command]
pub async fn save_agent_settings(
    state: State<'_, AppState>,
    settings: AgentSettings,
) -> Result<AgentSettings, CommandError> {
    validate_default_provider(&settings.default_provider)
        .map_err(|e| CommandError::fatal("config_error", e))?;
    validate_default_approval_mode(&settings.default_approval_mode)
        .map_err(|e| CommandError::fatal("config_error", e))?;

    let normalized_paths = normalize_cli_paths(&settings.cli_paths)
        .map_err(|e| CommandError::fatal("config_error", e))?;
    let mut next_config = state.config.read().clone();
    next_config.agents.cli_paths = normalized_paths.clone();
    next_config.agents.default_provider = settings.default_provider.clone();
    next_config.agents.default_approval_mode = settings.default_approval_mode.clone();
    crate::config::schema::save(&crate::config::schema::config_path(), &next_config)
        .map_err(|error| CommandError::fatal("config_error", error.to_string()))?;

    state
        .detection_manager
        .set_explicit_paths(normalized_paths.clone())
        .await;
    state.detection_manager.clear_cache().await;
    *state.config.write() = next_config;
    build_agent_settings(&state.config.read())
}

// ---------------------------------------------------------------------------
// General config commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn get_general_config(
    state: State<'_, AppState>,
) -> Result<crate::config::GeneralConfig, CommandError> {
    let config = state.config.read();
    Ok(crate::config::GeneralConfig::from_kartix(&config))
}

#[tauri::command]
pub async fn save_general_config(
    state: State<'_, AppState>,
    config: crate::config::GeneralConfig,
) -> Result<(), CommandError> {
    config
        .validate()
        .map_err(|e| CommandError::fatal("config_error", e))?;

    let mut next_config = state.config.read().clone();
    config.apply_to(&mut next_config);
    crate::config::schema::save(&crate::config::schema::config_path(), &next_config)
        .map_err(|error| CommandError::fatal("config_error", error.to_string()))?;
    *state.config.write() = next_config;
    Ok(())
}

#[tauri::command]
pub async fn list_command_history(
    state: State<'_, AppState>,
    session_id: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<crate::session::history::CommandRecord>, CommandError> {
    let pool = state.db().ok_or_else(|| {
        CommandError::recoverable(
            "db_initializing",
            "Database is still initializing, please retry shortly",
        )
        .with_retry_hint("retry_after_1s")
    })?;
    let limit = limit.unwrap_or(50);

    match session_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(session_id) => crate::session::history::recent_commands(pool, session_id, limit)
            .await
            .map_err(|e| CommandError::fatal("db_error", e)),
        None => crate::session::history::recent_commands_all(pool, limit)
            .await
            .map_err(|e| CommandError::fatal("db_error", e)),
    }
}

#[tauri::command]
pub async fn search_command_history(
    state: State<'_, AppState>,
    query: String,
    session_id: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<crate::session::history::CommandRecord>, CommandError> {
    let pool = state.db().ok_or_else(|| {
        CommandError::recoverable(
            "db_initializing",
            "Database is still initializing, please retry shortly",
        )
        .with_retry_hint("retry_after_1s")
    })?;
    let trimmed_query = query.trim();
    let limit = limit.unwrap_or(50);

    if trimmed_query.is_empty() {
        return match session_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            Some(session_id) => crate::session::history::recent_commands(pool, session_id, limit)
                .await
                .map_err(|e| CommandError::fatal("db_error", e)),
            None => crate::session::history::recent_commands_all(pool, limit)
                .await
                .map_err(|e| CommandError::fatal("db_error", e)),
        };
    }

    match session_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(session_id) => crate::session::history::search_commands_in_session(
            pool,
            session_id,
            trimmed_query,
            limit,
        )
        .await
        .map_err(|e| CommandError::fatal("db_error", e)),
        None => crate::session::history::search_commands(pool, trimmed_query, limit)
            .await
            .map_err(|e| CommandError::fatal("db_error", e)),
    }
}

#[tauri::command]
pub async fn export_session_history(
    state: State<'_, AppState>,
    session_id: String,
    format: SessionExportFormat,
) -> Result<crate::session::export::ExportResult, CommandError> {
    let pool = state.db().ok_or_else(|| {
        CommandError::recoverable(
            "db_initializing",
            "Database is still initializing, please retry shortly",
        )
        .with_retry_hint("retry_after_1s")
    })?;

    let format = match format {
        SessionExportFormat::Markdown => crate::session::export::ExportFormat::Markdown,
        SessionExportFormat::PlainText => crate::session::export::ExportFormat::PlainText,
        SessionExportFormat::Json => crate::session::export::ExportFormat::Json,
    };

    crate::session::export::export_session(pool, &session_id, format)
        .await
        .map_err(|e| CommandError::fatal("db_error", e))
}

// ---------------------------------------------------------------------------
// Agent operator commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn start_agent_run(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    request: agent::StartAgentRunRequest,
) -> Result<agent::AgentRunSummary, CommandError> {
    let request = hydrate_agent_request_working_dir(&state.multiplexer, request)
        .map_err(|e| CommandError::fatal("session_not_found", e))?;
    let db_pool = state.db().cloned().ok_or_else(|| {
        CommandError::recoverable(
            "db_initializing",
            "Database is still initializing, please retry shortly",
        )
        .with_retry_hint("retry_after_1s")
    })?;
    let config = state.config.read().clone();
    let registry = crate::provider::registry::Registry::load();
    let surface = registry.get_surface(&request.provider_id).ok_or_else(|| {
        CommandError::fatal(
            "agent_not_found",
            format!("Unknown provider: {}", request.provider_id),
        )
    })?;
    ensure_available_cli_surface(&request.provider_id, surface, "operator runs")
        .map_err(|e| CommandError::fatal("agent_not_found", e))?;

    agent::start_agent_run(
        &state.agent_run_manager,
        &state.supervisor_manager,
        app,
        &state.detection_manager,
        &config,
        Some(db_pool),
        request,
    )
    .await
    .map_err(|e| CommandError::fatal("agent_run_failed", e))
}

#[tauri::command]
pub async fn cancel_agent_run(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<(), CommandError> {
    agent::cancel_agent_run(&state.agent_run_manager, &run_id)
        .await
        .map_err(|e| CommandError::fatal("agent_not_found", e))
}

#[tauri::command]
pub async fn list_agent_runs(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<agent::AgentRunSummary>, CommandError> {
    let pool = state.db().ok_or_else(|| {
        CommandError::recoverable(
            "db_initializing",
            "Database is still initializing, please retry shortly",
        )
        .with_retry_hint("retry_after_1s")
    })?;
    agent::list_agent_runs(Some(pool), limit.unwrap_or(12))
        .await
        .map_err(|e| CommandError::fatal("db_error", e))
}

#[tauri::command]
pub async fn get_agent_run_events(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<Vec<agent::AgentRunEvent>, CommandError> {
    let pool = state.db().ok_or_else(|| {
        CommandError::recoverable(
            "db_initializing",
            "Database is still initializing, please retry shortly",
        )
        .with_retry_hint("retry_after_1s")
    })?;
    agent::get_agent_run_events(Some(pool), &run_id)
        .await
        .map_err(|e| CommandError::fatal("db_error", e))
}

// ---------------------------------------------------------------------------
// Workflow orchestration commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub async fn start_workflow_run(
    state: State<'_, AppState>,
    request: workflow::WorkflowRunRequest,
) -> Result<workflow::WorkflowRunSummary, CommandError> {
    let request = hydrate_workflow_request_working_dir(&state.multiplexer, request)
        .map_err(|e| CommandError::fatal("session_not_found", e))?;
    validate_workflow_providers(&request).map_err(|e| CommandError::fatal("agent_not_found", e))?;

    let db_pool = state.db().cloned().ok_or_else(|| {
        CommandError::recoverable(
            "db_initializing",
            "Database is still initializing, please retry shortly",
        )
        .with_retry_hint("retry_after_1s")
    })?;
    let config = state.config.read().clone();
    let crate::platform::PlatformServices { sidecar, .. } = crate::platform::create_platform();
    let cache_path = dirs::cache_dir().map(|dir| dir.join("kartix").join("sidecar_cache.json"));
    let detection_manager = DetectionManager::new(sidecar, cache_path);
    detection_manager
        .set_explicit_paths(config.agents.cli_paths.clone())
        .await;
    detection_manager
        .set_detected_paths(config.agents.detected_cli_paths.clone())
        .await;
    if let Err(error) = detection_manager.load_cache_file().await {
        tracing::warn!("failed to load workflow detection cache: {error}");
    }

    workflow::execute_workflow(
        Some(db_pool.clone()),
        Arc::new(BlockingWorkflowRunner {
            detection_manager,
            supervisor_manager: state.supervisor_manager.clone(),
            config,
            db_pool,
        }),
        request,
    )
    .await
    .map_err(|e| CommandError::fatal("workflow_failed", e))
}

#[tauri::command]
pub async fn list_workflow_runs(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<workflow::WorkflowRunSummary>, CommandError> {
    let pool = state.db().ok_or_else(|| {
        CommandError::recoverable(
            "db_initializing",
            "Database is still initializing, please retry shortly",
        )
        .with_retry_hint("retry_after_1s")
    })?;
    workflow::list_workflow_runs(Some(pool), limit.unwrap_or(12))
        .await
        .map_err(|e| CommandError::fatal("db_error", e))
}

#[tauri::command]
pub async fn get_workflow_steps(
    state: State<'_, AppState>,
    run_id: String,
) -> Result<Vec<workflow::WorkflowStepSummary>, CommandError> {
    let pool = state.db().ok_or_else(|| {
        CommandError::recoverable(
            "db_initializing",
            "Database is still initializing, please retry shortly",
        )
        .with_retry_hint("retry_after_1s")
    })?;
    workflow::list_workflow_steps(Some(pool), &run_id)
        .await
        .map_err(|e| CommandError::fatal("db_error", e))
}

// ---------------------------------------------------------------------------
// Crash-state & session commands
// ---------------------------------------------------------------------------

/// Return all active PTY session IDs from the multiplexer.
#[tauri::command]
pub fn get_tab_sessions(state: State<'_, AppState>) -> Result<Vec<String>, CommandError> {
    Ok(state.multiplexer.session_ids())
}

#[tauri::command]
pub fn take_recovered_crash_state(
    state: State<'_, AppState>,
) -> Result<Option<CrashState>, CommandError> {
    Ok(state.recovered_crash_state.lock().take())
}

/// Persist the latest frontend-provided workspace snapshot for recovery.
/// Offloads the file write to a blocking task to avoid holding up the
/// async runtime.
#[tauri::command]
pub async fn save_crash_state(
    state: State<'_, AppState>,
    snapshot: CrashState,
) -> Result<(), CommandError> {
    let snapshot_for_write = snapshot.clone();
    tokio::task::spawn_blocking(move || recovery::save_crash_state(&snapshot_for_write))
        .await
        .map_err(|e| CommandError::fatal("crash_state_error", format!("join error: {e}")))?
        .map_err(|e| CommandError::fatal("crash_state_error", e.to_string()))?;

    *state.last_frontend_crash_state.lock() = Some(snapshot.clone());
    tracing::info!(
        tabs = snapshot.tab_layouts.len(),
        "crash state saved via command"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    use sqlx::sqlite::SqlitePoolOptions;
    use sqlx::{Row, SqlitePool};

    use super::{
        agent_bootstrap_needed, build_agent_install_snapshot, canonical_cli_path_key,
        normalize_cli_paths, register_live_pty_session, resolve_live_session_working_dir,
        validate_default_approval_mode, validate_default_provider, validate_workflow_providers,
    };
    use crate::config::schema::KartixConfig;
    use crate::platform::{
        AuthStatus, DetectionResult, DiscoveryTier, PtyBackend, PtyHandle, PtyResult, PtySize,
        SpawnRequest, VersionStatus,
    };
    use crate::pty::PtyMultiplexer;
    use crate::supervisor::detection::CliDetectionResult;
    use crate::workflow::{
        WorkflowRunRequest, WorkflowStageExecution, WorkflowStageRequest, WorkflowStepRequest,
    };

    #[derive(Default)]
    struct StubPtyBackend {
        next_id: AtomicU32,
    }

    impl PtyBackend for StubPtyBackend {
        fn spawn(&self, _request: SpawnRequest) -> PtyResult<PtyHandle> {
            let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
            Ok(PtyHandle { id, pid: id })
        }

        fn read(&self, _id: u32) -> PtyResult<Vec<u8>> {
            Ok(Vec::new())
        }

        fn write(&self, _id: u32, _data: &[u8]) -> PtyResult<()> {
            Ok(())
        }

        fn resize(&self, _id: u32, _size: PtySize) -> PtyResult<()> {
            Ok(())
        }

        fn terminate(&self, _id: u32) -> PtyResult<()> {
            Ok(())
        }

        fn is_alive(&self, _id: u32) -> PtyResult<bool> {
            Ok(true)
        }
    }

    fn test_multiplexer() -> PtyMultiplexer {
        PtyMultiplexer::new_with_backend(Arc::new(StubPtyBackend::default()))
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

    #[test]
    fn canonical_cli_path_keys_promote_aliases_to_surface_ids() {
        assert_eq!(canonical_cli_path_key("claude"), "claude_code_cli");
        assert_eq!(canonical_cli_path_key("codex"), "codex_cli");
        assert_eq!(canonical_cli_path_key("gemini"), "gemini_cli");
        assert_eq!(canonical_cli_path_key("other_cli"), "other_cli");
    }

    #[test]
    fn normalize_cli_paths_trims_and_discards_blank_values() {
        let mut input = HashMap::new();
        input.insert("claude".to_string(), " /usr/local/bin/claude ".to_string());
        input.insert("codex_cli".to_string(), "".to_string());

        let normalized = normalize_cli_paths(&input).expect("valid absolute paths should pass");
        assert_eq!(
            normalized.get("claude_code_cli").map(String::as_str),
            Some("/usr/local/bin/claude")
        );
        assert!(!normalized.contains_key("codex_cli"));
    }

    #[test]
    fn normalize_cli_paths_rejects_relative_values() {
        let mut input = HashMap::new();
        input.insert("claude".to_string(), "bin/claude".to_string());

        let error = normalize_cli_paths(&input).expect_err("relative paths should fail");
        assert!(error.contains("absolute path"));
    }

    #[test]
    fn bootstrap_needed_when_install_snapshot_missing() {
        let config = KartixConfig::default();
        assert!(agent_bootstrap_needed(
            &config,
            &["claude_code_cli".to_string(), "codex_cli".to_string()]
        ));
    }

    #[test]
    fn bootstrap_not_needed_once_snapshot_is_complete() {
        let mut config = KartixConfig::default();
        config.agents.bootstrap_completed_at = Some("2026-03-11T10:00:00Z".to_string());
        config.agents.detected_cli_paths.insert(
            "claude_code_cli".to_string(),
            "/opt/homebrew/bin/claude".to_string(),
        );
        config.agents.install_checks.insert(
            "claude_code_cli".to_string(),
            crate::config::schema::PersistedAgentInstallCheck {
                status: "detected".to_string(),
                auth_status: "authenticated".to_string(),
                version: Some("claude 1.2.3".to_string()),
                path: Some("/opt/homebrew/bin/claude".to_string()),
                discovery_tier: Some("login_shell_path".to_string()),
                checked_at: "2026-03-11T10:00:00Z".to_string(),
            },
        );
        config.agents.install_checks.insert(
            "codex_cli".to_string(),
            crate::config::schema::PersistedAgentInstallCheck {
                status: "not_found".to_string(),
                auth_status: "unknown".to_string(),
                version: None,
                path: None,
                discovery_tier: None,
                checked_at: "2026-03-11T10:00:00Z".to_string(),
            },
        );

        assert!(!agent_bootstrap_needed(
            &config,
            &["claude_code_cli".to_string(), "codex_cli".to_string()]
        ));
    }

    #[test]
    fn build_install_snapshot_records_detected_and_missing_providers() {
        let checked_at = "2026-03-11T10:00:00Z";
        let snapshot = build_agent_install_snapshot(
            &[CliDetectionResult {
                cli_id: "claude_code_cli".to_string(),
                detection_result: Some(DetectionResult {
                    path: PathBuf::from("/opt/homebrew/bin/claude"),
                    tier: DiscoveryTier::LoginShellPath,
                    version: VersionStatus::KnownGood("claude 1.2.3".to_string()),
                    auth: AuthStatus::Authenticated,
                }),
                cached_at: std::time::Instant::now(),
            }],
            &["claude_code_cli".to_string(), "codex_cli".to_string()],
            checked_at,
        );

        let (detected_cli_paths, install_checks) = snapshot;
        assert_eq!(
            detected_cli_paths
                .get("claude_code_cli")
                .map(String::as_str),
            Some("/opt/homebrew/bin/claude")
        );
        assert!(!detected_cli_paths.contains_key("codex_cli"));
        assert_eq!(
            install_checks
                .get("claude_code_cli")
                .map(|check| check.status.as_str()),
            Some("detected")
        );
        assert_eq!(
            install_checks
                .get("claude_code_cli")
                .and_then(|check| check.discovery_tier.as_deref()),
            Some("login_shell_path")
        );
        assert_eq!(
            install_checks
                .get("codex_cli")
                .map(|check| check.status.as_str()),
            Some("not_found")
        );
        assert_eq!(
            install_checks
                .get("codex_cli")
                .map(|check| check.checked_at.as_str()),
            Some(checked_at)
        );
    }

    #[test]
    fn validate_default_provider_accepts_known_cli_surface() {
        validate_default_provider("claude_code_cli").expect("known CLI surface should validate");
    }

    #[test]
    fn validate_default_provider_rejects_unknown_surface() {
        let error =
            validate_default_provider("not_real").expect_err("unknown provider should fail");
        assert!(error.contains("Unknown provider"));
    }

    #[test]
    fn validate_default_approval_mode_accepts_supported_modes() {
        validate_default_approval_mode("review").expect("review should validate");
        validate_default_approval_mode("edit").expect("edit should validate");
        validate_default_approval_mode("full_auto").expect("full_auto should validate");
    }

    #[test]
    fn validate_default_approval_mode_rejects_unknown_modes() {
        let error = validate_default_approval_mode("chaos").expect_err("unknown mode should fail");
        assert!(error.contains("Unknown approval mode"));
    }

    #[test]
    fn validate_workflow_providers_accepts_available_cli_surfaces() {
        validate_workflow_providers(&WorkflowRunRequest {
            prompt: "Ship it".to_string(),
            session_id: None,
            working_dir: None,
            stages: vec![WorkflowStageRequest {
                id: "review".to_string(),
                execution: WorkflowStageExecution::Sequential,
                steps: vec![WorkflowStepRequest {
                    id: "review-1".to_string(),
                    provider_id: "claude_code_cli".to_string(),
                    prompt_template: "{{workflow.prompt}}".to_string(),
                    approval_mode: Some("review".to_string()),
                }],
            }],
        })
        .expect("available CLI providers should be accepted");
    }

    #[test]
    fn validate_workflow_providers_rejects_non_cli_surfaces() {
        let error = validate_workflow_providers(&WorkflowRunRequest {
            prompt: "Ship it".to_string(),
            session_id: None,
            working_dir: None,
            stages: vec![WorkflowStageRequest {
                id: "review".to_string(),
                execution: WorkflowStageExecution::Sequential,
                steps: vec![WorkflowStepRequest {
                    id: "review-1".to_string(),
                    provider_id: "claude_agent_sdk".to_string(),
                    prompt_template: "{{workflow.prompt}}".to_string(),
                    approval_mode: Some("review".to_string()),
                }],
            }],
        })
        .expect_err("workflow runs must stay on CLI surfaces");

        assert!(error.contains("not a CLI surface"));
    }

    #[test]
    fn omitted_run_cwd_uses_active_pty_session_directory() {
        let multiplexer = test_multiplexer();
        let working_dir = PathBuf::from("/tmp/kartix-active-session");
        let session_id = multiplexer
            .create_session_with_request(
                crate::platform::SpawnRequest {
                    program: "/bin/zsh".to_string(),
                    args: Vec::new(),
                    cwd: Some(working_dir.to_string_lossy().to_string()),
                    env: std::collections::HashMap::new(),
                    size: crate::platform::PtySize::default(),
                },
                "/bin/zsh",
            )
            .expect("session should be created");

        let resolved = resolve_live_session_working_dir(&multiplexer, None, Some(&session_id))
            .expect("active PTY session cwd should resolve");

        assert_eq!(
            resolved.as_deref(),
            Some(working_dir.to_string_lossy().as_ref())
        );

        let _ = multiplexer.close_and_remove_session(&session_id);
    }

    #[test]
    fn home_placeholder_run_cwd_uses_active_pty_session_directory() {
        let multiplexer = test_multiplexer();
        let working_dir = PathBuf::from("/tmp/kartix-home-placeholder");
        let session_id = multiplexer
            .create_session_with_request(
                crate::platform::SpawnRequest {
                    program: "/bin/zsh".to_string(),
                    args: Vec::new(),
                    cwd: Some(working_dir.to_string_lossy().to_string()),
                    env: std::collections::HashMap::new(),
                    size: crate::platform::PtySize::default(),
                },
                "/bin/zsh",
            )
            .expect("session should be created");

        let resolved = resolve_live_session_working_dir(&multiplexer, Some("~"), Some(&session_id))
            .expect("home placeholder should hydrate from the active PTY session");

        assert_eq!(
            resolved.as_deref(),
            Some(working_dir.to_string_lossy().as_ref())
        );

        let _ = multiplexer.close_and_remove_session(&session_id);
    }

    #[test]
    fn omitted_run_cwd_rejects_missing_session_instead_of_falling_back() {
        let multiplexer = test_multiplexer();

        let error = resolve_live_session_working_dir(&multiplexer, None, Some("missing-session"))
            .expect_err("missing PTY session should not silently fall back");

        assert!(error.contains("missing-session"));
        assert!(error.contains("Working directory was omitted"));
    }

    #[tokio::test]
    async fn register_live_pty_session_persists_runtime_session_row() {
        let pool = test_pool().await;

        register_live_pty_session(
            Some(&pool),
            "live-session-1",
            Path::new("/tmp/project"),
            "/bin/zsh",
        )
        .await
        .expect("runtime session registration should succeed");

        let row = sqlx::query("SELECT working_dir, shell FROM sessions WHERE id = ?")
            .bind("live-session-1")
            .fetch_one(&pool)
            .await
            .expect("session row should exist");

        assert_eq!(row.get::<String, _>("working_dir"), "/tmp/project");
        assert_eq!(row.get::<String, _>("shell"), "/bin/zsh");
    }
}
