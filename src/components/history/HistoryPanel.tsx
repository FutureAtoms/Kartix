import { useCallback, useEffect, useState } from "react";
import { Download } from "lucide-react";
import Spinner from "../ui/Spinner";
import {
  exportSessionHistory,
  isTauriRuntime,
  listCommandHistory,
  searchCommandHistory,
  type CommandRecord,
  type SessionExportFormat,
  type SessionExportResult,
} from "../../lib/tauri";

type HistoryScope = "active_session" | "all_sessions";

interface HistoryPanelProps {
  activeSessionId: string | null;
  activeWorkingDir: string;
  onClose: () => void;
}

function commandTone(exitCode: number | null | undefined) {
  if (exitCode === 0) return "var(--success)";
  if (exitCode === null || exitCode === undefined) return "var(--warning)";
  return "var(--error)";
}

function exitLabel(exitCode: number | null | undefined) {
  if (exitCode === null || exitCode === undefined) return "running";
  return `exit ${exitCode}`;
}

function formatTimestamp(value: string) {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) {
    return value;
  }
  return date.toLocaleString();
}

function formatDuration(record: CommandRecord) {
  if (!record.endedAt) return "running";
  const startedAt = new Date(record.startedAt);
  const endedAt = new Date(record.endedAt);
  if (Number.isNaN(startedAt.getTime()) || Number.isNaN(endedAt.getTime())) {
    return "n/a";
  }
  return `${endedAt.getTime() - startedAt.getTime()} ms`;
}

export default function HistoryPanel({
  activeSessionId,
  activeWorkingDir,
  onClose,
}: HistoryPanelProps) {
  const tauriRuntime = isTauriRuntime();
  const [scope, setScope] = useState<HistoryScope>("active_session");
  const [query, setQuery] = useState("");
  const [records, setRecords] = useState<CommandRecord[]>([]);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [exportFormat, setExportFormat] =
    useState<SessionExportFormat>("markdown");
  const [exporting, setExporting] = useState(false);
  const [exportError, setExportError] = useState<string | null>(null);
  const [exportResult, setExportResult] = useState<SessionExportResult | null>(
    null,
  );

  const loadHistory = useCallback(async () => {
    if (!tauriRuntime) return;
    if (scope === "active_session" && !activeSessionId) {
      setRecords([]);
      setLoadError(null);
      return;
    }

    setLoading(true);
    try {
      const nextRecords = query.trim()
        ? await searchCommandHistory(
            query,
            scope === "active_session" ? activeSessionId : null,
            50,
          )
        : await listCommandHistory(
            scope === "active_session" ? activeSessionId : null,
            50,
          );
      setRecords(Array.isArray(nextRecords) ? nextRecords : []);
      setLoadError(null);
    } catch (error) {
      setLoadError(
        error instanceof Error
          ? error.message
          : "Failed to load command history.",
      );
    } finally {
      setLoading(false);
    }
  }, [activeSessionId, query, scope, tauriRuntime]);

  useEffect(() => {
    void loadHistory();
  }, [loadHistory]);

  useEffect(() => {
    setExportError(null);
    setExportResult(null);
  }, [activeSessionId]);

  const handleExport = useCallback(async () => {
    if (!tauriRuntime || !activeSessionId) return;
    setExporting(true);
    setExportError(null);
    try {
      const result = await exportSessionHistory(activeSessionId, exportFormat);
      setExportResult(result);
    } catch (error) {
      setExportError(
        error instanceof Error
          ? error.message
          : "Failed to export session history.",
      );
      setExportResult(null);
    } finally {
      setExporting(false);
    }
  }, [activeSessionId, exportFormat, tauriRuntime]);

  return (
    <div
      className="flex flex-col flex-1 min-h-0 overflow-y-auto"
      style={{ backgroundColor: "var(--bg-primary)" }}
    >
      <div className="mx-auto flex w-full max-w-6xl flex-col gap-4 px-6 py-6">
        <div className="flex items-start justify-between gap-4">
          <div className="space-y-1">
            <div
              className="text-[11px] uppercase tracking-[0.24em]"
              style={{ color: "var(--text-secondary)" }}
            >
              History
            </div>
            <h2
              className="text-xl font-semibold"
              style={{ color: "var(--text-primary)" }}
            >
              Session command history
            </h2>
            <p
              className="max-w-3xl text-sm"
              style={{ color: "var(--text-secondary)" }}
            >
              Search persisted commands, inspect exit codes and working
              directories, and export the current session as Markdown, plain
              text, or JSON.
            </p>
          </div>
          <button
            onClick={onClose}
            aria-label="Back to Sessions"
            className="rounded px-3 py-2 text-xs transition-colors hover:bg-white/10"
            style={{
              backgroundColor: "var(--bg-surface)",
              border: "1px solid var(--border)",
              color: "var(--text-primary)",
            }}
          >
            Back to Sessions
          </button>
        </div>

        {!tauriRuntime && (
          <div
            className="rounded-md px-3 py-3 text-sm"
            style={{
              backgroundColor: "var(--surface-warning)",
              border: "1px solid var(--surface-warning-border)",
              color: "var(--warning)",
            }}
          >
            The browser preview can render this panel, but persisted history and
            exports require the Tauri desktop runtime.
          </div>
        )}

        <section
          className="grid gap-4 rounded-lg border p-4 md:grid-cols-[minmax(0,2fr)_minmax(20rem,1fr)]"
          style={{
            borderColor: "var(--border)",
            backgroundColor: "var(--bg-surface)",
          }}
        >
          <div className="space-y-4 min-w-0">
            <div className="flex flex-wrap items-center gap-3">
              <label
                className="text-[11px]"
                style={{ color: "var(--text-secondary)" }}
              >
                Scope
              </label>
              <select
                aria-label="History scope"
                value={scope}
                onChange={(event) =>
                  setScope(event.target.value as HistoryScope)
                }
                className="rounded px-3 py-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)]"
                style={{
                  backgroundColor: "var(--bg-primary)",
                  border: "1px solid var(--border)",
                  color: "var(--text-primary)",
                }}
              >
                <option value="active_session">Active session</option>
                <option value="all_sessions">All sessions</option>
              </select>
              <div
                className="text-[11px]"
                style={{ color: "var(--text-secondary)" }}
              >
                Active cwd: {activeWorkingDir}
              </div>
            </div>

            <input
              autoFocus
              aria-label="Search command history"
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder="Search commands, paths, or tools"
              className="w-full rounded px-3 py-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)]"
              style={{
                backgroundColor: "var(--bg-primary)",
                border: "1px solid var(--border)",
                color: "var(--text-primary)",
              }}
            />

            {loadError ? (
              <div
                className="rounded px-3 py-3 text-sm"
                style={{
                  backgroundColor: "var(--surface-error)",
                  border: "1px solid var(--surface-error-border)",
                  color: "var(--error)",
                }}
              >
                History unavailable: {loadError}
              </div>
            ) : scope === "active_session" && !activeSessionId ? (
              <div
                className="text-sm"
                style={{ color: "var(--text-secondary)" }}
              >
                No active session is available to scope the history query yet.
              </div>
            ) : loading ? (
              <div
                className="text-sm"
                style={{ color: "var(--text-secondary)" }}
              >
                <span className="flex items-center gap-2"><Spinner size={14} /> Loading command history...</span>
              </div>
            ) : records.length === 0 ? (
              <div
                className="text-sm"
                style={{ color: "var(--text-secondary)" }}
              >
                No persisted commands matched this query.
              </div>
            ) : (
              <div className="space-y-3">
                {records.map((record) => (
                  <div
                    key={record.id}
                    className="rounded-md border p-3"
                    style={{
                      borderColor: "var(--border)",
                      backgroundColor: "var(--bg-primary)",
                    }}
                  >
                    <div className="mb-2 flex flex-wrap items-center gap-2">
                      <span
                        className="rounded px-2 py-0.5 text-[11px]"
                        style={{
                          backgroundColor: "var(--surface-info)",
                          color: "var(--text-primary)",
                        }}
                      >
                        {record.sessionId.slice(0, 8)}
                      </span>
                      <span
                        className="rounded px-2 py-0.5 text-[11px]"
                        style={{
                          backgroundColor: "var(--bg-hover)",
                          color: commandTone(record.exitCode),
                        }}
                      >
                        {exitLabel(record.exitCode)}
                      </span>
                      <span
                        className="text-[11px]"
                        style={{ color: "var(--text-secondary)" }}
                      >
                        {formatTimestamp(record.startedAt)}
                      </span>
                      <span
                        className="text-[11px]"
                        style={{ color: "var(--text-secondary)" }}
                      >
                        {formatDuration(record)}
                      </span>
                    </div>
                    <div
                      className="mb-2 whitespace-pre-wrap break-words rounded px-3 py-2 font-mono text-[12px]"
                      style={{
                        backgroundColor: "var(--bg-surface)",
                        color: "var(--text-primary)",
                      }}
                    >
                      {record.command}
                    </div>
                    <div
                      className="text-[11px]"
                      style={{ color: "var(--text-secondary)" }}
                    >
                      cwd: {record.workingDir}
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>

          <div
            className="flex min-h-0 flex-col gap-3 rounded-md border p-3"
            style={{
              borderColor: "var(--border)",
              backgroundColor: "var(--bg-primary)",
            }}
          >
            <div>
              <div
                className="text-sm font-semibold"
                style={{ color: "var(--text-primary)" }}
              >
                Export current session
              </div>
              <div
                className="text-xs"
                style={{ color: "var(--text-secondary)" }}
              >
                Export uses persisted command history for the active session.
              </div>
            </div>

            <select
              aria-label="Session export format"
              value={exportFormat}
              onChange={(event) =>
                setExportFormat(event.target.value as SessionExportFormat)
              }
              disabled={!tauriRuntime || !activeSessionId || exporting}
              className="rounded px-3 py-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)]"
              style={{
                backgroundColor: "var(--bg-surface)",
                border: "1px solid var(--border)",
                color: "var(--text-primary)",
              }}
            >
              <option value="markdown">Markdown</option>
              <option value="plain_text">Plain text</option>
              <option value="json">JSON</option>
            </select>

            <button
              aria-label="Generate Export Preview"
              onClick={handleExport}
              disabled={!tauriRuntime || !activeSessionId || exporting}
              className="rounded px-4 py-2 text-sm font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-60"
              style={{
                backgroundColor: "var(--accent)",
                color: "var(--bg-primary)",
              }}
            >
              {exporting ? (
                <span className="flex items-center gap-1.5"><Spinner size={14} /> Exporting...</span>
              ) : (
                <span className="flex items-center gap-1.5"><Download size={14} /> Generate Export Preview</span>
              )}
            </button>

            {!activeSessionId && (
              <div
                className="text-sm"
                style={{ color: "var(--text-secondary)" }}
              >
                Open a terminal session to export its persisted history.
              </div>
            )}

            {exportError && (
              <div
                className="rounded px-3 py-3 text-sm"
                style={{
                  backgroundColor: "var(--surface-error)",
                  border: "1px solid var(--surface-error-border)",
                  color: "var(--error)",
                }}
              >
                Export unavailable: {exportError}
              </div>
            )}

            {exportResult ? (
              <div className="min-h-0 flex-1 overflow-hidden">
                <div
                  className="mb-2 text-[11px]"
                  style={{ color: "var(--text-secondary)" }}
                >
                  Preview for {exportResult.metadata.sessionId} as{" "}
                  {exportResult.format}
                </div>
                <pre
                  className="h-full min-h-48 overflow-auto whitespace-pre-wrap break-words rounded px-3 py-3 text-[11px]"
                  style={{
                    backgroundColor: "var(--bg-surface)",
                    border: "1px solid var(--border)",
                    color: "var(--text-primary)",
                  }}
                >
                  {exportResult.content}
                </pre>
              </div>
            ) : (
              <div
                className="text-sm"
                style={{ color: "var(--text-secondary)" }}
              >
                Generate an export preview to inspect the handoff content before
                copying it.
              </div>
            )}
          </div>
        </section>
      </div>
    </div>
  );
}
