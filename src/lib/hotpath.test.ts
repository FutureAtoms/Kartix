/**
 * Hot-path boundary verification tests.
 *
 * Architecture constraint (ARCHITECTURE.md, "Hot-Path State Boundary"):
 *   - React/Zustand must NOT own high-frequency terminal output, transcript
 *     streams, or agent stream data.
 *   - PTY output flows Rust -> Tauri event -> xterm.write() directly.
 *   - Zustand stores only UI-level state: layout, theme, settings, panel visibility.
 *
 * These tests verify the boundary at the store level, ensuring no PTY data
 * or terminal output fields exist in Zustand state.
 */

import { describe, expect, it, beforeEach } from "vitest";
import { useTerminalStore } from "../stores/terminalStore";
import { useAgentStore } from "../stores/agentStore";

describe("Hot-path boundary: terminal store", () => {
  beforeEach(() => {
    localStorage.clear();
    useTerminalStore.setState({
      tabs: [],
      activeTabId: null,
      activePaneSessionId: null,
      theme: "dark",
      fontSize: 14,
      fontFamily: "'JetBrains Mono', 'Fira Code', 'Cascadia Code', monospace",
      scrollbackLines: 10000,
      cursorStyle: "block",
      sidebarOpen: false,
      agentPanelOpen: false,
      workspaceView: "sessions",
      savedTabs: [],
      sessionWorkingDirs: {},
      sessionPromptReady: {},
      sessionLastExitCode: {},
      toasts: [],
    });
  });

  it("terminal store contains only UI-level state keys", () => {
    const state = useTerminalStore.getState();
    const stateKeys = Object.keys(state).filter(
      (k) => typeof state[k as keyof typeof state] !== "function"
    );

    // Allowed UI-state keys
    const allowedKeys = [
      "tabs",
      "activeTabId",
      "activePaneSessionId",
      "theme",
      "fontSize",
      "fontFamily",
      "scrollbackLines",
      "cursorStyle",
      "sidebarOpen",
      "agentPanelOpen",
      "workspaceView",
      "savedTabs",
      "sessionWorkingDirs",
      "sessionPromptReady",
      "sessionLastExitCode",
      "toasts",
    ];

    for (const key of stateKeys) {
      expect(allowedKeys).toContain(key);
    }
  });

  it("terminal store does not contain any output/data buffer fields", () => {
    const state = useTerminalStore.getState();
    const keys = Object.keys(state);

    // These field names would violate the hot-path boundary.
    // Note: "scrollbackLines" is a UI config integer (not a data buffer)
    // and is explicitly allowed above, so the pattern checks exclude it.
    const forbiddenPatterns = [
      "output",
      "buffer",
      "stream",
      "transcript",
      "ptyData",
      "terminalContent",
      "scrollbackBuffer",
      "rawData",
    ];

    for (const pattern of forbiddenPatterns) {
      const violations = keys.filter((k) =>
        k.toLowerCase().includes(pattern.toLowerCase())
      );
      expect(violations).toEqual([]);
    }
  });

  it("tab state contains only structural metadata, not content", () => {
    useTerminalStore.getState().addTab({
      id: "test-tab",
      title: "Test",
      isActive: true,
      workingDir: "~",
      paneTree: { type: "terminal", sessionId: "test-tab" },
    });

    const tab = useTerminalStore.getState().tabs[0];
    const tabKeys = Object.keys(tab);

    // Tab should only have structural fields
    expect(tabKeys).toContain("id");
    expect(tabKeys).toContain("title");
    expect(tabKeys).toContain("isActive");
    expect(tabKeys).toContain("workingDir");
    expect(tabKeys).toContain("paneTree");

    // Tab must NOT have terminal content fields
    expect(tabKeys).not.toContain("output");
    expect(tabKeys).not.toContain("content");
    expect(tabKeys).not.toContain("buffer");
  });
});

describe("Hot-path boundary: agent store", () => {
  beforeEach(() => {
    useAgentStore.setState({
      agents: [],
      selectedAgentId: null,
    });
  });

  it("agent store does not contain stream data fields", () => {
    const state = useAgentStore.getState();
    const keys = Object.keys(state);

    const forbiddenPatterns = [
      "output",
      "stream",
      "buffer",
      "response",
      "content",
    ];

    for (const pattern of forbiddenPatterns) {
      const violations = keys.filter((k) =>
        k.toLowerCase().includes(pattern.toLowerCase())
      );
      expect(violations).toEqual([]);
    }
  });

  it("agent info contains only status metadata, not streaming data", () => {
    useAgentStore.getState().setAgents([
      {
        id: "claude_code_cli",
        name: "Claude Code",
        status: "detected",
        authStatus: "authenticated",
        version: "1.0.0",
      },
    ]);

    const agent = useAgentStore.getState().agents[0];
    const agentKeys = Object.keys(agent);

    expect(agentKeys).toContain("id");
    expect(agentKeys).toContain("name");
    expect(agentKeys).toContain("status");
    expect(agentKeys).toContain("authStatus");

    // Must NOT contain streaming data
    expect(agentKeys).not.toContain("output");
    expect(agentKeys).not.toContain("streamData");
    expect(agentKeys).not.toContain("response");
  });
});
