/**
 * Zustand store for agent UI state.
 */
import { create } from "zustand";
import type { AgentRunSummary, ApprovalMode } from "../lib/tauri";

export interface AgentInfo {
  id: string;
  name: string;
  status: "detected" | "detected_warn" | "version_bad" | "version_old" | "not_found" | "checking";
  version?: string;
  authStatus: "authenticated" | "unauthenticated" | "unknown";
  path?: string;
}

interface AgentState {
  agents: AgentInfo[];
  selectedAgentId: string | null;
  draftPrompt: string;
  approvalMode: ApprovalMode;
  activeRunId: string | null;
  runs: AgentRunSummary[];

  // Actions
  setAgents: (agents: AgentInfo[]) => void;
  selectAgent: (id: string | null) => void;
  setDraftPrompt: (prompt: string) => void;
  setApprovalMode: (mode: ApprovalMode) => void;
  setRuns: (runs: AgentRunSummary[]) => void;
  upsertRun: (run: AgentRunSummary) => void;
  setActiveRunId: (runId: string | null) => void;
  updateAgentStatus: (
    id: string,
    status: AgentInfo["status"],
    authStatus?: AgentInfo["authStatus"]
  ) => void;
}

export const useAgentStore = create<AgentState>()((set) => ({
  agents: [],
  selectedAgentId: null,
  draftPrompt: "",
  approvalMode: "edit",
  activeRunId: null,
  runs: [],

  setAgents: (agents) =>
    set((state) => {
      const currentSelectionStillValid = state.selectedAgentId &&
        agents.some((agent) => agent.id === state.selectedAgentId);
      const nextSelection = currentSelectionStillValid
        ? state.selectedAgentId
        : agents.find((a) => a.status === "detected")?.id ??
          agents.find((a) => a.status === "detected_warn")?.id ??
          null;

      return {
        agents,
        selectedAgentId: nextSelection,
      };
    }),

  selectAgent: (id) => set({ selectedAgentId: id }),

  setDraftPrompt: (draftPrompt) => set({ draftPrompt }),

  setApprovalMode: (approvalMode) => set({ approvalMode }),

  setRuns: (runs) =>
    set((state) => ({
      runs,
      activeRunId: state.activeRunId && runs.some((run) => run.runId === state.activeRunId)
        ? state.activeRunId
        : runs[0]?.runId ?? null,
    })),

  upsertRun: (run) =>
    set((state) => {
      const existing = state.runs.find((entry) => entry.runId === run.runId);
      const nextRuns = existing
        ? state.runs.map((entry) => (entry.runId === run.runId ? run : entry))
        : [run, ...state.runs];

      nextRuns.sort((left, right) => right.startedAt.localeCompare(left.startedAt));

      return {
        runs: nextRuns,
      };
    }),

  setActiveRunId: (activeRunId) => set({ activeRunId }),

  updateAgentStatus: (id, status, authStatus) =>
    set((state) => ({
      agents: state.agents.map((agent) =>
        agent.id === id
          ? {
              ...agent,
              status,
              ...(authStatus !== undefined ? { authStatus } : {}),
            }
          : agent
      ),
    })),
}));
