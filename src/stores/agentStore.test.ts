import { beforeEach, describe, expect, it } from "vitest";
import { useAgentStore, type AgentInfo } from "./agentStore";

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

const MOCK_AGENTS: AgentInfo[] = [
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
    status: "not_found",
    authStatus: "unknown",
  },
  {
    id: "gemini_cli",
    name: "Gemini CLI",
    status: "detected",
    authStatus: "unauthenticated",
    version: "0.5.0",
  },
];

describe("agentStore", () => {
  beforeEach(() => {
    resetAgentStore();
  });

  // --- setAgents ---

  it("selects the first detected agent when agent data is loaded", () => {
    useAgentStore.getState().setAgents([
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
        status: "not_found",
        authStatus: "unknown",
      },
    ]);

    const state = useAgentStore.getState();

    expect(state.selectedAgentId).toBe("claude_code_cli");
    expect(state.agents).toHaveLength(2);
  });

  it("selects no agent when none are detected", () => {
    useAgentStore.getState().setAgents([
      {
        id: "codex_cli",
        name: "Codex",
        status: "not_found",
        authStatus: "unknown",
      },
    ]);

    const state = useAgentStore.getState();
    expect(state.selectedAgentId).toBeNull();
  });

  it("selects no agent when agents list is empty", () => {
    useAgentStore.getState().setAgents([]);
    const state = useAgentStore.getState();
    expect(state.selectedAgentId).toBeNull();
    expect(state.agents).toHaveLength(0);
  });

  it("loads all three mock agents correctly", () => {
    useAgentStore.getState().setAgents(MOCK_AGENTS);
    const state = useAgentStore.getState();
    expect(state.agents).toHaveLength(3);
    expect(state.selectedAgentId).toBe("claude_code_cli");
  });

  // --- selectAgent ---

  it("manually selects a specific agent", () => {
    useAgentStore.getState().setAgents(MOCK_AGENTS);
    useAgentStore.getState().selectAgent("gemini_cli");
    expect(useAgentStore.getState().selectedAgentId).toBe("gemini_cli");
  });

  it("selects null (deselects) agent", () => {
    useAgentStore.getState().setAgents(MOCK_AGENTS);
    useAgentStore.getState().selectAgent(null);
    expect(useAgentStore.getState().selectedAgentId).toBeNull();
  });

  it("stores the draft prompt for the operator panel", () => {
    useAgentStore.getState().setDraftPrompt("Explain why this test fails");
    expect(useAgentStore.getState().draftPrompt).toBe("Explain why this test fails");
  });

  it("updates the selected approval mode", () => {
    useAgentStore.getState().setApprovalMode("full_auto");
    expect(useAgentStore.getState().approvalMode).toBe("full_auto");
  });

  it("upserts runs and keeps the newest first", () => {
    useAgentStore.getState().upsertRun({
      runId: "run-1",
      providerId: "claude_code_cli",
      prompt: "Explain a bug",
      status: "completed",
      approvalMode: "edit",
      cwd: "/tmp/project",
      startedAt: "2026-03-10T10:00:00Z",
      endedAt: "2026-03-10T10:00:05Z",
      exitCode: 0,
      error: null,
      sessionId: "session-1",
    });
    useAgentStore.getState().upsertRun({
      runId: "run-2",
      providerId: "codex_cli",
      prompt: "Draft a patch",
      status: "running",
      approvalMode: "edit",
      cwd: "/tmp/project",
      startedAt: "2026-03-10T10:01:00Z",
      endedAt: null,
      exitCode: null,
      error: null,
      sessionId: "session-1",
    });

    const state = useAgentStore.getState();
    expect(state.runs).toHaveLength(2);
    expect(state.runs[0].runId).toBe("run-2");
  });

  it("replaces an existing run when the same run id is upserted", () => {
    useAgentStore.getState().upsertRun({
      runId: "run-1",
      providerId: "claude_code_cli",
      prompt: "Explain a bug",
      status: "running",
      approvalMode: "edit",
      cwd: "/tmp/project",
      startedAt: "2026-03-10T10:00:00Z",
      endedAt: null,
      exitCode: null,
      error: null,
      sessionId: "session-1",
    });
    useAgentStore.getState().upsertRun({
      runId: "run-1",
      providerId: "claude_code_cli",
      prompt: "Explain a bug",
      status: "completed",
      approvalMode: "edit",
      cwd: "/tmp/project",
      startedAt: "2026-03-10T10:00:00Z",
      endedAt: "2026-03-10T10:00:03Z",
      exitCode: 0,
      error: null,
      sessionId: "session-1",
    });

    const [run] = useAgentStore.getState().runs;
    expect(run.status).toBe("completed");
    expect(run.exitCode).toBe(0);
  });

  // --- updateAgentStatus ---

  it("updates agent auth state without replacing other agent fields", () => {
    useAgentStore.getState().setAgents([
      {
        id: "claude_code_cli",
        name: "Claude Code",
        status: "detected",
        authStatus: "unknown",
        version: "1.0.0",
      },
    ]);

    useAgentStore
      .getState()
      .updateAgentStatus("claude_code_cli", "detected", "authenticated");

    const [agent] = useAgentStore.getState().agents;

    expect(agent).toEqual(
      expect.objectContaining({
        id: "claude_code_cli",
        status: "detected",
        authStatus: "authenticated",
        version: "1.0.0",
      })
    );
  });

  it("updates agent status without changing auth when auth is omitted", () => {
    useAgentStore.getState().setAgents([
      {
        id: "codex_cli",
        name: "Codex",
        status: "not_found",
        authStatus: "unknown",
      },
    ]);

    useAgentStore.getState().updateAgentStatus("codex_cli", "detected");

    const [agent] = useAgentStore.getState().agents;
    expect(agent.status).toBe("detected");
    expect(agent.authStatus).toBe("unknown"); // unchanged
  });

  it("does not modify other agents when updating one", () => {
    useAgentStore.getState().setAgents(MOCK_AGENTS);

    useAgentStore
      .getState()
      .updateAgentStatus("codex_cli", "detected", "authenticated");

    const state = useAgentStore.getState();
    const claude = state.agents.find((a) => a.id === "claude_code_cli");
    const codex = state.agents.find((a) => a.id === "codex_cli");
    const gemini = state.agents.find((a) => a.id === "gemini_cli");

    expect(claude?.status).toBe("detected");
    expect(codex?.status).toBe("detected");
    expect(codex?.authStatus).toBe("authenticated");
    expect(gemini?.status).toBe("detected");
    expect(gemini?.authStatus).toBe("unauthenticated");
  });

  it("does nothing when updating a nonexistent agent", () => {
    useAgentStore.getState().setAgents(MOCK_AGENTS);

    useAgentStore
      .getState()
      .updateAgentStatus("nonexistent", "detected", "authenticated");

    const state = useAgentStore.getState();
    expect(state.agents).toHaveLength(3);
    // All agents should be unchanged
    expect(state.agents).toEqual(MOCK_AGENTS);
  });

  // --- Status transitions ---

  it("transitions agent from checking to detected", () => {
    useAgentStore.getState().setAgents([
      {
        id: "claude_code_cli",
        name: "Claude Code",
        status: "checking",
        authStatus: "unknown",
      },
    ]);

    useAgentStore
      .getState()
      .updateAgentStatus("claude_code_cli", "detected", "authenticated");

    const [agent] = useAgentStore.getState().agents;
    expect(agent.status).toBe("detected");
    expect(agent.authStatus).toBe("authenticated");
  });

  it("handles version_bad status correctly", () => {
    useAgentStore.getState().setAgents([
      {
        id: "codex_cli",
        name: "Codex",
        status: "version_bad",
        authStatus: "unknown",
        version: "0.0.1",
      },
    ]);

    const [agent] = useAgentStore.getState().agents;
    expect(agent.status).toBe("version_bad");
    expect(agent.version).toBe("0.0.1");
  });
});
