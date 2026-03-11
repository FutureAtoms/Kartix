import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { Play, Square, RefreshCw, Copy } from "lucide-react";
import AgentStatus from "./AgentStatus";
import WorkflowPanel from "./WorkflowPanel";
import Spinner from "../ui/Spinner";
import {
  cancelAgentRun,
  getAgentRunEvents,
  isTauriRuntime,
  listAgentRuns,
  startAgentRun,
  type AgentRunEvent,
} from "../../lib/tauri";
import { useAgentStore } from "../../stores/agentStore";
import { useTerminalStore } from "../../stores/terminalStore";

function isRunnableStatus(status: string | undefined) {
  return status === "detected" || status === "detected_warn";
}

function providerStatusLabel(status: string | undefined) {
  switch (status) {
    case "detected":
      return "Installed";
    case "detected_warn":
      return "Installed (check version)";
    case "version_bad":
      return "Blocked by version";
    case "version_old":
      return "Upgrade required";
    case "checking":
      return "Checking...";
    case "not_found":
      return "Not found";
    default:
      return "Unknown";
  }
}

function approvalModeLabel(mode: "review" | "edit" | "full_auto") {
  switch (mode) {
    case "review":
      return "Review";
    case "edit":
      return "Edit";
    case "full_auto":
      return "Full Auto";
  }
}

function providerAvailabilityMessage(
  agent: NonNullable<
    ReturnType<typeof useAgentStore.getState>["agents"][number]
  >,
) {
  switch (agent.authStatus) {
    case "authenticated":
      return `${agent.name} is installed and signed in.`;
    case "unauthenticated":
      return `${agent.name} is installed, but the provider CLI still needs sign-in.`;
    case "unknown":
      return `${agent.name} is installed. Kartix could not verify provider sign-in.`;
  }
}

function runStatusTone(status: string) {
  switch (status) {
    case "completed":
      return "var(--success)";
    case "failed":
    case "canceled":
      return "var(--error)";
    default:
      return "var(--warning)";
  }
}

function eventTone(event: AgentRunEvent) {
  switch (event.eventType) {
    case "assistant_output":
      return "var(--text-primary)";
    case "stderr":
      return "var(--error)";
    default:
      return "var(--text-secondary)";
  }
}

function mergeTranscriptEvents(
  existing: AgentRunEvent[],
  incoming: AgentRunEvent[],
): AgentRunEvent[] {
  const byId = new Map(existing.map((event) => [event.id, event]));
  for (const event of incoming) {
    byId.set(event.id, event);
  }

  return [...byId.values()].sort((left, right) => left.seq - right.seq);
}

function transcriptEvents(events: AgentRunEvent[]): AgentRunEvent[] {
  return events.filter((event) => event.eventType !== "degradation");
}

function latestDegradationMessage(events: AgentRunEvent[]): string | null {
  for (let index = events.length - 1; index >= 0; index -= 1) {
    const event = events[index];
    if (event.eventType === "degradation") {
      return event.text;
    }
  }
  return null;
}

function buildTranscriptNode(event: AgentRunEvent) {
  const wrapper = document.createElement("div");
  wrapper.className = "relative whitespace-pre-wrap break-words font-mono text-[11px] mb-2";
  wrapper.style.color = eventTone(event);

  const textSpan = document.createElement("span");
  textSpan.textContent = event.text;
  wrapper.appendChild(textSpan);

  const copyBtn = document.createElement("button");
  copyBtn.className = "absolute top-0 right-0 p-0.5 rounded cursor-pointer";
  copyBtn.style.cssText =
    "opacity:0;transition:opacity 150ms;background:transparent;border:none;color:var(--text-secondary);line-height:0;";
  copyBtn.title = "Copy entry";
  copyBtn.innerHTML =
    '<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="13" height="13" rx="2" ry="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>';
  copyBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    navigator.clipboard.writeText(event.text).catch(() => {});
  });

  wrapper.addEventListener("mouseenter", () => {
    copyBtn.style.opacity = "1";
  });
  wrapper.addEventListener("mouseleave", () => {
    copyBtn.style.opacity = "0";
  });

  wrapper.appendChild(copyBtn);
  return wrapper;
}

function buildTranscriptPlaceholder(message: string) {
  const placeholder = document.createElement("div");
  placeholder.dataset.emptyState = "true";
  placeholder.style.color = "var(--text-secondary)";
  placeholder.textContent = message;
  return placeholder;
}

export default function AgentPanel() {
  const agents = useAgentStore((s) => s.agents);
  const selectedAgentId = useAgentStore((s) => s.selectedAgentId);
  const draftPrompt = useAgentStore((s) => s.draftPrompt);
  const approvalMode = useAgentStore((s) => s.approvalMode);
  const activeRunId = useAgentStore((s) => s.activeRunId);
  const runs = useAgentStore((s) => s.runs);
  const selectAgent = useAgentStore((s) => s.selectAgent);
  const setDraftPrompt = useAgentStore((s) => s.setDraftPrompt);
  const setApprovalMode = useAgentStore((s) => s.setApprovalMode);
  const setRuns = useAgentStore((s) => s.setRuns);
  const upsertRun = useAgentStore((s) => s.upsertRun);
  const setActiveRunId = useAgentStore((s) => s.setActiveRunId);

  const activeTabId = useTerminalStore((s) => s.activeTabId);
  const activePaneSessionId = useTerminalStore((s) => s.activePaneSessionId);
  const sessionWorkingDirs = useTerminalStore((s) => s.sessionWorkingDirs);
  const tabs = useTerminalStore((s) => s.tabs);

  const activeTab = tabs.find((tab) => tab.id === activeTabId);
  const activeCwd =
    (activePaneSessionId
      ? sessionWorkingDirs[activePaneSessionId]
      : undefined) ??
    activeTab?.workingDir ??
    "~";
  const requestWorkingDir = activeCwd.startsWith("~") ? null : activeCwd;
  const selectedAgent =
    agents.find((agent) => agent.id === selectedAgentId) ?? null;
  const selectedRun = runs.find((run) => run.runId === activeRunId) ?? null;
  const [panelError, setPanelError] = useState<string | null>(null);
  const [loadingRuns, setLoadingRuns] = useState(false);
  const [runningSubmit, setRunningSubmit] = useState(false);
  const [runsLoadError, setRunsLoadError] = useState<string | null>(null);
  const [transcriptErrors, setTranscriptErrors] = useState<
    Record<string, string>
  >({});
  const [degradationMessages, setDegradationMessages] = useState<
    Record<string, string>
  >({});
  const transcriptViewportRef = useRef<HTMLDivElement | null>(null);
  const activeRunIdRef = useRef<string | null>(activeRunId);
  const loadedRunIdsRef = useRef<Set<string>>(new Set());
  const eventsByRunIdRef = useRef<Record<string, AgentRunEvent[]>>({});
  const eventBufferRef = useRef<AgentRunEvent[]>([]);
  const rafRef = useRef<number | null>(null);
  const tauriRuntime = isTauriRuntime();
  const runDisabled =
    !tauriRuntime ||
    runningSubmit ||
    !selectedAgentId ||
    !isRunnableStatus(selectedAgent?.status) ||
    !draftPrompt.trim();

  let readinessTone: "var(--warning)" | "var(--success)" = "var(--warning)";
  let readinessBackground = "var(--surface-warning)";
  let readinessMessage = "Choose a provider to prepare an operator run.";

  if (!tauriRuntime) {
    readinessMessage =
      "Native operator runs require the Tauri desktop runtime.";
  } else if (!selectedAgentId || !selectedAgent) {
    readinessMessage = "Choose a provider to prepare an operator run.";
  } else if (!isRunnableStatus(selectedAgent.status)) {
    readinessMessage = `${selectedAgent.name} is not runnable until Kartix detects a supported version.`;
  } else if (runningSubmit) {
    readinessTone = "var(--success)";
    readinessBackground = "var(--surface-success)";
    readinessMessage = `Starting ${selectedAgent.name} against ${activeCwd}...`;
  } else if (!draftPrompt.trim()) {
    readinessMessage = `${providerAvailabilityMessage(selectedAgent)} Enter a natural-language task to enable Run.`;
  } else {
    readinessTone = "var(--success)";
    readinessBackground = "var(--surface-success)";
    readinessMessage = `Ready to run ${selectedAgent.name} in ${approvalModeLabel(approvalMode)} mode against ${activeCwd}.`;
  }

  const renderTranscript = useCallback(
    (runId: string | null) => {
      const viewport = transcriptViewportRef.current;
      if (!viewport) return;

      const allEvents = runId ? (eventsByRunIdRef.current[runId] ?? []) : [];
      const events = transcriptEvents(allEvents);
      const transcriptError = runId ? (transcriptErrors[runId] ?? null) : null;
      const waitingForData = runId && allEvents.length === 0;
      viewport.replaceChildren();

      if (transcriptError) {
        viewport.append(
          buildTranscriptPlaceholder(
            `Transcript unavailable: ${transcriptError}`,
          ),
        );
      } else if (waitingForData) {
        viewport.append(
          buildTranscriptPlaceholder("Waiting for transcript data..."),
        );
      } else {
        for (const event of events) {
          viewport.append(buildTranscriptNode(event));
        }
      }

      viewport.scrollTop = viewport.scrollHeight;
    },
    [transcriptErrors],
  );

  const appendTranscriptEvents = useCallback(
    (runId: string, events: AgentRunEvent[]) => {
      const viewport = transcriptViewportRef.current;
      if (!viewport || activeRunIdRef.current !== runId) return;

      const renderableEvents = transcriptEvents(events);
      if (renderableEvents.length === 0) {
        renderTranscript(runId);
        return;
      }

      const placeholder = viewport.querySelector<HTMLElement>(
        "[data-empty-state='true']",
      );
      placeholder?.remove();

      for (const event of renderableEvents) {
        viewport.append(buildTranscriptNode(event));
      }

      viewport.scrollTop = viewport.scrollHeight;
    },
    [renderTranscript],
  );

  // Flush buffered events to React state in one batch per animation frame.
  // This avoids a React commit per event when agents stream rapidly.
  const flushEventBuffer = useCallback(() => {
    rafRef.current = null;
    if (eventBufferRef.current.length === 0) return;
    const batch = eventBufferRef.current;
    eventBufferRef.current = [];
    const grouped = new Map<string, AgentRunEvent[]>();

    for (const event of batch) {
      const existing = eventsByRunIdRef.current[event.runId] ?? [];
      const merged = mergeTranscriptEvents(existing, [event]);
      eventsByRunIdRef.current[event.runId] = merged;
      const degradationMessage = latestDegradationMessage(merged);
      setDegradationMessages((current) => {
        const nextMessage = degradationMessage ?? undefined;
        if (current[event.runId] === nextMessage) {
          return current;
        }
        if (!nextMessage) {
          if (!(event.runId in current)) {
            return current;
          }
          const next = { ...current };
          delete next[event.runId];
          return next;
        }
        return {
          ...current,
          [event.runId]: nextMessage,
        };
      });
      setTranscriptErrors((current) => {
        if (!(event.runId in current)) {
          return current;
        }
        const next = { ...current };
        delete next[event.runId];
        return next;
      });

      const runEvents = grouped.get(event.runId) ?? [];
      runEvents.push(event);
      grouped.set(event.runId, runEvents);
    }

    const activeRun = activeRunIdRef.current;
    if (activeRun) {
      const activeEvents = grouped.get(activeRun);
      if (activeEvents && activeEvents.length > 0) {
        appendTranscriptEvents(activeRun, activeEvents);
      }
    }
  }, [appendTranscriptEvents]);

  const refreshRuns = async () => {
    if (!tauriRuntime) return;
    setLoadingRuns(true);
    try {
      const nextRuns = await listAgentRuns(12);
      setRuns(nextRuns);
      setRunsLoadError(null);
    } catch (error) {
      setRunsLoadError(
        error instanceof Error
          ? error.message
          : "Failed to load operator history.",
      );
    } finally {
      setLoadingRuns(false);
    }
  };

  useEffect(() => {
    void refreshRuns();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tauriRuntime]);

  useEffect(() => {
    activeRunIdRef.current = activeRunId;
  }, [activeRunId]);

  useEffect(() => {
    if (!tauriRuntime) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    listen<AgentRunEvent>("agent-run-event", (event) => {
      if (cancelled) return;
      const payload = event.payload;
      // Buffer events and flush via requestAnimationFrame to avoid
      // per-event React re-renders when agents stream rapidly.
      eventBufferRef.current.push(payload);
      if (!rafRef.current) {
        rafRef.current = requestAnimationFrame(flushEventBuffer);
      }
      if (payload.eventType === "completion") {
        void refreshRuns();
        const isError = payload.text.toLowerCase().includes("failed") || payload.text.toLowerCase().includes("error");
        useTerminalStore.getState().showToast({
          type: isError ? "error" : "success",
          title: isError ? "Agent run failed" : "Agent run completed",
          message: payload.text,
        });
      }
    })
      .then((dispose) => {
        if (cancelled) {
          dispose();
          return;
        }
        unlisten = dispose;
      })
      .catch(() => {
        // Browser preview does not expose Tauri event streams.
      });

    return () => {
      cancelled = true;
      unlisten?.();
      if (rafRef.current) {
        cancelAnimationFrame(rafRef.current);
        rafRef.current = null;
      }
    };
  }, [tauriRuntime, flushEventBuffer]);

  useEffect(() => {
    if (!selectedRun) return;

    if (!tauriRuntime || !activeRunId) {
      renderTranscript(selectedRun.runId);
      return;
    }

    if (loadedRunIdsRef.current.has(activeRunId)) {
      renderTranscript(activeRunId);
      return;
    }

    renderTranscript(activeRunId);
    setTranscriptErrors((current) => {
      if (!(activeRunId in current)) {
        return current;
      }
      const next = { ...current };
      delete next[activeRunId];
      return next;
    });

    let cancelled = false;
    getAgentRunEvents(activeRunId)
      .then((events) => {
        if (cancelled) return;
        const existing = eventsByRunIdRef.current[activeRunId] ?? [];
        const merged = mergeTranscriptEvents(existing, events);
        eventsByRunIdRef.current[activeRunId] = merged;
        loadedRunIdsRef.current.add(activeRunId);
        const degradationMessage = latestDegradationMessage(merged);
        setDegradationMessages((current) => {
          if (!degradationMessage) {
            if (!(activeRunId in current)) {
              return current;
            }
            const next = { ...current };
            delete next[activeRunId];
            return next;
          }
          if (current[activeRunId] === degradationMessage) {
            return current;
          }
          return {
            ...current,
            [activeRunId]: degradationMessage,
          };
        });
        setTranscriptErrors((current) => {
          if (!(activeRunId in current)) {
            return current;
          }
          const next = { ...current };
          delete next[activeRunId];
          return next;
        });
        if (activeRunIdRef.current === activeRunId) {
          renderTranscript(activeRunId);
        }
      })
      .catch((error) => {
        if (cancelled) return;
        setTranscriptErrors((current) => ({
          ...current,
          [activeRunId]:
            error instanceof Error
              ? error.message
              : "Failed to load transcript.",
        }));
      });

    return () => {
      cancelled = true;
    };
  }, [activeRunId, renderTranscript, selectedRun, tauriRuntime]);

  const handleRun = async () => {
    if (
      !selectedAgentId ||
      !selectedAgent ||
      !isRunnableStatus(selectedAgent.status)
    )
      return;
    if (!draftPrompt.trim()) {
      setPanelError("Enter a natural-language task before starting a run.");
      return;
    }

    setRunningSubmit(true);
    setPanelError(null);

    try {
      const run = await startAgentRun({
        providerId: selectedAgentId,
        prompt: draftPrompt,
        sessionId: activePaneSessionId ?? null,
        workingDir: requestWorkingDir,
        approvalMode,
      });
      upsertRun(run);
      setActiveRunId(run.runId);
      setRunsLoadError(null);
      eventsByRunIdRef.current[run.runId] =
        eventsByRunIdRef.current[run.runId] ?? [];
      loadedRunIdsRef.current.add(run.runId);
      setDegradationMessages((current) => {
        if (!(run.runId in current)) {
          return current;
        }
        const next = { ...current };
        delete next[run.runId];
        return next;
      });
      setTranscriptErrors((current) => {
        if (!(run.runId in current)) {
          return current;
        }
        const next = { ...current };
        delete next[run.runId];
        return next;
      });
    } catch (error) {
      setPanelError(
        error instanceof Error ? error.message : "Failed to start agent run.",
      );
    } finally {
      setRunningSubmit(false);
    }
  };

  const selectedRunDegradation = selectedRun
    ? (degradationMessages[selectedRun.runId] ?? null)
    : null;

  const handleStop = async () => {
    if (!activeRunId) return;
    try {
      await cancelAgentRun(activeRunId);
    } catch (error) {
      setPanelError(
        error instanceof Error ? error.message : "Failed to stop agent run.",
      );
    }
  };

  return (
    <div
      className="flex flex-col h-full w-[26rem]"
      style={{
        backgroundColor: "var(--bg-secondary)",
        borderLeft: "1px solid var(--border)",
      }}
    >
      <div
        className="px-3 py-2 text-xs font-semibold uppercase tracking-wider"
        style={{
          color: "var(--text-secondary)",
          borderBottom: "1px solid var(--border)",
        }}
      >
        Operator
      </div>

      <div className="flex-1 overflow-y-auto p-3 space-y-3">
        <div
          className="rounded-md border"
          style={{
            borderColor: "var(--border)",
            backgroundColor: "var(--bg-surface)",
          }}
        >
          <AgentStatus />
        </div>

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
              Run Task
            </div>
            <div className="text-xs" style={{ color: "var(--text-secondary)" }}>
              Kartix keeps the terminal primary and runs the selected provider
              as a sidecar against the active workspace.
            </div>
          </div>

          <label
            htmlFor="operator-provider"
            className="block text-[11px]"
            style={{ color: "var(--text-secondary)" }}
          >
            Provider
          </label>
          <select
            id="operator-provider"
            value={selectedAgentId ?? ""}
            onChange={(event) => selectAgent(event.target.value || null)}
            className="w-full rounded px-2 py-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)]"
            style={{
              backgroundColor: "var(--bg-primary)",
              border: "1px solid var(--border)",
              color: "var(--text-primary)",
            }}
          >
            <option value="">Choose provider</option>
            {agents.map((agent) => (
              <option key={agent.id} value={agent.id}>
                {agent.name} ({providerStatusLabel(agent.status)})
              </option>
            ))}
          </select>

          <div className="grid grid-cols-2 gap-2">
            <div>
              <label
                htmlFor="operator-approval-mode"
                className="block text-[11px] mb-1"
                style={{ color: "var(--text-secondary)" }}
              >
                Run Mode
              </label>
              <select
                id="operator-approval-mode"
                value={approvalMode}
                onChange={(event) =>
                  setApprovalMode(
                    event.target.value as "review" | "edit" | "full_auto",
                  )
                }
                className="w-full rounded px-2 py-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)]"
                style={{
                  backgroundColor: "var(--bg-primary)",
                  border: "1px solid var(--border)",
                  color: "var(--text-primary)",
                }}
              >
                <option value="review">Review</option>
                <option value="edit">Edit</option>
                <option value="full_auto">Full Auto</option>
              </select>
            </div>

            <div>
              <div
                className="text-[11px] mb-1"
                style={{ color: "var(--text-secondary)" }}
              >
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
            htmlFor="operator-draft-prompt"
            className="block text-[11px]"
            style={{ color: "var(--text-secondary)" }}
          >
            Natural-Language Task
          </label>
          <textarea
            id="operator-draft-prompt"
            value={draftPrompt}
            onChange={(event) => setDraftPrompt(event.target.value)}
            rows={6}
            placeholder="Explain the failing command, draft a patch, compare provider output, or ask the agent to operate on the current repo."
            className="w-full rounded px-2 py-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)] resize-y"
            style={{
              backgroundColor: "var(--bg-primary)",
              border: "1px solid var(--border)",
              color: "var(--text-primary)",
            }}
          />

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

          <div
            className="rounded px-2 py-2 text-xs"
            style={{
              backgroundColor: readinessBackground,
              color: readinessTone,
            }}
            aria-live="polite"
          >
            {readinessMessage}
          </div>

          <div className="flex gap-2">
            <button
              onClick={handleRun}
              disabled={runDisabled}
              className="flex-1 rounded px-3 py-2 text-sm font-medium disabled:opacity-50 cursor-pointer"
              style={{
                backgroundColor: "var(--accent)",
                color: "var(--bg-primary)",
              }}
            >
              {runningSubmit ? (
                <span className="flex items-center gap-1.5"><Spinner size={14} /> Starting...</span>
              ) : (
                <span className="flex items-center gap-1.5"><Play size={14} /> Run</span>
              )}
            </button>
            <button
              onClick={handleStop}
              disabled={
                !tauriRuntime ||
                !selectedRun ||
                selectedRun.status !== "running"
              }
              className="rounded px-3 py-2 text-sm disabled:opacity-50 cursor-pointer"
              style={{
                backgroundColor: "transparent",
                border: "1px solid var(--border)",
                color: "var(--text-primary)",
              }}
            >
              <span className="flex items-center gap-1.5"><Square size={14} /> Stop</span>
            </button>
          </div>

          <div
            className="text-[11px]"
            style={{ color: "var(--text-secondary)" }}
          >
            Install and sign-in badges only describe CLI availability. Run still
            requires the desktop runtime, a runnable provider, and a task.
          </div>
          <div
            className="text-[11px]"
            style={{ color: "var(--text-secondary)" }}
          >
            `Review` favors minimal changes, `Edit` allows repo changes, and
            `Full Auto` delegates approvals to the provider CLI.
          </div>
        </div>

        <WorkflowPanel
          agents={agents}
          activeCwd={activeCwd}
          activePaneSessionId={activePaneSessionId}
        />

        <div
          className="rounded-md border p-3 space-y-2"
          style={{
            borderColor: "var(--border)",
            backgroundColor: "var(--bg-surface)",
          }}
        >
          <div className="flex items-center justify-between">
            <div
              className="text-[11px] uppercase tracking-wider"
              style={{ color: "var(--text-secondary)" }}
            >
              Recent Runs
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
            <div
              className="text-xs rounded px-2 py-2"
              style={{
                backgroundColor: "var(--surface-error)",
                color: "var(--error)",
              }}
            >
              Operator history unavailable: {runsLoadError}
            </div>
          )}

          {loadingRuns && runs.length === 0 && !runsLoadError && (
            <div className="space-y-2">
              {[1, 2, 3].map((i) => (
                <div
                  key={i}
                  className="skeleton-pulse rounded px-2 py-3"
                  style={{ backgroundColor: "var(--bg-primary)", border: "1px solid var(--border)" }}
                >
                  <div className="h-3 w-24 rounded" style={{ backgroundColor: "var(--bg-surface)" }} />
                  <div className="h-2 w-40 mt-2 rounded" style={{ backgroundColor: "var(--bg-surface)" }} />
                </div>
              ))}
            </div>
          )}

          {!loadingRuns && runs.length === 0 && !runsLoadError && (
            <div className="text-xs" style={{ color: "var(--text-secondary)" }}>
              No operator runs yet.
            </div>
          )}

          {runs.map((run) => (
            <button
              key={run.runId}
              onClick={() => setActiveRunId(run.runId)}
              className="w-full rounded px-2 py-2 text-left cursor-pointer"
              style={{
                backgroundColor:
                  run.runId === activeRunId
                    ? "var(--bg-active)"
                    : "var(--bg-primary)",
                border: `1px solid ${run.runId === activeRunId ? "var(--accent)" : "var(--border)"}`,
              }}
            >
              <div className="flex items-center justify-between gap-2">
                <span
                  className="text-xs font-medium truncate"
                  style={{ color: "var(--text-primary)" }}
                >
                  {run.providerId}
                </span>
                <span
                  className="text-[11px] uppercase"
                  style={{ color: runStatusTone(run.status) }}
                >
                  {run.status}
                </span>
              </div>
              <div
                className="mt-1 text-[11px] line-clamp-2"
                style={{ color: "var(--text-secondary)" }}
              >
                {run.prompt}
              </div>
              <div
                className="mt-1 text-[11px]"
                style={{ color: "var(--text-secondary)" }}
              >
                {run.cwd}
              </div>
            </button>
          ))}
        </div>

        <div
          className="rounded-md border p-3"
          style={{
            borderColor: "var(--border)",
            backgroundColor: "var(--bg-surface)",
          }}
        >
          <div className="flex items-center justify-between mb-2">
            <div className="flex items-center gap-2">
              <div
                className="text-[11px] uppercase tracking-wider"
                style={{ color: "var(--text-secondary)" }}
              >
                Transcript
              </div>
              {selectedRun && selectedRun.status === "running" && (
                <span
                  className="pulse-dot inline-block w-2 h-2 rounded-full"
                  style={{ backgroundColor: "var(--success)" }}
                  title="Agent is running"
                />
              )}
            </div>
            <div className="flex items-center gap-2">
              {selectedRun && (
                <button
                  className="text-[11px] cursor-pointer flex items-center gap-1"
                  style={{ color: "var(--text-secondary)" }}
                  title="Copy all transcript"
                  onClick={() => {
                    const viewport = transcriptViewportRef.current;
                    if (viewport) {
                      const text = viewport.innerText || viewport.textContent || "";
                      navigator.clipboard.writeText(text).catch(() => {});
                    }
                  }}
                >
                  <Copy size={12} />
                </button>
              )}
              {selectedRun && (
                <div
                  className="text-[11px]"
                  style={{ color: runStatusTone(selectedRun.status) }}
                >
                  {selectedRun.status}
                </div>
              )}
            </div>
          </div>

          {!selectedRun && (
            <div className="text-xs" style={{ color: "var(--text-secondary)" }}>
              Select a run to inspect its transcript.
            </div>
          )}

          {selectedRun && (
            <div className="space-y-2">
              <div
                className="text-[11px]"
                style={{ color: "var(--text-secondary)" }}
              >
                {selectedRun.providerId} · {selectedRun.approvalMode} ·{" "}
                {selectedRun.cwd}
              </div>
              {selectedRunDegradation && (
                <div
                  data-testid="agent-transcript-degradation-banner"
                  className="rounded px-2 py-2 text-xs"
                  style={{
                    backgroundColor: "var(--surface-warning)",
                    border: "1px solid var(--surface-warning-border)",
                    color: "var(--warning)",
                  }}
                >
                  {selectedRunDegradation}
                </div>
              )}
              <div
                data-testid="agent-transcript"
                ref={transcriptViewportRef}
                aria-live="polite"
                className="rounded px-2 py-2 text-[11px] max-h-72 overflow-y-auto"
                style={{
                  backgroundColor: "var(--bg-primary)",
                  border: selectedRun?.status === "running"
                    ? "2px solid var(--accent)"
                    : "1px solid var(--border)",
                }}
              />
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
