import { Profiler } from "react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import {
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import AgentPanel from "./AgentPanel";
import { useAgentStore } from "../../stores/agentStore";
import { useTerminalStore } from "../../stores/terminalStore";

const invokeMock = vi.fn();
const listenMock = vi.fn();
let listenHandler: ((event: { payload: unknown }) => void) | null = null;

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => listenMock(...args),
}));

vi.mock("./WorkflowPanel", () => ({
  default: vi.fn(() => <div data-testid="workflow-panel" />),
  buildWorkflowRequest: vi.fn(),
}));

function resetStores() {
  useAgentStore.setState({
    agents: [
      {
        id: "claude_code_cli",
        name: "Claude Code (CLI)",
        status: "detected",
        authStatus: "authenticated",
        version: "1.0.0",
      },
      {
        id: "codex_cli",
        name: "Codex CLI",
        status: "detected_warn",
        authStatus: "unknown",
      },
    ],
    selectedAgentId: "claude_code_cli",
    draftPrompt: "",
    approvalMode: "edit",
    activeRunId: null,
    runs: [],
  });

  useTerminalStore.setState({
    tabs: [
      {
        id: "tab-1",
        title: "Terminal 1",
        isActive: true,
        workingDir: "/tmp/project",
        paneTree: { type: "terminal", sessionId: "pane-1" },
      },
    ],
    activeTabId: "tab-1",
    activePaneSessionId: "pane-1",
    theme: "dark",
    fontSize: 14,
    fontFamily: "'JetBrains Mono', 'Fira Code', 'Cascadia Code', monospace",
    sidebarOpen: false,
    agentPanelOpen: true,
    workspaceView: "sessions",
    savedTabs: [],
    sessionWorkingDirs: { "pane-1": "/tmp/project" },
  });
}

describe("AgentPanel", () => {
  beforeEach(() => {
    localStorage.clear();
    window.__TAURI_INTERNALS__ = {};
    resetStores();
    invokeMock.mockReset();
    listenMock.mockReset();
    listenHandler = null;
    listenMock.mockImplementation(
      (_eventName: string, callback: (event: { payload: unknown }) => void) => {
        listenHandler = callback;
        return Promise.resolve(() => {});
      },
    );

    Object.defineProperty(window.HTMLElement.prototype, "scrollIntoView", {
      configurable: true,
      value: vi.fn(),
    });
  });

  it("loads recent runs and fetches transcript events for the selected run", async () => {
    invokeMock.mockImplementation(
      (command: string, args?: { runId?: string; limit?: number }) => {
        switch (command) {
          case "list_agent_runs":
            expect(args?.limit).toBe(12);
            return Promise.resolve([
              {
                runId: "run-1",
                providerId: "claude_code_cli",
                prompt: "Refactor the parser",
                status: "completed",
                approvalMode: "edit",
                cwd: "/tmp/project",
                startedAt: "2026-03-10T10:00:00Z",
                endedAt: "2026-03-10T10:00:05Z",
                exitCode: 0,
                error: null,
                sessionId: "pane-1",
              },
            ]);
          case "list_workflow_runs":
            expect(args?.limit).toBe(8);
            return Promise.resolve([]);
          case "get_agent_run_events":
            expect(args?.runId).toBe("run-1");
            return Promise.resolve([
              {
                id: "evt-1",
                runId: "run-1",
                providerId: "claude_code_cli",
                seq: 1,
                eventType: "assistant_output",
                stream: "stdout",
                text: "Transcript line from backend",
                createdAt: "2026-03-10T10:00:01Z",
              },
            ]);
          default:
            return Promise.resolve(null);
        }
      },
    );

    render(<AgentPanel />);

    expect(screen.getByTestId("workflow-panel")).toBeInTheDocument();
    expect(await screen.findByText("Refactor the parser")).toBeInTheDocument();
    expect(listenMock).toHaveBeenCalledWith(
      "agent-run-event",
      expect.any(Function),
    );

    fireEvent.click(screen.getByText("Refactor the parser"));

    expect(
      await screen.findByText("Transcript line from backend"),
    ).toBeInTheDocument();
  });

  it("submits operator runs against the active pane session and cwd", async () => {
    invokeMock.mockImplementation(
      (command: string, args?: { request?: unknown; limit?: number }) => {
        switch (command) {
          case "list_agent_runs":
            expect(args?.limit).toBe(12);
            return Promise.resolve([]);
          case "list_workflow_runs":
            expect(args?.limit).toBe(8);
            return Promise.resolve([]);
          case "start_agent_run":
            return Promise.resolve({
              runId: "run-2",
              providerId: "claude_code_cli",
              prompt: "Explain why the test fails",
              status: "running",
              approvalMode: "full_auto",
              cwd: "/tmp/project",
              startedAt: "2026-03-10T10:05:00Z",
              endedAt: null,
              exitCode: null,
              error: null,
              sessionId: "pane-1",
            });
          default:
            return Promise.resolve(null);
        }
      },
    );

    render(<AgentPanel />);

    fireEvent.change(
      screen.getByPlaceholderText(
        "Explain the failing command, draft a patch, compare provider output, or ask the agent to operate on the current repo.",
      ),
      {
        target: { value: "Explain why the test fails" },
      },
    );
    fireEvent.change(screen.getByLabelText("Run Mode"), {
      target: { value: "full_auto" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Run" }));

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("start_agent_run", {
        request: {
          providerId: "claude_code_cli",
          prompt: "Explain why the test fails",
          sessionId: "pane-1",
          workingDir: "/tmp/project",
          approvalMode: "full_auto",
        },
      });
    });

    expect(
      await screen.findByText("Waiting for transcript data..."),
    ).toBeInTheDocument();
  });

  it("explains why Run is disabled until a task is entered", async () => {
    invokeMock.mockImplementation(
      (command: string, args?: { limit?: number }) => {
        switch (command) {
          case "list_agent_runs":
            expect(args?.limit).toBe(12);
            return Promise.resolve([]);
          case "list_workflow_runs":
            expect(args?.limit).toBe(8);
            return Promise.resolve([]);
          default:
            return Promise.resolve(null);
        }
      },
    );

    render(<AgentPanel />);

    expect(
      await screen.findByText(
        "Claude Code (CLI) is installed and signed in. Enter a natural-language task to enable Run.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Run" })).toBeDisabled();
  });

  it("prefers the active pane session cwd over the tab fallback when starting a run", async () => {
    useTerminalStore.setState((state) => ({
      ...state,
      tabs: [
        {
          id: "tab-1",
          title: "Terminal 1",
          isActive: true,
          workingDir: "~",
          paneTree: { type: "terminal", sessionId: "pane-1" },
        },
      ],
      sessionWorkingDirs: { "pane-1": "/tmp/from-session" },
    }));

    invokeMock.mockImplementation(
      (command: string, args?: { request?: unknown; limit?: number }) => {
        switch (command) {
          case "list_agent_runs":
            expect(args?.limit).toBe(12);
            return Promise.resolve([]);
          case "list_workflow_runs":
            expect(args?.limit).toBe(8);
            return Promise.resolve([]);
          case "start_agent_run":
            return Promise.resolve({
              runId: "run-3",
              providerId: "claude_code_cli",
              prompt: "Explain the cwd mismatch",
              status: "running",
              approvalMode: "edit",
              cwd: "/tmp/from-session",
              startedAt: "2026-03-10T10:05:00Z",
              endedAt: null,
              exitCode: null,
              error: null,
              sessionId: "pane-1",
            });
          default:
            return Promise.resolve(null);
        }
      },
    );

    render(<AgentPanel />);

    fireEvent.change(
      screen.getByPlaceholderText(
        "Explain the failing command, draft a patch, compare provider output, or ask the agent to operate on the current repo.",
      ),
      {
        target: { value: "Explain the cwd mismatch" },
      },
    );
    fireEvent.click(screen.getByRole("button", { name: "Run" }));

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith("start_agent_run", {
        request: {
          providerId: "claude_code_cli",
          prompt: "Explain the cwd mismatch",
          sessionId: "pane-1",
          workingDir: "/tmp/from-session",
          approvalMode: "edit",
        },
      });
    });
  });

  it("streams transcript events without a React commit per chunk", async () => {
    invokeMock.mockImplementation(
      (command: string, args?: { runId?: string; limit?: number }) => {
        switch (command) {
          case "list_agent_runs":
            expect(args?.limit).toBe(12);
            return Promise.resolve([
              {
                runId: "run-1",
                providerId: "claude_code_cli",
                prompt: "Inspect the failing smoke test",
                status: "running",
                approvalMode: "edit",
                cwd: "/tmp/project",
                startedAt: "2026-03-10T10:00:00Z",
                endedAt: null,
                exitCode: null,
                error: null,
                sessionId: "pane-1",
              },
            ]);
          case "list_workflow_runs":
            expect(args?.limit).toBe(8);
            return Promise.resolve([]);
          case "get_agent_run_events":
            expect(args?.runId).toBe("run-1");
            return Promise.resolve([]);
          default:
            return Promise.resolve(null);
        }
      },
    );

    let commitCount = 0;
    render(
      <Profiler
        id="agent-panel"
        onRender={() => {
          commitCount += 1;
        }}
      >
        <AgentPanel />
      </Profiler>,
    );

    fireEvent.click(await screen.findByText("Inspect the failing smoke test"));
    expect(
      await screen.findByText("Waiting for transcript data..."),
    ).toBeInTheDocument();
    const baselineCommitCount = commitCount;

    expect(listenHandler).not.toBeNull();
    listenHandler?.({
      payload: {
        id: "evt-1",
        runId: "run-1",
        providerId: "claude_code_cli",
        seq: 1,
        eventType: "assistant_output",
        stream: "stdout",
        text: "Live chunk from provider",
        createdAt: "2026-03-10T10:00:02Z",
      },
    });

    await waitFor(() => {
      expect(screen.getByText("Live chunk from provider")).toBeInTheDocument();
    });
    expect(commitCount).toBe(baselineCommitCount);
  });

  it("renders degradation events as a warning banner in the transcript", async () => {
    invokeMock.mockImplementation(
      (command: string, args?: { runId?: string; limit?: number }) => {
        switch (command) {
          case "list_agent_runs":
            expect(args?.limit).toBe(12);
            return Promise.resolve([
              {
                runId: "run-1",
                providerId: "claude_code_cli",
                prompt: "Generate a large patch",
                status: "running",
                approvalMode: "edit",
                cwd: "/tmp/project",
                startedAt: "2026-03-10T10:00:00Z",
                endedAt: null,
                exitCode: null,
                error: null,
                sessionId: "pane-1",
              },
            ]);
          case "list_workflow_runs":
            expect(args?.limit).toBe(8);
            return Promise.resolve([]);
          case "get_agent_run_events":
            expect(args?.runId).toBe("run-1");
            return Promise.resolve([]);
          default:
            return Promise.resolve(null);
        }
      },
    );

    render(<AgentPanel />);

    fireEvent.click(await screen.findByText("Generate a large patch"));
    expect(
      await screen.findByText("Waiting for transcript data..."),
    ).toBeInTheDocument();

    expect(listenHandler).not.toBeNull();
    listenHandler?.({
      payload: {
        id: "evt-degradation",
        runId: "run-1",
        providerId: "claude_code_cli",
        seq: 99,
        eventType: "degradation",
        stream: "system",
        text: "Live output is under pressure. Older events remain in transcript history while the operator panel catches up.",
        createdAt: "2026-03-10T10:00:10Z",
      },
    });

    const bannerText =
      "Live output is under pressure. Older events remain in transcript history while the operator panel catches up.";
    await waitFor(() => {
      expect(screen.getByText(bannerText)).toBeInTheDocument();
    });

    const bannerNode = screen.getByText(bannerText);
    expect(
      screen.queryByText("Waiting for transcript data..."),
    ).not.toBeInTheDocument();
    expect(bannerNode.style.backgroundColor).toBe("var(--surface-warning)");
    expect(bannerNode.style.color).toBe("var(--warning)");
    expect(
      within(screen.getByTestId("agent-transcript")).queryByText(bannerText),
    ).not.toBeInTheDocument();
  });

  it("replays persisted degradation notices as a banner when reopening a run", async () => {
    const bannerText =
      "Live output is under pressure. Older events remain in transcript history while the operator panel catches up.";

    invokeMock.mockImplementation(
      (command: string, args?: { runId?: string; limit?: number }) => {
        switch (command) {
          case "list_agent_runs":
            expect(args?.limit).toBe(12);
            return Promise.resolve([
              {
                runId: "run-1",
                providerId: "claude_code_cli",
                prompt: "Replay the stored transcript",
                status: "completed",
                approvalMode: "edit",
                cwd: "/tmp/project",
                startedAt: "2026-03-10T10:00:00Z",
                endedAt: "2026-03-10T10:00:05Z",
                exitCode: 0,
                error: null,
                sessionId: "pane-1",
              },
            ]);
          case "list_workflow_runs":
            expect(args?.limit).toBe(8);
            return Promise.resolve([]);
          case "get_agent_run_events":
            expect(args?.runId).toBe("run-1");
            return Promise.resolve([
              {
                id: "evt-1",
                runId: "run-1",
                providerId: "claude_code_cli",
                seq: 1,
                eventType: "assistant_output",
                stream: "stdout",
                text: "Persisted transcript line",
                createdAt: "2026-03-10T10:00:01Z",
              },
              {
                id: "evt-degradation",
                runId: "run-1",
                providerId: "claude_code_cli",
                seq: 2,
                eventType: "degradation",
                stream: "system",
                text: bannerText,
                createdAt: "2026-03-10T10:00:02Z",
              },
            ]);
          default:
            return Promise.resolve(null);
        }
      },
    );

    render(<AgentPanel />);

    fireEvent.click(await screen.findByText("Replay the stored transcript"));

    expect(
      await screen.findByText("Persisted transcript line"),
    ).toBeInTheDocument();
    expect(
      await screen.findByTestId("agent-transcript-degradation-banner"),
    ).toHaveTextContent(bannerText);
    expect(
      within(screen.getByTestId("agent-transcript")).queryByText(bannerText),
    ).not.toBeInTheDocument();
  });

  it("renders an honest operator-history error instead of the empty-state copy", async () => {
    invokeMock.mockImplementation(
      (command: string, args?: { limit?: number }) => {
        switch (command) {
          case "list_agent_runs":
            expect(args?.limit).toBe(12);
            return Promise.reject(new Error("SQLite persistence unavailable"));
          default:
            return Promise.resolve(null);
        }
      },
    );

    render(<AgentPanel />);

    expect(
      await screen.findByText(
        "Operator history unavailable: SQLite persistence unavailable",
      ),
    ).toBeInTheDocument();
    expect(screen.queryByText("No operator runs yet.")).not.toBeInTheDocument();
  });

  it("renders an honest transcript error when persisted transcript loading fails", async () => {
    invokeMock.mockImplementation(
      (command: string, args?: { runId?: string; limit?: number }) => {
        switch (command) {
          case "list_agent_runs":
            expect(args?.limit).toBe(12);
            return Promise.resolve([
              {
                runId: "run-1",
                providerId: "claude_code_cli",
                prompt: "Replay the stored transcript",
                status: "completed",
                approvalMode: "edit",
                cwd: "/tmp/project",
                startedAt: "2026-03-10T10:00:00Z",
                endedAt: "2026-03-10T10:00:05Z",
                exitCode: 0,
                error: null,
                sessionId: "pane-1",
              },
            ]);
          case "get_agent_run_events":
            expect(args?.runId).toBe("run-1");
            return Promise.reject(new Error("Transcript storage unavailable"));
          default:
            return Promise.resolve(null);
        }
      },
    );

    render(<AgentPanel />);

    fireEvent.click(await screen.findByText("Replay the stored transcript"));

    expect(
      await screen.findByText(
        "Transcript unavailable: Transcript storage unavailable",
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByText("Waiting for transcript data..."),
    ).not.toBeInTheDocument();
  });
});
