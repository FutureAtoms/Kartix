import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, waitFor } from "@testing-library/react";
import App from "./App";
import {
  captureTerminalScrollback,
  clearTerminalScrollbackRegistry,
} from "./lib/terminalScrollback";
import { useAgentStore } from "./stores/agentStore";
import { useTerminalStore } from "./stores/terminalStore";

const createPtyMock = vi.fn();
const closePtyMock = vi.fn();
const detectAgentsMock = vi.fn();
const getGeneralConfigMock = vi.fn();
const getTabSessionsMock = vi.fn();
const getAgentSettingsMock = vi.fn();
const saveCrashStateMock = vi.fn();
const takeRecoveredCrashStateMock = vi.fn();
const isTauriRuntimeMock = vi.fn(() => true);
const consoleErrorMock = vi.spyOn(console, "error").mockImplementation(() => {});
const consoleWarnMock = vi.spyOn(console, "warn").mockImplementation(() => {});

vi.mock("./components/layout/Workspace", () => ({
  default: () => <div data-testid="workspace-shell" />,
}));

vi.mock("./lib/tauri", () => ({
  closePty: (...args: unknown[]) => closePtyMock(...args),
  createPty: (...args: unknown[]) => createPtyMock(...args),
  detectAgents: (...args: unknown[]) => detectAgentsMock(...args),
  getGeneralConfig: (...args: unknown[]) => getGeneralConfigMock(...args),
  getTabSessions: (...args: unknown[]) => getTabSessionsMock(...args),
  getAgentSettings: (...args: unknown[]) => getAgentSettingsMock(...args),
  saveCrashState: (...args: unknown[]) => saveCrashStateMock(...args),
  takeRecoveredCrashState: (...args: unknown[]) => takeRecoveredCrashStateMock(...args),
  isTauriRuntime: () => isTauriRuntimeMock(),
}));

describe("App crash recovery", () => {
  beforeEach(() => {
    localStorage.clear();
    window.__TAURI_INTERNALS__ = {};

    createPtyMock.mockReset();
    closePtyMock.mockReset();
    detectAgentsMock.mockReset();
    getGeneralConfigMock.mockReset();
    getTabSessionsMock.mockReset();
    getAgentSettingsMock.mockReset();
    saveCrashStateMock.mockReset();
    takeRecoveredCrashStateMock.mockReset();
    isTauriRuntimeMock.mockReturnValue(true);
    consoleErrorMock.mockClear();
    consoleWarnMock.mockClear();
    clearTerminalScrollbackRegistry();
    getGeneralConfigMock.mockResolvedValue({
      default_shell: null,
      scrollback_lines: 10000,
      cursor_style: "block",
      font_family: "'JetBrains Mono', 'Fira Code', 'Cascadia Code', monospace",
      font_size: 14,
      theme: "dark",
      window_decorations: true,
    });

    useTerminalStore.setState({
      tabs: [],
      activeTabId: null,
      activePaneSessionId: null,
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

    useAgentStore.setState({
      agents: [],
      selectedAgentId: null,
      draftPrompt: "",
      approvalMode: "edit",
      activeRunId: null,
      runs: [],
    });
  });

  it("falls back to a fresh terminal when recovered workspace recreation fails", async () => {
    createPtyMock
      .mockResolvedValueOnce("partial-left")
      .mockRejectedValueOnce(new Error("restore pty failed"))
      .mockResolvedValueOnce("fresh-session");
    closePtyMock.mockResolvedValue(undefined);
    getTabSessionsMock.mockResolvedValue(["partial-left"]);
    takeRecoveredCrashStateMock.mockResolvedValue({
      tabLayouts: [
        {
          tabId: "tab-1",
          title: "Terminal 1",
          position: 0,
          splitLayout:
            "{\"type\":\"split\",\"direction\":\"horizontal\",\"children\":[{\"type\":\"terminal\",\"sessionId\":\"old-left\"},{\"type\":\"terminal\",\"sessionId\":\"old-right\"}]}",
          isActive: true,
        },
      ],
      workingDirs: {
        "old-left": "/tmp/root",
        "old-right": "/tmp/right",
      },
      activePaneSessionId: "old-right",
      scrollbackBySession: {},
      timestamp: "2026-03-10T10:00:00Z",
    });
    getAgentSettingsMock.mockResolvedValue({
      cliPaths: {},
      defaultProvider: "codex_cli",
      defaultApprovalMode: "review",
    });
    detectAgentsMock.mockResolvedValue([]);

    render(<App />);

    await waitFor(() => {
      const state = useTerminalStore.getState();
      expect(state.tabs).toEqual([
        {
          id: "fresh-session",
          title: "Terminal 1",
          workingDir: "~",
          paneTree: { type: "terminal", sessionId: "fresh-session" },
          isActive: true,
        },
      ]);
      expect(state.activePaneSessionId).toBe("fresh-session");
      expect(state.sessionWorkingDirs).toEqual({ "fresh-session": "~" });
    });

    expect(getTabSessionsMock).toHaveBeenCalledTimes(1);
    expect(closePtyMock).toHaveBeenCalledWith("partial-left");
  });

  it("restores a recovered split workspace through the production app path", async () => {
    createPtyMock
      .mockResolvedValueOnce("restored-left")
      .mockResolvedValueOnce("restored-right");
    takeRecoveredCrashStateMock.mockResolvedValue({
      tabLayouts: [
        {
          tabId: "tab-1",
          title: "Terminal 1",
          position: 0,
          splitLayout:
            "{\"type\":\"split\",\"direction\":\"horizontal\",\"children\":[{\"type\":\"terminal\",\"sessionId\":\"old-left\"},{\"type\":\"terminal\",\"sessionId\":\"old-right\"}]}",
          isActive: true,
        },
      ],
      workingDirs: {
        "old-left": "/tmp/root",
        "old-right": "/tmp/right",
      },
      activePaneSessionId: "old-right",
      scrollbackBySession: {
        "old-left": "$ pwd\n/tmp/root",
        "old-right": "$ ls\nREADME.md",
      },
      timestamp: "2026-03-10T10:00:00Z",
    });
    getAgentSettingsMock.mockResolvedValue({
      cliPaths: {},
      defaultProvider: "codex_cli",
      defaultApprovalMode: "review",
    });
    detectAgentsMock.mockResolvedValue([
      {
        id: "codex_cli",
        name: "Codex CLI",
        status: "detected",
        authStatus: "authenticated",
        version: "0.1.0",
      },
    ]);

    render(<App />);

    await waitFor(() => {
      const state = useTerminalStore.getState();
      expect(state.tabs).toHaveLength(1);
      expect(state.tabs[0].paneTree).toEqual({
        type: "split",
        direction: "horizontal",
        children: [
          { type: "terminal", sessionId: "restored-left" },
          { type: "terminal", sessionId: "restored-right" },
        ],
      });
      expect(state.sessionWorkingDirs).toEqual({
        "restored-left": "/tmp/root",
        "restored-right": "/tmp/right",
      });
      expect(state.activePaneSessionId).toBe("restored-right");
      expect(state.tabs[0].workingDir).toBe("/tmp/right");
    });

    expect(useAgentStore.getState().approvalMode).toBe("review");
    expect(useAgentStore.getState().selectedAgentId).toBe("codex_cli");
    expect(captureTerminalScrollback(["restored-left", "restored-right"])).toEqual({
      "restored-left": "$ pwd\n/tmp/root",
      "restored-right": "$ ls\nREADME.md",
    });

    await waitFor(() => {
      expect(saveCrashStateMock).toHaveBeenCalledWith({
        tabLayouts: [
          {
            tabId: "restored-left",
            title: "Terminal 1",
            position: 0,
            splitLayout:
              "{\"type\":\"split\",\"direction\":\"horizontal\",\"children\":[{\"type\":\"terminal\",\"sessionId\":\"restored-left\"},{\"type\":\"terminal\",\"sessionId\":\"restored-right\"}]}",
            isActive: true,
          },
        ],
        workingDirs: {
          "restored-left": "/tmp/root",
          "restored-right": "/tmp/right",
        },
        activePaneSessionId: "restored-right",
        scrollbackBySession: {
          "restored-left": "$ pwd\n/tmp/root",
          "restored-right": "$ ls\nREADME.md",
        },
        timestamp: expect.any(String),
      });
    });
  });
});
