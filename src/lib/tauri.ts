import { invoke } from "@tauri-apps/api/core";

declare global {
  interface Window {
    __TAURI__?: unknown;
    __TAURI_INTERNALS__?: unknown;
  }
}

export interface PasteResult {
  success: boolean;
  confirmRequired: boolean;
  size?: number;
}

export interface AgentInfo {
  id: string;
  name: string;
  status: "detected" | "detected_warn" | "version_bad" | "version_old" | "not_found" | "checking";
  version?: string;
  authStatus: "authenticated" | "unauthenticated" | "unknown";
  path?: string;
}

export interface CrashTabLayout {
  tabId: string;
  title?: string;
  position: number;
  splitLayout?: string | null;
  isActive: boolean;
}

export interface CrashStateSnapshot {
  tabLayouts: CrashTabLayout[];
  workingDirs: Record<string, string>;
  activePaneSessionId?: string | null;
  scrollbackBySession?: Record<string, string>;
  timestamp: string;
}

export type ApprovalMode = "review" | "edit" | "full_auto";

export interface AgentInstallCheck {
  status: AgentInfo["status"];
  authStatus: AgentInfo["authStatus"];
  version?: string;
  path?: string;
  discoveryTier?: "explicit_path" | "bootstrap_snapshot" | "login_shell_path" | "known_location_scan";
  checkedAt: string;
}

export interface AgentSettings {
  cliPaths: Record<string, string>;
  detectedCliPaths?: Record<string, string>;
  installChecks?: Record<string, AgentInstallCheck>;
  bootstrapCompletedAt?: string | null;
  defaultProvider: string;
  defaultApprovalMode: ApprovalMode;
}

export interface StartAgentRunRequest {
  providerId: string;
  prompt: string;
  sessionId?: string | null;
  workingDir?: string | null;
  approvalMode?: ApprovalMode | null;
}

export interface AgentRunSummary {
  runId: string;
  providerId: string;
  sessionId?: string | null;
  prompt: string;
  status: string;
  approvalMode: string;
  cwd: string;
  startedAt: string;
  endedAt?: string | null;
  exitCode?: number | null;
  error?: string | null;
}

export interface AgentRunEvent {
  id: string;
  runId: string;
  providerId: string;
  seq: number;
  eventType: string;
  stream: string;
  text: string;
  createdAt: string;
}

export interface CommandRecord {
  id: string;
  sessionId: string;
  command: string;
  exitCode?: number | null;
  startedAt: string;
  endedAt?: string | null;
  workingDir: string;
}

export type SessionExportFormat = "markdown" | "plain_text" | "json";

export interface SessionExportMetadata {
  sessionId: string;
  startedAt: string;
  exportedAt: string;
  shell: string;
  workingDir: string;
  commandCount: number;
}

export interface SessionExportResult {
  format: SessionExportFormat;
  metadata: SessionExportMetadata;
  content: string;
}

// ---------------------------------------------------------------------------
// General config types
// ---------------------------------------------------------------------------

export interface GeneralConfig {
  default_shell: string | null;
  scrollback_lines: number;
  cursor_style: string;
  font_family: string;
  font_size: number;
  theme: "dark" | "light" | "system";
  window_decorations: boolean;
}

export type WorkflowStageExecution = "sequential" | "parallel";

export interface WorkflowStepRequest {
  id: string;
  providerId: string;
  promptTemplate: string;
  approvalMode?: ApprovalMode | null;
}

export interface WorkflowStageRequest {
  id: string;
  execution: WorkflowStageExecution;
  steps: WorkflowStepRequest[];
}

export interface WorkflowRunRequest {
  prompt: string;
  sessionId?: string | null;
  workingDir?: string | null;
  stages: WorkflowStageRequest[];
}

export interface WorkflowRunSummary {
  runId: string;
  prompt: string;
  sessionId?: string | null;
  cwd: string;
  status: string;
  startedAt: string;
  endedAt?: string | null;
  error?: string | null;
}

export interface WorkflowStepSummary {
  id: string;
  workflowRunId: string;
  stageId: string;
  stageIndex: number;
  stepId: string;
  stepIndex: number;
  providerId: string;
  executionMode: string;
  promptTemplate: string;
  resolvedPrompt?: string | null;
  status: string;
  outputSummary?: string | null;
  startedAt?: string | null;
  endedAt?: string | null;
  error?: string | null;
  agentRunId?: string | null;
}

/**
 * Create a new PTY session. Returns the session ID.
 */
export async function createPty(workingDir?: string): Promise<string> {
  return invoke<string>("create_pty", { workingDir: workingDir ?? null });
}

/**
 * Write data (user input) to a PTY session.
 */
export async function writePty(
  sessionId: string,
  data: string
): Promise<void> {
  return invoke<void>("write_pty", { sessionId, data });
}

/**
 * Resize a PTY session to the given dimensions.
 */
export async function resizePty(
  sessionId: string,
  cols: number,
  rows: number
): Promise<void> {
  return invoke<void>("resize_pty", { sessionId, cols, rows });
}

/**
 * Close a PTY session.
 */
export async function closePty(sessionId: string): Promise<void> {
  return invoke<void>("close_pty", { sessionId });
}

/**
 * Paste text into a PTY session with chunking and bracketed paste mode.
 */
export async function pasteToPty(
  sessionId: string,
  data: string,
  confirmed?: boolean
): Promise<PasteResult> {
  return invoke<PasteResult>("paste_to_pty", { sessionId, data, confirmed });
}

/**
 * Detect available AI agents on the system.
 */
export async function detectAgents(): Promise<AgentInfo[]> {
  return invoke<AgentInfo[]>("detect_agents");
}

export async function takeRecoveredCrashState(): Promise<CrashStateSnapshot | null> {
  return invoke<CrashStateSnapshot | null>("take_recovered_crash_state");
}

export async function getTabSessions(): Promise<string[]> {
  return invoke<string[]>("get_tab_sessions");
}

export async function saveCrashState(snapshot: CrashStateSnapshot): Promise<void> {
  return invoke<void>("save_crash_state", { snapshot });
}

export async function getAgentSettings(): Promise<AgentSettings> {
  return invoke<AgentSettings>("get_agent_settings");
}

export async function saveAgentSettings(settings: AgentSettings): Promise<AgentSettings> {
  return invoke<AgentSettings>("save_agent_settings", { settings });
}

// ---------------------------------------------------------------------------
// General config IPC
// ---------------------------------------------------------------------------

/**
 * Fetch the general config (terminal + appearance) from the Rust backend.
 */
export async function getGeneralConfig(): Promise<GeneralConfig> {
  return invoke<GeneralConfig>("get_general_config");
}

/**
 * Save updated general config to the Rust backend (validates and persists to TOML).
 */
export async function saveGeneralConfig(config: GeneralConfig): Promise<void> {
  return invoke<void>("save_general_config", { config });
}

export async function listCommandHistory(
  sessionId?: string | null,
  limit?: number
): Promise<CommandRecord[]> {
  return invoke<CommandRecord[]>("list_command_history", {
    sessionId: sessionId ?? null,
    limit: limit ?? null,
  });
}

export async function searchCommandHistory(
  query: string,
  sessionId?: string | null,
  limit?: number
): Promise<CommandRecord[]> {
  return invoke<CommandRecord[]>("search_command_history", {
    query,
    sessionId: sessionId ?? null,
    limit: limit ?? null,
  });
}

export async function exportSessionHistory(
  sessionId: string,
  format: SessionExportFormat
): Promise<SessionExportResult> {
  return invoke<SessionExportResult>("export_session_history", { sessionId, format });
}

export async function startAgentRun(request: StartAgentRunRequest): Promise<AgentRunSummary> {
  return invoke<AgentRunSummary>("start_agent_run", { request });
}

export async function cancelAgentRun(runId: string): Promise<void> {
  return invoke<void>("cancel_agent_run", { runId });
}

export async function listAgentRuns(limit?: number): Promise<AgentRunSummary[]> {
  return invoke<AgentRunSummary[]>("list_agent_runs", { limit: limit ?? null });
}

export async function getAgentRunEvents(runId: string): Promise<AgentRunEvent[]> {
  return invoke<AgentRunEvent[]>("get_agent_run_events", { runId });
}

export async function startWorkflowRun(
  request: WorkflowRunRequest
): Promise<WorkflowRunSummary> {
  return invoke<WorkflowRunSummary>("start_workflow_run", { request });
}

export async function listWorkflowRuns(limit?: number): Promise<WorkflowRunSummary[]> {
  return invoke<WorkflowRunSummary[]>("list_workflow_runs", { limit: limit ?? null });
}

export async function getWorkflowSteps(runId: string): Promise<WorkflowStepSummary[]> {
  return invoke<WorkflowStepSummary[]>("get_workflow_steps", { runId });
}

/**
 * Returns true when the code is running inside a Tauri webview.
 */
export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" &&
    (window.__TAURI__ !== undefined || window.__TAURI_INTERNALS__ !== undefined);
}
