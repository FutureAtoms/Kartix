import { useCallback, useEffect, useMemo, useState } from "react";
import { RefreshCw } from "lucide-react";
import Spinner from "../ui/Spinner";
import {
  getWorkflowSteps,
  isTauriRuntime,
  listWorkflowRuns,
  startWorkflowRun,
  type ApprovalMode,
  type WorkflowRunRequest,
  type WorkflowRunSummary,
  type WorkflowStepSummary,
} from "../../lib/tauri";
import { useAgentStore, type AgentInfo } from "../../stores/agentStore";

type WorkflowMode = "sequential" | "parallel";

interface WorkflowPanelProps {
  agents: AgentInfo[];
  activeCwd: string;
  activePaneSessionId: string | null;
}

interface WorkflowDraft {
  mode: WorkflowMode;
  prompt: string;
  workingDir: string | null;
  sessionId: string | null;
  approvalMode: ApprovalMode;
  sequentialReviewerId: string;
  sequentialExecutorId: string;
  parallelReviewerAId: string;
  parallelReviewerBId: string;
  parallelJoinId: string;
}

function isRunnableStatus(status: string | undefined) {
  return status === "detected" || status === "detected_warn";
}

function workflowStatusTone(status: string) {
  switch (status) {
    case "completed":
      return "var(--success)";
    case "failed":
      return "var(--error)";
    default:
      return "var(--warning)";
  }
}

function defaultSelection(current: string, candidates: string[], preferred: string) {
  if (current && candidates.includes(current)) {
    return current;
  }
  if (preferred && candidates.includes(preferred)) {
    return preferred;
  }
  return candidates[0] ?? "";
}

function preferredWorkflowSelections(agents: AgentInfo[]) {
  const runnable = agents.filter((agent) => isRunnableStatus(agent.status));
  const runnableIds = runnable.map((agent) => agent.id);
  const authenticatedIds = runnable
    .filter((agent) => agent.authStatus === "authenticated")
    .map((agent) => agent.id);

  const primary = authenticatedIds[0] ?? runnableIds[0] ?? "";
  const secondary = authenticatedIds.length > 1
    ? authenticatedIds[1]
    : authenticatedIds.length === 1
      ? authenticatedIds[0] ?? ""
      : runnableIds[1] ?? primary;
  const tertiary = authenticatedIds.length > 2
    ? authenticatedIds[2]
    : secondary || primary;

  return {
    sequentialReviewerId: primary,
    sequentialExecutorId: secondary || primary,
    parallelReviewerAId: primary,
    parallelReviewerBId: secondary || primary,
    parallelJoinId: tertiary || secondary || primary,
  };
}

export function buildWorkflowRequest(draft: WorkflowDraft): WorkflowRunRequest {
  if (draft.mode === "parallel") {
    return {
      prompt: draft.prompt,
      sessionId: draft.sessionId,
      workingDir: draft.workingDir,
      stages: [
        {
          id: "fanout",
          execution: "parallel",
          steps: [
            {
              id: "review-a",
              providerId: draft.parallelReviewerAId,
              promptTemplate: "{{workflow.prompt}}",
              approvalMode: "review",
            },
            {
              id: "review-b",
              providerId: draft.parallelReviewerBId,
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
              providerId: draft.parallelJoinId,
              promptTemplate:
                "Use Kartix's combined fan-out handoff to continue the task:\n{{stage.previous.output}}",
              approvalMode: draft.approvalMode,
            },
          ],
        },
      ],
    };
  }

  return {
    prompt: draft.prompt,
    sessionId: draft.sessionId,
    workingDir: draft.workingDir,
    stages: [
      {
        id: "review",
        execution: "sequential",
        steps: [
          {
            id: "review-stage",
            providerId: draft.sequentialReviewerId,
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
            providerId: draft.sequentialExecutorId,
            promptTemplate:
              "Continue from Kartix's prior stage handoff and complete the task:\n{{stage.previous.output}}",
            approvalMode: draft.approvalMode,
          },
        ],
      },
    ],
  };
}

export default function WorkflowPanel({
  agents,
  activeCwd,
  activePaneSessionId,
}: WorkflowPanelProps) {
  const approvalMode = useAgentStore((s) => s.approvalMode);
  const tauriRuntime = isTauriRuntime();
  const runnableAgents = useMemo(
    () => agents.filter((agent) => isRunnableStatus(agent.status)),
    [agents]
  );
  const runnableIds = useMemo(
    () => runnableAgents.map((agent) => agent.id),
    [runnableAgents]
  );
  const preferredSelections = useMemo(
    () => preferredWorkflowSelections(runnableAgents),
    [runnableAgents]
  );
  const [mode, setMode] = useState<WorkflowMode>("sequential");
  const [workflowPrompt, setWorkflowPrompt] = useState("");
  const [sequentialReviewerId, setSequentialReviewerId] = useState("");
  const [sequentialExecutorId, setSequentialExecutorId] = useState("");
  const [parallelReviewerAId, setParallelReviewerAId] = useState("");
  const [parallelReviewerBId, setParallelReviewerBId] = useState("");
  const [parallelJoinId, setParallelJoinId] = useState("");
  const [workflowRuns, setWorkflowRuns] = useState<WorkflowRunSummary[]>([]);
  const [activeRunId, setActiveRunId] = useState<string | null>(null);
  const [stepsByRunId, setStepsByRunId] = useState<Record<string, WorkflowStepSummary[]>>({});
  const [loadingRuns, setLoadingRuns] = useState(false);
  const [loadingSteps, setLoadingSteps] = useState(false);
  const [runningWorkflow, setRunningWorkflow] = useState(false);
  const [panelError, setPanelError] = useState<string | null>(null);
  const [runsLoadError, setRunsLoadError] = useState<string | null>(null);
  const [stepsLoadErrors, setStepsLoadErrors] = useState<Record<string, string>>({});

  useEffect(() => {
    setSequentialReviewerId((current) =>
      defaultSelection(current, runnableIds, preferredSelections.sequentialReviewerId)
    );
    setSequentialExecutorId((current) =>
      defaultSelection(current, runnableIds, preferredSelections.sequentialExecutorId)
    );
    setParallelReviewerAId((current) =>
      defaultSelection(current, runnableIds, preferredSelections.parallelReviewerAId)
    );
    setParallelReviewerBId((current) =>
      defaultSelection(current, runnableIds, preferredSelections.parallelReviewerBId)
    );
    setParallelJoinId((current) =>
      defaultSelection(current, runnableIds, preferredSelections.parallelJoinId)
    );
  }, [preferredSelections, runnableIds]);

  const refreshRuns = useCallback(async () => {
    if (!tauriRuntime) return;
    setLoadingRuns(true);
    try {
      const nextRunsResult = await listWorkflowRuns(8);
      const nextRuns = Array.isArray(nextRunsResult) ? nextRunsResult : [];
      setWorkflowRuns(nextRuns);
      setActiveRunId((current) =>
        current && nextRuns.some((run) => run.runId === current)
          ? current
          : nextRuns[0]?.runId ?? null
      );
      setRunsLoadError(null);
    } catch (error) {
      setRunsLoadError(error instanceof Error ? error.message : "Failed to load workflow history.");
    } finally {
      setLoadingRuns(false);
    }
  }, [tauriRuntime]);

  const loadSteps = useCallback(
    async (runId: string) => {
      if (!tauriRuntime) return;
      setLoadingSteps(true);
      setStepsLoadErrors((current) => {
        if (!(runId in current)) {
          return current;
        }
        const next = { ...current };
        delete next[runId];
        return next;
      });
      try {
        const stepsResult = await getWorkflowSteps(runId);
        const steps = Array.isArray(stepsResult) ? stepsResult : [];
        setStepsByRunId((current) => ({ ...current, [runId]: steps }));
        setStepsLoadErrors((current) => {
          if (!(runId in current)) {
            return current;
          }
          const next = { ...current };
          delete next[runId];
          return next;
        });
      } catch (error) {
        setStepsLoadErrors((current) => ({
          ...current,
          [runId]:
            error instanceof Error ? error.message : "Failed to load workflow steps.",
        }));
      } finally {
        setLoadingSteps(false);
      }
    },
    [tauriRuntime]
  );

  useEffect(() => {
    void refreshRuns();
  }, [refreshRuns]);

  useEffect(() => {
    if (!activeRunId || stepsByRunId[activeRunId]) return;
    void loadSteps(activeRunId);
  }, [activeRunId, loadSteps, stepsByRunId]);

  const activeRunSteps = activeRunId ? stepsByRunId[activeRunId] ?? [] : [];
  const activeRunStepsError = activeRunId ? stepsLoadErrors[activeRunId] ?? null : null;
  const workingDir = activeCwd.startsWith("~") ? null : activeCwd;

  const canStartSequential =
    sequentialReviewerId.length > 0 &&
    sequentialExecutorId.length > 0 &&
    workflowPrompt.trim().length > 0;
  const canStartParallel =
    parallelReviewerAId.length > 0 &&
    parallelReviewerBId.length > 0 &&
    parallelJoinId.length > 0 &&
    workflowPrompt.trim().length > 0;

  const handleStartWorkflow = async () => {
    if (!tauriRuntime) return;
    if (mode === "sequential" && !canStartSequential) {
      setPanelError("Choose both workflow providers and enter a workflow goal.");
      return;
    }
    if (mode === "parallel" && !canStartParallel) {
      setPanelError("Choose the fan-out and join providers, then enter a workflow goal.");
      return;
    }

    setRunningWorkflow(true);
    setPanelError(null);

    try {
      const summary = await startWorkflowRun(
        buildWorkflowRequest({
          mode,
          prompt: workflowPrompt.trim(),
          workingDir,
          sessionId: activePaneSessionId,
          approvalMode,
          sequentialReviewerId,
          sequentialExecutorId,
          parallelReviewerAId,
          parallelReviewerBId,
          parallelJoinId,
        })
      );
      setWorkflowRuns((current) => {
        const next = [summary, ...current.filter((run) => run.runId !== summary.runId)];
        next.sort((left, right) => right.startedAt.localeCompare(left.startedAt));
        return next;
      });
      setRunsLoadError(null);
      setActiveRunId(summary.runId);
      const steps = await getWorkflowSteps(summary.runId);
      setStepsByRunId((current) => ({ ...current, [summary.runId]: steps }));
      setStepsLoadErrors((current) => {
        if (!(summary.runId in current)) {
          return current;
        }
        const next = { ...current };
        delete next[summary.runId];
        return next;
      });
    } catch (error) {
      setPanelError(
        error instanceof Error ? error.message : "Failed to start workflow orchestration."
      );
    } finally {
      setRunningWorkflow(false);
    }
  };

  return (
    <div
      className="rounded-md border p-3 space-y-3"
      style={{
        borderColor: "var(--border)",
        backgroundColor: "var(--bg-surface)",
      }}
    >
      <div className="space-y-1">
        <div
          className="text-[11px] uppercase tracking-wider"
          style={{ color: "var(--text-secondary)" }}
        >
          Workflow orchestration
        </div>
        <div className="text-xs" style={{ color: "var(--text-secondary)" }}>
          Run a narrow Kartix-controlled workflow across registered providers without turning
          the operator panel into a generic DAG builder.
        </div>
      </div>

      {!tauriRuntime && (
        <div
          className="text-xs rounded px-2 py-2"
          style={{
            backgroundColor: "var(--surface-warning)",
            color: "var(--warning)",
          }}
        >
          Native workflow execution requires the Tauri desktop runtime.
        </div>
      )}

      {panelError && (
        <div
          className="rounded px-2 py-2 text-xs"
          style={{
            backgroundColor: "var(--surface-error)",
            color: "var(--error)",
          }}
        >
          {panelError}
        </div>
      )}

      <div className="grid grid-cols-2 gap-2">
        <div>
          <label
            htmlFor="workflow-mode"
            className="block text-[11px] mb-1"
            style={{ color: "var(--text-secondary)" }}
          >
            Mode
          </label>
          <select
            id="workflow-mode"
            value={mode}
            onChange={(event) => setMode(event.target.value as WorkflowMode)}
            className="w-full rounded px-2 py-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)]"
            style={{
              backgroundColor: "var(--bg-primary)",
              border: "1px solid var(--border)",
              color: "var(--text-primary)",
            }}
          >
            <option value="sequential">Sequential baton</option>
            <option value="parallel">Parallel fan-out</option>
          </select>
        </div>

        <div>
          <div className="text-[11px] mb-1" style={{ color: "var(--text-secondary)" }}>
            Working Dir
          </div>
          <div
            className="rounded px-2 py-2 text-xs truncate"
            title={activeCwd}
            style={{
              backgroundColor: "var(--bg-primary)",
              border: "1px solid var(--border)",
              color: "var(--text-primary)",
            }}
          >
            {activeCwd}
          </div>
        </div>
      </div>

      <label
        htmlFor="workflow-prompt"
        className="block text-[11px]"
        style={{ color: "var(--text-secondary)" }}
      >
        Workflow goal
      </label>
      <textarea
        id="workflow-prompt"
        value={workflowPrompt}
        onChange={(event) => setWorkflowPrompt(event.target.value)}
        rows={4}
        placeholder="Inspect the current repo, hand off the findings, then complete the fix."
        className="w-full rounded px-2 py-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)] resize-y"
        style={{
          backgroundColor: "var(--bg-primary)",
          border: "1px solid var(--border)",
          color: "var(--text-primary)",
        }}
      />

      {mode === "sequential" ? (
        <div className="grid grid-cols-2 gap-2">
          <div>
            <label
              htmlFor="workflow-sequential-reviewer"
              className="block text-[11px] mb-1"
              style={{ color: "var(--text-secondary)" }}
            >
              Stage 1 reviewer
            </label>
            <select
              id="workflow-sequential-reviewer"
              value={sequentialReviewerId}
              onChange={(event) => setSequentialReviewerId(event.target.value)}
              className="w-full rounded px-2 py-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)]"
              style={{
                backgroundColor: "var(--bg-primary)",
                border: "1px solid var(--border)",
                color: "var(--text-primary)",
              }}
            >
              <option value="">Choose provider</option>
              {runnableAgents.map((agent) => (
                <option key={agent.id} value={agent.id}>
                  {agent.name}
                </option>
              ))}
            </select>
          </div>

          <div>
            <label
              htmlFor="workflow-sequential-executor"
              className="block text-[11px] mb-1"
              style={{ color: "var(--text-secondary)" }}
            >
              Stage 2 executor
            </label>
            <select
              id="workflow-sequential-executor"
              value={sequentialExecutorId}
              onChange={(event) => setSequentialExecutorId(event.target.value)}
              className="w-full rounded px-2 py-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)]"
              style={{
                backgroundColor: "var(--bg-primary)",
                border: "1px solid var(--border)",
                color: "var(--text-primary)",
              }}
            >
              <option value="">Choose provider</option>
              {runnableAgents.map((agent) => (
                <option key={agent.id} value={agent.id}>
                  {agent.name}
                </option>
              ))}
            </select>
          </div>
        </div>
      ) : (
        <div className="grid grid-cols-3 gap-2">
          <div>
            <label
              htmlFor="workflow-parallel-a"
              className="block text-[11px] mb-1"
              style={{ color: "var(--text-secondary)" }}
            >
              Fan-out A
            </label>
            <select
              id="workflow-parallel-a"
              value={parallelReviewerAId}
              onChange={(event) => setParallelReviewerAId(event.target.value)}
              className="w-full rounded px-2 py-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)]"
              style={{
                backgroundColor: "var(--bg-primary)",
                border: "1px solid var(--border)",
                color: "var(--text-primary)",
              }}
            >
              <option value="">Choose provider</option>
              {runnableAgents.map((agent) => (
                <option key={agent.id} value={agent.id}>
                  {agent.name}
                </option>
              ))}
            </select>
          </div>

          <div>
            <label
              htmlFor="workflow-parallel-b"
              className="block text-[11px] mb-1"
              style={{ color: "var(--text-secondary)" }}
            >
              Fan-out B
            </label>
            <select
              id="workflow-parallel-b"
              value={parallelReviewerBId}
              onChange={(event) => setParallelReviewerBId(event.target.value)}
              className="w-full rounded px-2 py-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)]"
              style={{
                backgroundColor: "var(--bg-primary)",
                border: "1px solid var(--border)",
                color: "var(--text-primary)",
              }}
            >
              <option value="">Choose provider</option>
              {runnableAgents.map((agent) => (
                <option key={agent.id} value={agent.id}>
                  {agent.name}
                </option>
              ))}
            </select>
          </div>

          <div>
            <label
              htmlFor="workflow-parallel-join"
              className="block text-[11px] mb-1"
              style={{ color: "var(--text-secondary)" }}
            >
              Join provider
            </label>
            <select
              id="workflow-parallel-join"
              value={parallelJoinId}
              onChange={(event) => setParallelJoinId(event.target.value)}
              className="w-full rounded px-2 py-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)]"
              style={{
                backgroundColor: "var(--bg-primary)",
                border: "1px solid var(--border)",
                color: "var(--text-primary)",
              }}
            >
              <option value="">Choose provider</option>
              {runnableAgents.map((agent) => (
                <option key={agent.id} value={agent.id}>
                  {agent.name}
                </option>
              ))}
            </select>
          </div>
        </div>
      )}

      <div className="flex items-center justify-between gap-2">
        <div className="text-[11px]" style={{ color: "var(--text-secondary)" }}>
          Parallel fan-out stays read-only. The current operator mode applies to the sequential
          execution step.
        </div>
        <button
          onClick={() => void handleStartWorkflow()}
          disabled={
            !tauriRuntime ||
            runningWorkflow ||
            runnableAgents.length === 0 ||
            (mode === "sequential" ? !canStartSequential : !canStartParallel)
          }
          className="rounded px-3 py-2 text-sm font-medium disabled:opacity-50 cursor-pointer"
          style={{
            backgroundColor: "var(--accent)",
            color: "var(--bg-primary)",
          }}
        >
          {runningWorkflow ? "Running workflow..." : "Run Workflow"}
        </button>
      </div>

      <div
        className="rounded-md border p-3 space-y-2"
        style={{
          borderColor: "var(--border)",
          backgroundColor: "var(--bg-primary)",
        }}
      >
        <div className="flex items-center justify-between">
          <div
            className="text-[11px] uppercase tracking-wider"
            style={{ color: "var(--text-secondary)" }}
          >
            Recent workflows
          </div>
          <button
            onClick={() => void refreshRuns()}
            className="text-[11px] cursor-pointer flex items-center gap-1"
            style={{ color: "var(--accent)" }}
        >
          {loadingRuns ? <Spinner size={12} /> : <RefreshCw size={12} />}
          {loadingRuns ? "Refreshing..." : "Refresh"}
          </button>
        </div>

        {runsLoadError && (
          <div className="text-xs rounded px-2 py-2" style={{ backgroundColor: "var(--surface-error)", color: "var(--error)" }}>
            Workflow history unavailable: {runsLoadError}
          </div>
        )}

        {workflowRuns.length === 0 && !runsLoadError && (
          <div className="text-xs" style={{ color: "var(--text-secondary)" }}>
            No workflow runs yet.
          </div>
        )}

        {workflowRuns.map((run) => (
          <button
            key={run.runId}
            onClick={() => {
              setActiveRunId(run.runId);
              void loadSteps(run.runId);
            }}
            className="w-full rounded px-2 py-2 text-left cursor-pointer"
            style={{
              backgroundColor:
                run.runId === activeRunId ? "var(--bg-active)" : "transparent",
              border: `1px solid ${
                run.runId === activeRunId ? "var(--accent)" : "var(--border)"
              }`,
            }}
          >
            <div className="flex items-center justify-between gap-2">
              <span className="text-xs font-medium truncate" style={{ color: "var(--text-primary)" }}>
                {run.prompt}
              </span>
              <span className="text-[11px] uppercase" style={{ color: workflowStatusTone(run.status) }}>
                {run.status}
              </span>
            </div>
            <div className="mt-1 text-[11px]" style={{ color: "var(--text-secondary)" }}>
              {run.cwd}
            </div>
          </button>
        ))}
      </div>

      <div
        className="rounded-md border p-3 space-y-2"
        style={{
          borderColor: "var(--border)",
          backgroundColor: "var(--bg-primary)",
        }}
      >
        <div
          className="text-[11px] uppercase tracking-wider"
          style={{ color: "var(--text-secondary)" }}
        >
          Workflow steps
        </div>

        {!activeRunId && (
          <div className="text-xs" style={{ color: "var(--text-secondary)" }}>
            Select a workflow run to inspect its persisted stage history.
          </div>
        )}

        {activeRunId && loadingSteps && activeRunSteps.length === 0 && (
          <div className="text-xs" style={{ color: "var(--text-secondary)" }}>
            <span className="flex items-center gap-2"><Spinner size={14} /> Loading step history...</span>
          </div>
        )}

        {activeRunId && activeRunStepsError && (
          <div className="text-xs rounded px-2 py-2" style={{ backgroundColor: "var(--surface-error)", color: "var(--error)" }}>
            Workflow step history unavailable: {activeRunStepsError}
          </div>
        )}

        {activeRunId && activeRunSteps.length === 0 && !loadingSteps && !activeRunStepsError && (
          <div className="text-xs" style={{ color: "var(--text-secondary)" }}>
            No step history recorded for this workflow yet.
          </div>
        )}

        {activeRunSteps.map((step) => (
          <div
            key={step.id}
            className="rounded border px-2 py-2 space-y-1"
            style={{
              borderColor: "var(--border)",
              backgroundColor: "var(--bg-surface)",
            }}
          >
            <div className="flex items-center justify-between gap-2">
              <span className="text-xs font-medium" style={{ color: "var(--text-primary)" }}>
                {step.stageId} / {step.providerId}
              </span>
              <span className="text-[11px] uppercase" style={{ color: workflowStatusTone(step.status) }}>
                {step.status}
              </span>
            </div>
            <div className="text-[11px]" style={{ color: "var(--text-secondary)" }}>
              {step.executionMode} · {step.stepId}
            </div>
            {step.outputSummary && (
              <div
                className="text-[11px] whitespace-pre-wrap break-words"
                style={{ color: "var(--text-primary)" }}
              >
                {step.outputSummary}
              </div>
            )}
            {step.error && (
              <div className="text-[11px]" style={{ color: "var(--error)" }}>
                {step.error}
              </div>
            )}
          </div>
        ))}
      </div>
    </div>
  );
}
