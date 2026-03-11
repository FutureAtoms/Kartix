import { act, render, waitFor } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import TerminalPane from "./TerminalPane";
import {
  captureTerminalScrollback,
  clearTerminalScrollbackRegistry,
  stageRecoveredScrollback,
} from "../../lib/terminalScrollback";
import { useTerminalStore } from "../../stores/terminalStore";

const invokeMock = vi.fn();
const listenMock = vi.fn();
const terminalWriteMock = vi.fn();
const eventHandlers = new Map<string, (event: { payload: unknown }) => void>();
let mockNormalBufferLines: string[] = [];
let mockActiveBufferLines: string[] = [];

globalThis.ResizeObserver = class ResizeObserver {
  observe = vi.fn();
  unobserve = vi.fn();
  disconnect = vi.fn();
};

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: (...args: unknown[]) => listenMock(...args),
}));

vi.mock("@xterm/xterm", () => ({
  Terminal: class MockTerminal {
    cols = 80;
    rows = 24;
    buffer = {
      normal: {
        get length() {
          return mockNormalBufferLines.length;
        },
        getLine(index: number) {
          const line = mockNormalBufferLines[index];
          if (line === undefined) return undefined;
          return {
            translateToString: () => line,
          };
        },
      },
      active: {
        get length() {
          return mockActiveBufferLines.length;
        },
        getLine(index: number) {
          const line = mockActiveBufferLines[index];
          if (line === undefined) return undefined;
          return {
            translateToString: () => line,
          };
        },
      },
    };
    open = vi.fn();
    dispose = vi.fn();
    write = terminalWriteMock;
    onData = vi.fn(() => ({ dispose: vi.fn() }));
    loadAddon = vi.fn();
  },
}));

vi.mock("@xterm/addon-fit", () => ({
  FitAddon: class MockFitAddon {
    fit = vi.fn();
  },
}));

vi.mock("@xterm/addon-webgl", () => ({
  WebglAddon: class MockWebglAddon {
    dispose = vi.fn();
    onContextLoss = vi.fn();
  },
}));

vi.mock("@xterm/addon-search", () => ({
  SearchAddon: class MockSearchAddon {},
}));

function resetStore() {
  localStorage.clear();
  useTerminalStore.setState({
    tabs: [
      {
        id: "tab-1",
        title: "Terminal 1",
        isActive: true,
        workingDir: "~",
        paneTree: { type: "terminal", sessionId: "pane-1" },
      },
    ],
    activeTabId: "tab-1",
    activePaneSessionId: "pane-1",
    theme: "dark",
    fontSize: 14,
    fontFamily: "'JetBrains Mono', 'Fira Code', 'Cascadia Code', monospace",
    sidebarOpen: false,
    agentPanelOpen: false,
    workspaceView: "sessions",
    savedTabs: [],
    sessionWorkingDirs: {},
    sessionPromptReady: {},
    sessionLastExitCode: {},
  });
}

describe("TerminalPane", () => {
  beforeEach(() => {
    resetStore();
    mockNormalBufferLines = ["", "prompt", "result", ""];
    mockActiveBufferLines = ["", "alternate screen", ""];
    clearTerminalScrollbackRegistry();
    invokeMock.mockReset();
    listenMock.mockReset();
    listenMock.mockImplementation(
      (eventName: string, callback: (event: { payload: unknown }) => void) => {
        eventHandlers.set(eventName, callback);
        return Promise.resolve(() => {
          eventHandlers.delete(eventName);
        });
      }
    );
    terminalWriteMock.mockReset();
    eventHandlers.clear();
  });

  it("consumes shell integration events and writes PTY output directly to xterm", async () => {
    render(<TerminalPane sessionId="pane-1" />);

    await waitFor(() => {
      expect(listenMock).toHaveBeenCalledWith("pty-output-pane-1", expect.any(Function));
      expect(listenMock).toHaveBeenCalledWith("shell-cwd-change-pane-1", expect.any(Function));
      expect(listenMock).toHaveBeenCalledWith("shell-prompt-pane-1", expect.any(Function));
      expect(listenMock).toHaveBeenCalledWith("shell-command-start-pane-1", expect.any(Function));
      expect(listenMock).toHaveBeenCalledWith("shell-command-end-pane-1", expect.any(Function));
    });

    await act(async () => {
      useTerminalStore.getState().setSessionPromptReady("pane-1", true);
      eventHandlers.get("pty-output-pane-1")?.({
        payload: {
          session_id: "pane-1",
          data: btoa("hello from rust"),
        },
      });
      eventHandlers.get("shell-cwd-change-pane-1")?.({
        payload: {
          session_id: "pane-1",
          cwd: "/tmp/project",
        },
      });
      eventHandlers.get("shell-command-start-pane-1")?.({
        payload: {
          session_id: "pane-1",
        },
      });
      eventHandlers.get("shell-command-end-pane-1")?.({
        payload: {
          session_id: "pane-1",
          exit_code: 17,
        },
      });
      eventHandlers.get("shell-prompt-pane-1")?.({
        payload: {
          session_id: "pane-1",
        },
      });
    });

    expect(terminalWriteMock).toHaveBeenCalledTimes(1);
    expect(useTerminalStore.getState().sessionWorkingDirs["pane-1"]).toBe("/tmp/project");
    expect(useTerminalStore.getState().sessionPromptReady["pane-1"]).toBe(true);
    expect(useTerminalStore.getState().sessionLastExitCode["pane-1"]).toBe(17);
  });

  it("replays recovered scrollback into the restored terminal session", async () => {
    stageRecoveredScrollback({ "pane-1": "line 1\nline 2" });

    render(<TerminalPane sessionId="pane-1" />);

    await waitFor(() => {
      expect(terminalWriteMock).toHaveBeenCalledWith("line 1\r\nline 2\r\n");
    });

    expect(captureTerminalScrollback(["pane-1"])).toEqual({
      "pane-1": "prompt\nresult",
    });
  });
});
