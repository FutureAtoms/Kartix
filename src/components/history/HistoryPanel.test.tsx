import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import HistoryPanel from "./HistoryPanel";

const tauriMocks = vi.hoisted(() => ({
  isTauriRuntime: vi.fn(),
  listCommandHistory: vi.fn(),
  searchCommandHistory: vi.fn(),
  exportSessionHistory: vi.fn(),
}));

vi.mock("../../lib/tauri", () => ({
  isTauriRuntime: tauriMocks.isTauriRuntime,
  listCommandHistory: tauriMocks.listCommandHistory,
  searchCommandHistory: tauriMocks.searchCommandHistory,
  exportSessionHistory: tauriMocks.exportSessionHistory,
}));

describe("HistoryPanel", () => {
  beforeEach(() => {
    tauriMocks.isTauriRuntime.mockReset();
    tauriMocks.listCommandHistory.mockReset();
    tauriMocks.searchCommandHistory.mockReset();
    tauriMocks.exportSessionHistory.mockReset();

    tauriMocks.isTauriRuntime.mockReturnValue(true);
    tauriMocks.listCommandHistory.mockResolvedValue([
      {
        id: "cmd-1",
        sessionId: "session-1",
        command: "cargo test",
        exitCode: 0,
        startedAt: "2026-03-11T10:00:00Z",
        endedAt: "2026-03-11T10:00:02Z",
        workingDir: "/tmp/project",
      },
    ]);
    tauriMocks.searchCommandHistory.mockResolvedValue([
      {
        id: "cmd-2",
        sessionId: "session-2",
        command: "git status",
        exitCode: 0,
        startedAt: "2026-03-11T10:05:00Z",
        endedAt: "2026-03-11T10:05:01Z",
        workingDir: "/tmp/other",
      },
    ]);
    tauriMocks.exportSessionHistory.mockResolvedValue({
      format: "json",
      metadata: {
        sessionId: "session-1",
        startedAt: "2026-03-11T10:00:00Z",
        exportedAt: "2026-03-11T10:06:00Z",
        shell: "/bin/zsh",
        workingDir: "/tmp/project",
        commandCount: 1,
      },
      content: '{\n  "sessionId": "session-1"\n}',
    });
  });

  it("loads persisted history for the active session", async () => {
    render(
      <HistoryPanel
        activeSessionId="session-1"
        activeWorkingDir="/tmp/project"
        onClose={() => {}}
      />,
    );

    await waitFor(() => {
      expect(tauriMocks.listCommandHistory).toHaveBeenCalledWith(
        "session-1",
        50,
      );
    });

    expect(await screen.findByText("cargo test")).toBeInTheDocument();
    expect(screen.getByText("Active cwd: /tmp/project")).toBeInTheDocument();
    expect(screen.getByText("cwd: /tmp/project")).toBeInTheDocument();
  });

  it("searches across all sessions when the user broadens scope", async () => {
    render(
      <HistoryPanel
        activeSessionId="session-1"
        activeWorkingDir="/tmp/project"
        onClose={() => {}}
      />,
    );

    await waitFor(() => {
      expect(tauriMocks.listCommandHistory).toHaveBeenCalled();
    });

    fireEvent.change(screen.getByLabelText("History scope"), {
      target: { value: "all_sessions" },
    });
    fireEvent.change(screen.getByLabelText("Search command history"), {
      target: { value: "git" },
    });

    await waitFor(() => {
      expect(tauriMocks.searchCommandHistory).toHaveBeenLastCalledWith(
        "git",
        null,
        50,
      );
    });

    expect(await screen.findByText("git status")).toBeInTheDocument();
  });

  it("generates an export preview for the active session", async () => {
    render(
      <HistoryPanel
        activeSessionId="session-1"
        activeWorkingDir="/tmp/project"
        onClose={() => {}}
      />,
    );

    fireEvent.change(screen.getByLabelText("Session export format"), {
      target: { value: "json" },
    });
    fireEvent.click(
      screen.getByRole("button", { name: "Generate Export Preview" }),
    );

    await waitFor(() => {
      expect(tauriMocks.exportSessionHistory).toHaveBeenCalledWith(
        "session-1",
        "json",
      );
    });

    expect(
      await screen.findByText("Preview for session-1 as json"),
    ).toBeInTheDocument();
    expect(screen.getByText(/"sessionId": "session-1"/)).toBeInTheDocument();
  });

  it("shows the desktop-runtime warning in browser preview mode", () => {
    tauriMocks.isTauriRuntime.mockReturnValue(false);

    render(
      <HistoryPanel
        activeSessionId="session-1"
        activeWorkingDir="/tmp/project"
        onClose={() => {}}
      />,
    );

    expect(
      screen.getByText(
        "The browser preview can render this panel, but persisted history and exports require the Tauri desktop runtime.",
      ),
    ).toBeInTheDocument();
    expect(tauriMocks.listCommandHistory).not.toHaveBeenCalled();
    expect(
      screen.getByRole("button", { name: "Generate Export Preview" }),
    ).toBeDisabled();
  });

  it("routes the back button to the provided close handler", () => {
    const onClose = vi.fn();
    tauriMocks.isTauriRuntime.mockReturnValue(false);

    render(
      <HistoryPanel
        activeSessionId="session-1"
        activeWorkingDir="/tmp/project"
        onClose={onClose}
      />,
    );

    fireEvent.click(screen.getByRole("button", { name: "Back to Sessions" }));

    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
