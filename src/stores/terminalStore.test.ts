import { beforeEach, describe, expect, it } from "vitest";
import { nextTerminalTitle, useTerminalStore } from "./terminalStore";

function resetTerminalStore() {
  localStorage.clear();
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
}

describe("nextTerminalTitle", () => {
  it("starts at Terminal 1 when there are no numbered terminal titles", () => {
    expect(nextTerminalTitle([])).toBe("Terminal 1");
    expect(nextTerminalTitle([{ title: "Project Shell" }])).toBe("Terminal 1");
  });

  it("uses the highest existing terminal suffix instead of tab count", () => {
    expect(
      nextTerminalTitle([
        { title: "Terminal 1" },
        { title: "Project Shell" },
        { title: "Terminal 3" },
      ])
    ).toBe("Terminal 4");
  });
});

describe("terminalStore", () => {
  beforeEach(() => {
    resetTerminalStore();
  });

  // --- Tab management ---

  it("activates the newest tab and deactivates the previous active tab", () => {
    useTerminalStore.getState().addTab({
      id: "tab-1",
      title: "Terminal 1",
      isActive: true,
      workingDir: "~",
      paneTree: { type: "terminal", sessionId: "tab-1" },
    });
    useTerminalStore.getState().addTab({
      id: "tab-2",
      title: "Terminal 2",
      isActive: true,
      workingDir: "~/code",
      paneTree: { type: "terminal", sessionId: "tab-2" },
    });

    const state = useTerminalStore.getState();

    expect(state.activeTabId).toBe("tab-2");
    expect(state.tabs).toEqual([
      expect.objectContaining({ id: "tab-1", isActive: false }),
      expect.objectContaining({ id: "tab-2", isActive: true }),
    ]);
  });

  it("removes the active tab and promotes the last remaining tab", () => {
    const store = useTerminalStore.getState();

    store.addTab({
      id: "tab-1",
      title: "Terminal 1",
      isActive: true,
      workingDir: "~",
      paneTree: { type: "terminal", sessionId: "tab-1" },
    });
    store.addTab({
      id: "tab-2",
      title: "Terminal 2",
      isActive: true,
      workingDir: "~/code",
      paneTree: { type: "terminal", sessionId: "tab-2" },
    });

    useTerminalStore.getState().removeTab("tab-2");

    const state = useTerminalStore.getState();

    expect(state.activeTabId).toBe("tab-1");
    expect(state.tabs).toEqual([
      expect.objectContaining({ id: "tab-1", isActive: true }),
    ]);
  });

  it("removes the last tab and sets activeTabId to null", () => {
    useTerminalStore.getState().addTab({
      id: "tab-1",
      title: "Terminal 1",
      isActive: true,
      workingDir: "~",
      paneTree: { type: "terminal", sessionId: "tab-1" },
    });

    useTerminalStore.getState().removeTab("tab-1");

    const state = useTerminalStore.getState();
    expect(state.activeTabId).toBeNull();
    expect(state.tabs).toEqual([]);
  });

  it("removes a non-active tab without changing the active tab", () => {
    const store = useTerminalStore.getState();
    store.addTab({
      id: "tab-1",
      title: "Terminal 1",
      isActive: true,
      workingDir: "~",
      paneTree: { type: "terminal", sessionId: "tab-1" },
    });
    store.addTab({
      id: "tab-2",
      title: "Terminal 2",
      isActive: true,
      workingDir: "~/code",
      paneTree: { type: "terminal", sessionId: "tab-2" },
    });

    // tab-2 is now active; remove tab-1
    useTerminalStore.getState().removeTab("tab-1");

    const state = useTerminalStore.getState();
    expect(state.activeTabId).toBe("tab-2");
    expect(state.tabs).toHaveLength(1);
    expect(state.tabs[0].isActive).toBe(true);
  });

  it("removes a nonexistent tab gracefully", () => {
    useTerminalStore.getState().addTab({
      id: "tab-1",
      title: "Terminal 1",
      isActive: true,
      workingDir: "~",
      paneTree: { type: "terminal", sessionId: "tab-1" },
    });

    useTerminalStore.getState().removeTab("nonexistent");

    const state = useTerminalStore.getState();
    expect(state.tabs).toHaveLength(1);
    expect(state.activeTabId).toBe("tab-1");
  });

  // --- Tab switching ---

  it("switches the active tab", () => {
    const store = useTerminalStore.getState();
    store.addTab({ id: "tab-1", title: "T1", isActive: true, workingDir: "~", paneTree: { type: "terminal", sessionId: "tab-1" } });
    store.addTab({ id: "tab-2", title: "T2", isActive: true, workingDir: "~", paneTree: { type: "terminal", sessionId: "tab-2" } });

    useTerminalStore.getState().setActiveTab("tab-1");

    const state = useTerminalStore.getState();
    expect(state.activeTabId).toBe("tab-1");
    expect(state.tabs[0].isActive).toBe(true);
    expect(state.tabs[1].isActive).toBe(false);
  });

  // --- Tab title update ---

  it("updates a tab title", () => {
    useTerminalStore.getState().addTab({
      id: "tab-1",
      title: "Terminal 1",
      isActive: true,
      workingDir: "~",
      paneTree: { type: "terminal", sessionId: "tab-1" },
    });

    useTerminalStore.getState().updateTabTitle("tab-1", "My Project");

    const state = useTerminalStore.getState();
    expect(state.tabs[0].title).toBe("My Project");
  });

  it("does not modify other tabs when updating a title", () => {
    const store = useTerminalStore.getState();
    store.addTab({ id: "tab-1", title: "T1", isActive: true, workingDir: "~", paneTree: { type: "terminal", sessionId: "tab-1" } });
    store.addTab({ id: "tab-2", title: "T2", isActive: true, workingDir: "~", paneTree: { type: "terminal", sessionId: "tab-2" } });

    useTerminalStore.getState().updateTabTitle("tab-1", "Updated");

    const state = useTerminalStore.getState();
    expect(state.tabs[0].title).toBe("Updated");
    expect(state.tabs[1].title).toBe("T2");
  });

  it("tracks per-pane cwd and reflects the active pane in the tab working directory", () => {
    const store = useTerminalStore.getState();
    store.addTab({
      id: "tab-1",
      title: "Terminal 1",
      isActive: true,
      workingDir: "~",
      paneTree: {
        type: "split",
        direction: "horizontal",
        children: [
          { type: "terminal", sessionId: "tab-1" },
          { type: "terminal", sessionId: "pane-2" },
        ],
      },
    });

    useTerminalStore.getState().setSessionWorkingDir("pane-2", "/tmp/project");
    useTerminalStore.getState().setActivePaneSessionId("pane-2");

    const state = useTerminalStore.getState();
    expect(state.tabs[0].workingDir).toBe("/tmp/project");
    expect(state.savedTabs[0].workingDir).toBe("/tmp/project");
    expect(state.sessionWorkingDirs["pane-2"]).toBe("/tmp/project");
  });

  // --- Theme ---

  it("sets theme to light", () => {
    useTerminalStore.getState().setTheme("light");
    expect(useTerminalStore.getState().theme).toBe("light");
  });

  it("sets theme to dark", () => {
    useTerminalStore.getState().setTheme("light");
    useTerminalStore.getState().setTheme("dark");
    expect(useTerminalStore.getState().theme).toBe("dark");
  });

  // --- Font size ---

  it("sets font size", () => {
    useTerminalStore.getState().setFontSize(20);
    expect(useTerminalStore.getState().fontSize).toBe(20);
  });

  // --- Sidebar toggle ---

  it("toggles sidebar open and closed", () => {
    expect(useTerminalStore.getState().sidebarOpen).toBe(false);
    useTerminalStore.getState().toggleSidebar();
    expect(useTerminalStore.getState().sidebarOpen).toBe(true);
    useTerminalStore.getState().toggleSidebar();
    expect(useTerminalStore.getState().sidebarOpen).toBe(false);
  });

  // --- Agent panel toggle ---

  it("toggles agent panel open and closed", () => {
    expect(useTerminalStore.getState().agentPanelOpen).toBe(false);
    useTerminalStore.getState().toggleAgentPanel();
    expect(useTerminalStore.getState().agentPanelOpen).toBe(true);
    useTerminalStore.getState().toggleAgentPanel();
    expect(useTerminalStore.getState().agentPanelOpen).toBe(false);
  });

  it("switches between sessions, settings, and history workspace views", () => {
    expect(useTerminalStore.getState().workspaceView).toBe("sessions");
    useTerminalStore.getState().showSettingsView();
    expect(useTerminalStore.getState().workspaceView).toBe("settings");
    useTerminalStore.getState().showHistoryView();
    expect(useTerminalStore.getState().workspaceView).toBe("history");
    useTerminalStore.getState().showSessionsView();
    expect(useTerminalStore.getState().workspaceView).toBe("sessions");
  });

  // --- Hot-path boundary: store does not hold PTY output ---

  it("does not include pty output fields in store state (hot-path boundary)", () => {
    const state = useTerminalStore.getState();
    // Verify the store only holds UI-level state, not terminal data
    const keys = Object.keys(state);
    // These are the expected keys (state + actions)
    expect(keys).not.toContain("ptyOutput");
    expect(keys).not.toContain("terminalData");
    expect(keys).not.toContain("outputBuffer");
    expect(keys).not.toContain("transcriptStream");
    // The store should contain only UI state keys
    expect(keys).toContain("tabs");
    expect(keys).toContain("activeTabId");
    expect(keys).toContain("theme");
    expect(keys).toContain("fontSize");
    expect(keys).toContain("fontFamily");
    expect(keys).toContain("sidebarOpen");
    expect(keys).toContain("agentPanelOpen");
    expect(keys).toContain("workspaceView");
  });

  // --- Persistence partialize ---

  it("persists preferences and saved tab metadata, not live PTY sessions", () => {
    const store = useTerminalStore.getState();
    store.addTab({ id: "tab-1", title: "T1", isActive: true, workingDir: "~", paneTree: { type: "terminal", sessionId: "tab-1" } });
    store.setTheme("light");
    store.setFontSize(18);

    const stateBeforeReset = useTerminalStore.getState();
    expect(stateBeforeReset.tabs).toHaveLength(1);
    expect(stateBeforeReset.theme).toBe("light");
    expect(stateBeforeReset.savedTabs).toEqual([
      {
        title: "T1",
        workingDir: "~",
        paneTree: { type: "terminal", sessionId: "tab-1" },
        isActive: true,
      },
    ]);
  });

  // --- Shell integration state ---

  it("tracks prompt readiness per session", () => {
    const store = useTerminalStore.getState();
    expect(store.sessionPromptReady).toEqual({});

    store.setSessionPromptReady("session-1", true);
    expect(useTerminalStore.getState().sessionPromptReady["session-1"]).toBe(true);

    store.setSessionPromptReady("session-1", false);
    expect(useTerminalStore.getState().sessionPromptReady["session-1"]).toBe(false);
  });

  it("tracks last exit code per session", () => {
    const store = useTerminalStore.getState();
    expect(store.sessionLastExitCode).toEqual({});

    store.setSessionExitCode("session-1", 0);
    expect(useTerminalStore.getState().sessionLastExitCode["session-1"]).toBe(0);

    store.setSessionExitCode("session-1", 127);
    expect(useTerminalStore.getState().sessionLastExitCode["session-1"]).toBe(127);

    store.setSessionExitCode("session-1", null);
    expect(useTerminalStore.getState().sessionLastExitCode["session-1"]).toBeNull();
  });

  it("tracks prompt and exit code independently across sessions", () => {
    const store = useTerminalStore.getState();

    store.setSessionPromptReady("session-1", true);
    store.setSessionPromptReady("session-2", false);
    store.setSessionExitCode("session-1", 0);
    store.setSessionExitCode("session-2", 1);

    const state = useTerminalStore.getState();
    expect(state.sessionPromptReady["session-1"]).toBe(true);
    expect(state.sessionPromptReady["session-2"]).toBe(false);
    expect(state.sessionLastExitCode["session-1"]).toBe(0);
    expect(state.sessionLastExitCode["session-2"]).toBe(1);
  });
});
