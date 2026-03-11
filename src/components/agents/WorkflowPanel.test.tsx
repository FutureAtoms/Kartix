import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import WorkflowPanel from "./WorkflowPanel";
import { useAgentStore, type AgentInfo } from "../../stores/agentStore";

const tauriMocks = vi.hoisted(() => ({
  listWorkflowRuns: vi.fn(),
  startWorkflowRun: vi.fn(),
  getWorkflowSteps: vi.fn(),
  isTauriRuntime: vi.fn(() => true),
}));

vi.mock("../../lib/tauri", async () => {
  const actual = await vi.importActual<typeof import("../../lib/tauri")>("../../lib/tauri");
  return {
    ...actual,
    listWorkflowRuns: tauriMocks.listWorkflowRuns,
    startWorkflowRun: tauriMocks.startWorkflowRun,
    getWorkflowSteps: tauriMocks.getWorkflowSteps,
    isTauriRuntime: tauriMocks.isTauriRuntime,
  };
});

const RUNNABLE_AGENTS: AgentInfo[] = [
  {
    id: "claude_code_cli",
    name: "Claude Code",
    status: "detected",
    authStatus: "authenticated",
    version: "1.0.0",
  },
  {
    id: "codex_cli",
    name: "Codex",
    status: "detected",
    authStatus: "authenticated",
    version: "0.1.0",
  },
  {
    id: "gemini_cli",
    name: "Gemini",
    status: "detected_warn",
    authStatus: "unknown",
    version: "0.2.0",
  },
];

const SINGLE_AUTHENTICATED_AGENT: AgentInfo[] = [
  {
    id: "claude_code_cli",
    name: "Claude Code",
    status: "detected",
    authStatus: "authenticated",
    version: "1.0.0",
  },
  {
    id: "codex_cli",
    name: "Codex",
    status: "detected",
    authStatus: "unknown",
    version: "0.1.0",
  },
  {
    id: "gemini_cli",
    name: "Gemini",
    status: "detected_warn",
    authStatus: "unknown",
    version: "0.2.0",
  },
];

function resetAgentStore() {
  useAgentStore.setState({
    agents: [],
    selectedAgentId: null,
    draftPrompt: "",
    approvalMode: "edit",
    activeRunId: null,
    runs: [],
  });
}

describe("WorkflowPanel", () => {
  beforeEach(() => {
    resetAgentStore();
    tauriMocks.listWorkflowRuns.mockReset();
    tauriMocks.startWorkflowRun.mockReset();
    tauriMocks.getWorkflowSteps.mockReset();
    tauriMocks.listWorkflowRuns.mockResolvedValue([]);
    tauriMocks.isTauriRuntime.mockReturnValue(true);
  });

  it("builds a sequential workflow request from the operator surface", async () => {
    tauriMocks.startWorkflowRun.mockResolvedValue({
      runId: "workflow-1",
      prompt: "Review then fix the repo",
      sessionId: "pane-1",
      cwd: "/tmp/project",
      status: "completed",
      startedAt: "2026-03-10T12:00:00Z",
      endedAt: "2026-03-10T12:00:10Z",
      error: null,
    });
    tauriMocks.getWorkflowSteps.mockResolvedValue([]);

    render(
      <WorkflowPanel
        agents={RUNNABLE_AGENTS}
        activeCwd="/tmp/project"
        activePaneSessionId="pane-1"
      />
    );

    await waitFor(() => expect(tauriMocks.listWorkflowRuns).toHaveBeenCalledWith(8));

    fireEvent.change(screen.getByLabelText("Workflow goal"), {
      target: { value: "Review then fix the repo" },
    });
    fireEvent.change(screen.getByLabelText("Stage 1 reviewer"), {
      target: { value: "claude_code_cli" },
    });
    fireEvent.change(screen.getByLabelText("Stage 2 executor"), {
      target: { value: "codex_cli" },
    });

    fireEvent.click(screen.getByRole("button", { name: "Run Workflow" }));

    await waitFor(() =>
      expect(tauriMocks.startWorkflowRun).toHaveBeenCalledWith({
        prompt: "Review then fix the repo",
        sessionId: "pane-1",
        workingDir: "/tmp/project",
        stages: [
          {
            id: "review",
            execution: "sequential",
            steps: [
              {
                id: "review-stage",
                providerId: "claude_code_cli",
                promptTemplate: "{{workflow.prompt}}",
                approvalMode: "review",
              },
            ],
          },
          {
            id: "execute",
            execution: "sequential",
            steps: [
              {
                id: "execute-stage",
                providerId: "codex_cli",
                promptTemplate:
                  "Continue from Kartix's prior stage handoff and complete the task:\n{{stage.previous.output}}",
                approvalMode: "edit",
              },
            ],
          },
        ],
      })
    );
  });

  it("builds a parallel workflow request from the operator surface", async () => {
    tauriMocks.startWorkflowRun.mockResolvedValue({
      runId: "workflow-3",
      prompt: "Compare two reviews then continue",
      sessionId: "pane-1",
      cwd: "/tmp/project",
      status: "completed",
      startedAt: "2026-03-10T12:02:00Z",
      endedAt: "2026-03-10T12:02:20Z",
      error: null,
    });
    tauriMocks.getWorkflowSteps.mockResolvedValue([]);

    render(
      <WorkflowPanel
        agents={RUNNABLE_AGENTS}
        activeCwd="/tmp/project"
        activePaneSessionId="pane-1"
      />
    );

    await waitFor(() => expect(tauriMocks.listWorkflowRuns).toHaveBeenCalledWith(8));

    fireEvent.change(screen.getByLabelText("Mode"), {
      target: { value: "parallel" },
    });
    fireEvent.change(screen.getByLabelText("Workflow goal"), {
      target: { value: "Compare two reviews then continue" },
    });
    fireEvent.change(screen.getByLabelText("Fan-out A"), {
      target: { value: "claude_code_cli" },
    });
    fireEvent.change(screen.getByLabelText("Fan-out B"), {
      target: { value: "gemini_cli" },
    });
    fireEvent.change(screen.getByLabelText("Join provider"), {
      target: { value: "codex_cli" },
    });

    fireEvent.click(screen.getByRole("button", { name: "Run Workflow" }));

    await waitFor(() =>
      expect(tauriMocks.startWorkflowRun).toHaveBeenCalledWith({
        prompt: "Compare two reviews then continue",
        sessionId: "pane-1",
        workingDir: "/tmp/project",
        stages: [
          {
            id: "fanout",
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
          {
            id: "join",
            execution: "sequential",
            steps: [
              {
                id: "join-and-continue",
                providerId: "codex_cli",
                promptTemplate:
                  "Use Kartix's combined fan-out handoff to continue the task:\n{{stage.previous.output}}",
                approvalMode: "edit",
              },
            ],
          },
        ],
      })
    );
  });

  it("loads and displays persisted workflow steps for a selected run", async () => {
    tauriMocks.listWorkflowRuns.mockResolvedValue([
      {
        runId: "workflow-2",
        prompt: "Parallel review",
        sessionId: null,
        cwd: "/tmp/project",
        status: "completed",
        startedAt: "2026-03-10T12:01:00Z",
        endedAt: "2026-03-10T12:01:20Z",
        error: null,
      },
    ]);
    tauriMocks.getWorkflowSteps.mockResolvedValue([
      {
        id: "step-row-1",
        workflowRunId: "workflow-2",
        stageId: "fanout",
        stageIndex: 0,
        stepId: "review-a",
        stepIndex: 0,
        providerId: "claude_code_cli",
        executionMode: "parallel",
        promptTemplate: "{{workflow.prompt}}",
        resolvedPrompt: "Parallel review",
        status: "completed",
        outputSummary: "Found the root cause",
        startedAt: "2026-03-10T12:01:00Z",
        endedAt: "2026-03-10T12:01:05Z",
        error: null,
        agentRunId: "agent-run-1",
      },
    ]);

    render(
      <WorkflowPanel
        agents={RUNNABLE_AGENTS}
        activeCwd="/tmp/project"
        activePaneSessionId="pane-1"
      />
    );

    const runCard = await screen.findByRole("button", { name: /Parallel review/i });
    fireEvent.click(runCard);

    await waitFor(() => expect(tauriMocks.getWorkflowSteps).toHaveBeenCalledWith("workflow-2"));
    expect(await screen.findByText("Found the root cause")).toBeInTheDocument();
    expect(screen.getByText("fanout / claude_code_cli")).toBeInTheDocument();
  });

  it("renders an honest workflow-history error instead of the empty-state copy", async () => {
    tauriMocks.listWorkflowRuns.mockRejectedValue(new Error("Workflow SQLite unavailable"));

    render(
      <WorkflowPanel
        agents={RUNNABLE_AGENTS}
        activeCwd="/tmp/project"
        activePaneSessionId="pane-1"
      />
    );

    expect(
      await screen.findByText(
        "Workflow history unavailable: Workflow SQLite unavailable"
      )
    ).toBeInTheDocument();
    expect(screen.queryByText("No workflow runs yet.")).not.toBeInTheDocument();
  });

  it("prefers the authenticated provider for both sequential defaults when it is the only authenticated option", async () => {
    render(
      <WorkflowPanel
        agents={SINGLE_AUTHENTICATED_AGENT}
        activeCwd="/tmp/project"
        activePaneSessionId="pane-1"
      />
    );

    await waitFor(() => expect(tauriMocks.listWorkflowRuns).toHaveBeenCalledWith(8));

    expect(screen.getByLabelText("Stage 1 reviewer")).toHaveValue("claude_code_cli");
    expect(screen.getByLabelText("Stage 2 executor")).toHaveValue("claude_code_cli");
  });

  it("renders an honest workflow-step error instead of the no-history copy", async () => {
    tauriMocks.listWorkflowRuns.mockResolvedValue([
      {
        runId: "workflow-2",
        prompt: "Inspect persisted history",
        sessionId: null,
        cwd: "/tmp/project",
        status: "completed",
        startedAt: "2026-03-10T12:01:00Z",
        endedAt: "2026-03-10T12:01:20Z",
        error: null,
      },
    ]);
    tauriMocks.getWorkflowSteps.mockRejectedValue(new Error("Workflow step store unavailable"));

    render(
      <WorkflowPanel
        agents={RUNNABLE_AGENTS}
        activeCwd="/tmp/project"
        activePaneSessionId="pane-1"
      />
    );

    const runCard = await screen.findByRole("button", { name: /Inspect persisted history/i });
    fireEvent.click(runCard);

    expect(
      await screen.findByText(
        "Workflow step history unavailable: Workflow step store unavailable"
      )
    ).toBeInTheDocument();
    expect(screen.queryByText("No step history recorded for this workflow yet.")).not.toBeInTheDocument();
  });
});
