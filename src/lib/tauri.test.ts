/**
 * Tests for the Tauri IPC wrapper module.
 *
 * Since these tests run in jsdom (not inside a Tauri app), the actual
 * `invoke` calls would fail. The purpose of these tests is to verify:
 *
 * 1. The module exports the expected functions with correct signatures.
 * 2. The PasteResult type is correctly shaped.
 * 3. The AgentInfo type aligns with the store's expectations.
 */

import { describe, expect, it } from "vitest";
import type {
  PasteResult,
  AgentInfo,
  AgentRunEvent,
  AgentRunSummary,
  AgentSettings,
  CommandRecord,
  CrashStateSnapshot,
  SessionExportResult,
  StartAgentRunRequest,
  WorkflowRunRequest,
  WorkflowRunSummary,
  WorkflowStepSummary,
} from "./tauri";
import {
  cancelAgentRun,
  createPty,
  detectAgents,
  exportSessionHistory,
  getAgentSettings,
  getAgentRunEvents,
  getTabSessions,
  listCommandHistory,
  listAgentRuns,
  searchCommandHistory,
  pasteToPty,
  saveAgentSettings,
  resizePty,
  saveCrashState,
  startAgentRun,
  startWorkflowRun,
  listWorkflowRuns,
  getWorkflowSteps,
  takeRecoveredCrashState,
  isTauriRuntime,
  writePty,
  closePty,
} from "./tauri";

describe("tauri module exports", () => {
  it("exports createPty as a function", () => {
    expect(typeof createPty).toBe("function");
  });

  it("exports writePty as a function", () => {
    expect(typeof writePty).toBe("function");
  });

  it("exports resizePty as a function", () => {
    expect(typeof resizePty).toBe("function");
  });

  it("exports closePty as a function", () => {
    expect(typeof closePty).toBe("function");
  });

  it("exports pasteToPty as a function", () => {
    expect(typeof pasteToPty).toBe("function");
  });

  it("exports detectAgents as a function", () => {
    expect(typeof detectAgents).toBe("function");
  });

  it("exports getAgentSettings as a function", () => {
    expect(typeof getAgentSettings).toBe("function");
  });

  it("exports listCommandHistory as a function", () => {
    expect(typeof listCommandHistory).toBe("function");
  });

  it("exports searchCommandHistory as a function", () => {
    expect(typeof searchCommandHistory).toBe("function");
  });

  it("exports exportSessionHistory as a function", () => {
    expect(typeof exportSessionHistory).toBe("function");
  });

  it("exports getTabSessions as a function", () => {
    expect(typeof getTabSessions).toBe("function");
  });

  it("exports saveAgentSettings as a function", () => {
    expect(typeof saveAgentSettings).toBe("function");
  });

  it("exports takeRecoveredCrashState as a function", () => {
    expect(typeof takeRecoveredCrashState).toBe("function");
  });

  it("exports saveCrashState as a function", () => {
    expect(typeof saveCrashState).toBe("function");
  });

  it("exports startAgentRun as a function", () => {
    expect(typeof startAgentRun).toBe("function");
  });

  it("exports cancelAgentRun as a function", () => {
    expect(typeof cancelAgentRun).toBe("function");
  });

  it("exports listAgentRuns as a function", () => {
    expect(typeof listAgentRuns).toBe("function");
  });

  it("exports getAgentRunEvents as a function", () => {
    expect(typeof getAgentRunEvents).toBe("function");
  });

  it("exports startWorkflowRun as a function", () => {
    expect(typeof startWorkflowRun).toBe("function");
  });

  it("exports listWorkflowRuns as a function", () => {
    expect(typeof listWorkflowRuns).toBe("function");
  });

  it("exports getWorkflowSteps as a function", () => {
    expect(typeof getWorkflowSteps).toBe("function");
  });

  it("exports isTauriRuntime as a function", () => {
    expect(typeof isTauriRuntime).toBe("function");
  });
});

describe("PasteResult type shape", () => {
  it("matches expected structure", () => {
    const result: PasteResult = {
      success: true,
      confirmRequired: false,
      size: undefined,
    };
    expect(result.success).toBe(true);
    expect(result.confirmRequired).toBe(false);
    expect(result.size).toBeUndefined();
  });

  it("includes size when confirm is required", () => {
    const result: PasteResult = {
      success: false,
      confirmRequired: true,
      size: 102400,
    };
    expect(result.confirmRequired).toBe(true);
    expect(result.size).toBe(102400);
  });
});

describe("AgentInfo type shape", () => {
  it("matches expected structure for detected agent", () => {
    const agent: AgentInfo = {
      id: "claude_code_cli",
      name: "Claude Code",
      status: "detected",
      version: "1.0.0",
      authStatus: "authenticated",
      path: "/usr/local/bin/claude",
    };
    expect(agent.id).toBe("claude_code_cli");
    expect(agent.status).toBe("detected");
  });

  it("matches expected structure for not_found agent", () => {
    const agent: AgentInfo = {
      id: "codex_cli",
      name: "Codex",
      status: "not_found",
      authStatus: "unknown",
    };
    expect(agent.version).toBeUndefined();
    expect(agent.path).toBeUndefined();
  });
});

describe("Agent operator types", () => {
  it("matches the agent settings contract", () => {
    const settings: AgentSettings = {
      cliPaths: { claude_code_cli: "/opt/homebrew/bin/claude" },
      detectedCliPaths: { codex_cli: "/usr/local/bin/codex" },
      installChecks: {
        codex_cli: {
          status: "detected",
          authStatus: "authenticated",
          version: "codex 0.1.0",
          path: "/usr/local/bin/codex",
          discoveryTier: "login_shell_path",
          checkedAt: "2026-03-11T09:30:00Z",
        },
      },
      bootstrapCompletedAt: "2026-03-11T09:30:00Z",
      defaultProvider: "codex_cli",
      defaultApprovalMode: "review",
    };
    expect(settings.cliPaths.claude_code_cli).toContain("claude");
    expect(settings.detectedCliPaths?.codex_cli).toContain("codex");
    expect(settings.installChecks?.codex_cli?.discoveryTier).toBe(
      "login_shell_path",
    );
    expect(settings.defaultApprovalMode).toBe("review");
  });

  it("matches the start-run request contract", () => {
    const request: StartAgentRunRequest = {
      providerId: "codex_cli",
      prompt: "Explain the failing test",
      sessionId: "session-1",
      workingDir: "/tmp/project",
      approvalMode: "edit",
    };
    expect(request.providerId).toBe("codex_cli");
    expect(request.approvalMode).toBe("edit");
  });

  it("matches the run summary contract", () => {
    const summary: AgentRunSummary = {
      runId: "run-1",
      providerId: "claude_code_cli",
      sessionId: "session-1",
      prompt: "Draft a patch",
      status: "running",
      approvalMode: "edit",
      cwd: "/tmp/project",
      startedAt: "2026-03-10T10:00:00Z",
      endedAt: null,
      exitCode: null,
      error: null,
    };
    expect(summary.status).toBe("running");
    expect(summary.cwd).toBe("/tmp/project");
  });

  it("matches the transcript event contract", () => {
    const event: AgentRunEvent = {
      id: "evt-1",
      runId: "run-1",
      providerId: "gemini_cli",
      seq: 1,
      eventType: "assistant_output",
      stream: "stdout",
      text: "OK",
      createdAt: "2026-03-10T10:00:02Z",
    };
    expect(event.text).toBe("OK");
    expect(event.seq).toBe(1);
  });
});

describe("Session history types", () => {
  it("matches the command history record contract", () => {
    const record: CommandRecord = {
      id: "cmd-1",
      sessionId: "session-1",
      command: "cargo test",
      exitCode: 0,
      startedAt: "2026-03-11T09:00:00Z",
      endedAt: "2026-03-11T09:00:02Z",
      workingDir: "/tmp/project",
    };
    expect(record.command).toBe("cargo test");
    expect(record.exitCode).toBe(0);
  });

  it("matches the session export contract", () => {
    const result: SessionExportResult = {
      format: "markdown",
      metadata: {
        sessionId: "session-1",
        startedAt: "2026-03-11T09:00:00Z",
        exportedAt: "2026-03-11T09:02:00Z",
        shell: "/bin/zsh",
        workingDir: "/tmp/project",
        commandCount: 3,
      },
      content: "# Session Export",
    };
    expect(result.format).toBe("markdown");
    expect(result.metadata.commandCount).toBe(3);
  });
});

describe("CrashStateSnapshot type shape", () => {
  it("matches the recovery IPC contract", () => {
    const snapshot: CrashStateSnapshot = {
      tabLayouts: [
        {
          tabId: "tab-1",
          title: "Terminal 1",
          position: 0,
          splitLayout: '{"type":"terminal","sessionId":"tab-1"}',
          isActive: true,
        },
      ],
      workingDirs: { "tab-1": "/tmp/project" },
      activePaneSessionId: "tab-1",
      timestamp: "2026-03-10T10:00:00Z",
    };

    expect(snapshot.tabLayouts[0].isActive).toBe(true);
    expect(snapshot.activePaneSessionId).toBe("tab-1");
    expect(snapshot.workingDirs["tab-1"]).toBe("/tmp/project");
  });
});

describe("Workflow orchestration types", () => {
  it("matches the workflow run request contract", () => {
    const request: WorkflowRunRequest = {
      prompt: "Review and then implement the fix",
      sessionId: "session-1",
      workingDir: "/tmp/project",
      stages: [
        {
          id: "review",
          execution: "parallel",
          steps: [
            {
              id: "review-a",
              providerId: "claude_code_cli",
              promptTemplate: "{{workflow.prompt}}",
              approvalMode: "review",
            },
            {
              id: "review-b",
              providerId: "gemini_cli",
              promptTemplate: "{{workflow.prompt}}",
              approvalMode: "review",
            },
          ],
        },
      ],
    };

    expect(request.stages[0].execution).toBe("parallel");
    expect(request.stages[0].steps).toHaveLength(2);
  });

  it("matches the workflow run summary contract", () => {
    const summary: WorkflowRunSummary = {
      runId: "workflow-1",
      prompt: "Compare two provider reviews",
      sessionId: "session-1",
      cwd: "/tmp/project",
      status: "completed",
      startedAt: "2026-03-10T12:00:00Z",
      endedAt: "2026-03-10T12:00:10Z",
      error: null,
    };

    expect(summary.status).toBe("completed");
    expect(summary.runId).toBe("workflow-1");
  });

  it("matches the workflow step summary contract", () => {
    const step: WorkflowStepSummary = {
      id: "step-1",
      workflowRunId: "workflow-1",
      stageId: "fanout",
      stageIndex: 0,
      stepId: "review-a",
      stepIndex: 0,
      providerId: "claude_code_cli",
      executionMode: "parallel",
      promptTemplate: "{{workflow.prompt}}",
      resolvedPrompt: "Compare two provider reviews",
      status: "completed",
      outputSummary: "Review output",
      startedAt: "2026-03-10T12:00:00Z",
      endedAt: "2026-03-10T12:00:03Z",
      error: null,
      agentRunId: "agent-run-1",
    };

    expect(step.executionMode).toBe("parallel");
    expect(step.outputSummary).toBe("Review output");
  });
});
