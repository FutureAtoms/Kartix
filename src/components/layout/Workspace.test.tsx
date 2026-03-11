import { describe, expect, it, vi, beforeEach, afterEach } from "vitest";
import { render, screen, act, fireEvent, waitFor } from "@testing-library/react";
import Workspace from "./Workspace";
import {
  captureTerminalScrollback,
  clearTerminalScrollbackRegistry,
} from "../../lib/terminalScrollback";
import { useTerminalStore } from "../../stores/terminalStore";

const capturedSearchBarProps = vi.hoisted(() => ({
  searchAddon: null as unknown,
}));
const searchAddonInstances = vi.hoisted(
  () =>
    [] as Array<{
      findNext: ReturnType<typeof vi.fn>;
      findPrevious: ReturnType<typeof vi.fn>;
    }>,
);

// Polyfill ResizeObserver for jsdom
globalThis.ResizeObserver = class ResizeObserver {
  observe = vi.fn();
  unobserve = vi.fn();
  disconnect = vi.fn();
};

// Mock getBoundingClientRect so the sidebar width-guard (< 700) doesn't block toggles
const origGetBCR = HTMLElement.prototype.getBoundingClientRect;
HTMLElement.prototype.getBoundingClientRect = function () {
  const rect = origGetBCR.call(this);
  return { ...rect, width: 1200, right: 1200 };
};

// Track listen callbacks for simulating Tauri events
let menuEventCallback: ((event: { payload: string }) => void) | null = null;

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(
    (eventName: string, callback: (event: { payload: string }) => void) => {
      if (eventName === "menu-action") {
        menuEventCallback = callback;
      }
      return Promise.resolve(() => {
        menuEventCallback = null;
      });
    },
  ),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue("mock-session-id"),
}));

// Mock xterm to avoid DOM complexity — must use class syntax for `new Terminal()`
vi.mock("@xterm/xterm", () => {
  return {
    Terminal: class MockTerminal {
      options = {};
      buffer = {
        normal: {
          length: 1,
          getLine: () => ({
            translateToString: () => "persisted line",
          }),
        },
      };
      open = vi.fn();
      dispose = vi.fn();
      write = vi.fn();
      onData = vi.fn(() => ({ dispose: vi.fn() }));
      onResize = vi.fn(() => ({ dispose: vi.fn() }));
      loadAddon = vi.fn();
    },
  };
});

vi.mock("@xterm/addon-fit", () => {
  return {
    FitAddon: class MockFitAddon {
      fit = vi.fn();
      dispose = vi.fn();
    },
  };
});

vi.mock("@xterm/addon-webgl", () => {
  return {
    WebglAddon: class MockWebglAddon {
      dispose = vi.fn();
    },
  };
});

vi.mock("@xterm/addon-search", () => {
  return {
    SearchAddon: class MockSearchAddon {
      findNext = vi.fn();
      findPrevious = vi.fn();
      dispose = vi.fn();

      constructor() {
        searchAddonInstances.push(this);
      }
    },
  };
});

vi.mock("../terminal/SearchBar", () => ({
  default: vi.fn(({ searchAddon }: { searchAddon: unknown }) => {
    capturedSearchBarProps.searchAddon = searchAddon;
    return <div data-testid="search-bar" />;
  }),
}));

vi.mock("../settings/SettingsPanel", () => ({
  default: vi.fn(({ onClose }: { onClose: () => void }) => (
    <button data-testid="settings-panel" onClick={onClose}>
      Settings Panel
    </button>
  )),
}));

vi.mock("../history/HistoryPanel", () => ({
  default: vi.fn(
    ({
      activeSessionId,
      activeWorkingDir,
      onClose,
    }: {
      activeSessionId: string | null;
      activeWorkingDir: string;
      onClose: () => void;
    }) => (
      <div
        data-testid="history-panel"
        data-session-id={activeSessionId ?? ""}
        data-working-dir={activeWorkingDir}
        onClick={onClose}
      >
        History Panel
      </div>
    ),
  ),
}));

vi.mock("../agents/AgentPanel", () => ({
  default: vi.fn(() => <div data-testid="agent-panel" />),
}));

function resetStore() {
  localStorage.clear();
  delete window.__TAURI_INTERNALS__;
  delete window.__TAURI__;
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
}

function addTestTabs(count: number) {
  const store = useTerminalStore.getState();
  for (let i = 1; i <= count; i++) {
    store.addTab({
      id: `tab-${i}`,
      title: `Terminal ${i}`,
      isActive: true,
      workingDir: "~",
      paneTree: { type: "terminal", sessionId: `tab-${i}` },
    });
  }
}

describe("Workspace menu event handling", () => {
  let now = 1_000;

  beforeEach(async () => {
    resetStore();
    menuEventCallback = null;
    capturedSearchBarProps.searchAddon = null;
    searchAddonInstances.length = 0;
    now = 1_000;
    clearTerminalScrollbackRegistry();
    const { invoke } = await import("@tauri-apps/api/core");
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockResolvedValue("mock-session-id");
    vi.spyOn(Date, "now").mockImplementation(() => now);
  });

  afterEach(() => {
    vi.restoreAllMocks();
  });

  it("registers a listener for menu-action events", async () => {
    const { listen } = await import("@tauri-apps/api/event");
    render(<Workspace />);

    expect(listen).toHaveBeenCalledWith("menu-action", expect.any(Function));
  });

  it("handles close-tab menu event by removing the active tab", async () => {
    addTestTabs(2);
    render(<Workspace />);

    // Wait for the listen callback to be registered
    await act(async () => {
      await new Promise((r) => setTimeout(r, 10));
    });

    expect(useTerminalStore.getState().tabs).toHaveLength(2);

    // Simulate native menu Cmd+W → close-tab event
    act(() => {
      menuEventCallback?.({ payload: "close-tab" });
    });

    await waitFor(() => {
      expect(useTerminalStore.getState().tabs).toHaveLength(1);
    });
  });

  it("keeps the active tab when backend close fails", async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    vi.mocked(invoke).mockImplementation((command: string) => {
      if (command === "close_pty") {
        return Promise.reject({
          code: "session_close_failed",
          message: "close failed",
        });
      }
      return Promise.resolve("mock-session-id");
    });
    addTestTabs(1);
    render(<Workspace />);

    await act(async () => {
      await new Promise((r) => setTimeout(r, 10));
    });

    act(() => {
      menuEventCallback?.({ payload: "close-tab" });
    });

    expect(useTerminalStore.getState().tabs).toHaveLength(1);
    await waitFor(() => {
      expect(screen.getByText("Couldn't close Terminal 1")).toBeInTheDocument();
    });
    expect(screen.getByText("close failed")).toBeInTheDocument();
  });

  it("treats close-tab as closing the whole split tab", async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    useTerminalStore.getState().addTab({
      id: "split-tab",
      title: "Terminal 1",
      isActive: true,
      workingDir: "~",
      paneTree: {
        type: "split",
        direction: "horizontal",
        children: [
          { type: "terminal", sessionId: "pane-1" },
          { type: "terminal", sessionId: "pane-2" },
        ],
      },
    });
    useTerminalStore.getState().setActivePaneSessionId("pane-2");
    render(<Workspace />);

    await act(async () => {
      await new Promise((r) => setTimeout(r, 10));
    });

    act(() => {
      menuEventCallback?.({ payload: "close-tab" });
    });

    await waitFor(() => {
      expect(useTerminalStore.getState().tabs).toHaveLength(0);
    });
    expect(vi.mocked(invoke)).toHaveBeenCalledWith("close_pty", {
      sessionId: "pane-1",
    });
    expect(vi.mocked(invoke)).toHaveBeenCalledWith("close_pty", {
      sessionId: "pane-2",
    });
  });

  it("handles tab-N menu event by switching to the Nth tab", async () => {
    addTestTabs(3);
    render(<Workspace />);

    await act(async () => {
      await new Promise((r) => setTimeout(r, 10));
    });

    expect(useTerminalStore.getState().activeTabId).toBe("tab-3");

    act(() => {
      menuEventCallback?.({ payload: "tab-1" });
    });

    expect(useTerminalStore.getState().activeTabId).toBe("tab-1");
  });

  it("routes find to the active split-pane search addon", async () => {
    useTerminalStore.getState().addTab({
      id: "pane-1",
      title: "Terminal 1",
      isActive: true,
      workingDir: "~",
      paneTree: {
        type: "split",
        direction: "horizontal",
        children: [
          { type: "terminal", sessionId: "pane-1" },
          { type: "terminal", sessionId: "pane-2" },
        ],
      },
    });
    useTerminalStore.getState().setActivePaneSessionId("pane-2");

    render(<Workspace />);

    await act(async () => {
      await new Promise((r) => setTimeout(r, 10));
    });

    act(() => {
      menuEventCallback?.({ payload: "find" });
    });

    expect(screen.getByTestId("search-bar")).toBeInTheDocument();
    expect(capturedSearchBarProps.searchAddon).not.toBeNull();
    expect(searchAddonInstances).toHaveLength(2);
    expect(capturedSearchBarProps.searchAddon).toBe(searchAddonInstances[1]);

    act(() => {
      useTerminalStore.getState().setActivePaneSessionId("pane-1");
    });

    expect(capturedSearchBarProps.searchAddon).toBe(searchAddonInstances[0]);
  });

  it("toggles the sidebar from the keyboard fallback", () => {
    render(<Workspace />);

    expect(useTerminalStore.getState().sidebarOpen).toBe(false);

    fireEvent.keyDown(window, { key: "b", metaKey: true });

    expect(useTerminalStore.getState().sidebarOpen).toBe(true);
  });

  it("exposes stable accessibility labels for native automation controls", () => {
    render(<Workspace />);

    expect(
      screen.getByRole("button", { name: "Toggle sidebar" }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("button", { name: "Toggle operator panel" }),
    ).toBeInTheDocument();
  });

  it("routes the sidebar settings button to a real settings surface", () => {
    useTerminalStore.setState({ sidebarOpen: true, workspaceView: "sessions" });
    render(<Workspace />);

    fireEvent.click(screen.getByText("Settings"));

    expect(useTerminalStore.getState().workspaceView).toBe("settings");
    expect(screen.getByTestId("settings-panel")).toBeInTheDocument();

    fireEvent.click(screen.getByTestId("settings-panel"));

    expect(useTerminalStore.getState().workspaceView).toBe("sessions");
  });

  it("routes the sidebar history button to a real history surface", () => {
    useTerminalStore.setState({ sidebarOpen: true, workspaceView: "sessions" });
    useTerminalStore.getState().addTab({
      id: "tab-1",
      title: "Terminal 1",
      isActive: true,
      workingDir: "/tmp/project",
      paneTree: { type: "terminal", sessionId: "pane-1" },
    });
    useTerminalStore.getState().setActivePaneSessionId("pane-1");

    render(<Workspace />);

    fireEvent.click(screen.getByText("History"));

    expect(useTerminalStore.getState().workspaceView).toBe("history");
    expect(screen.getByTestId("history-panel")).toBeInTheDocument();
    expect(screen.getByTestId("history-panel")).toHaveAttribute(
      "data-session-id",
      "pane-1",
    );
    expect(screen.getByTestId("history-panel")).toHaveAttribute(
      "data-working-dir",
      "/tmp/project",
    );
  });

  it("keeps terminal scrollback readers mounted while settings is open", async () => {
    useTerminalStore.setState({ sidebarOpen: true });
    useTerminalStore.getState().addTab({
      id: "tab-1",
      title: "Terminal 1",
      isActive: true,
      workingDir: "/tmp/project",
      paneTree: { type: "terminal", sessionId: "tab-1" },
    });

    render(<Workspace />);

    await act(async () => {
      await new Promise((r) => setTimeout(r, 10));
    });

    expect(captureTerminalScrollback(["tab-1"])).toEqual({
      "tab-1": "persisted line",
    });

    fireEvent.click(screen.getByText("Settings"));

    expect(useTerminalStore.getState().workspaceView).toBe("settings");
    expect(captureTerminalScrollback(["tab-1"])).toEqual({
      "tab-1": "persisted line",
    });
  });

  it("routes settings and terminal workspace menu events to the real surfaces", async () => {
    render(<Workspace />);

    await act(async () => {
      await new Promise((r) => setTimeout(r, 10));
    });

    act(() => {
      menuEventCallback?.({ payload: "show-settings" });
    });

    expect(useTerminalStore.getState().workspaceView).toBe("settings");
    expect(screen.getByTestId("settings-panel")).toBeInTheDocument();

    now += 300;

    act(() => {
      menuEventCallback?.({ payload: "show-sessions" });
    });

    expect(useTerminalStore.getState().workspaceView).toBe("sessions");
  });

  it("routes the history menu event to the real history surface", async () => {
    useTerminalStore.getState().addTab({
      id: "tab-1",
      title: "Terminal 1",
      isActive: true,
      workingDir: "/tmp/project",
      paneTree: { type: "terminal", sessionId: "pane-1" },
    });
    useTerminalStore.getState().setActivePaneSessionId("pane-1");
    render(<Workspace />);

    await act(async () => {
      await new Promise((r) => setTimeout(r, 10));
    });

    act(() => {
      menuEventCallback?.({ payload: "show-history" });
    });

    expect(useTerminalStore.getState().workspaceView).toBe("history");
    expect(screen.getByTestId("history-panel")).toBeInTheDocument();
    expect(screen.getByTestId("history-panel")).toHaveAttribute(
      "data-session-id",
      "pane-1",
    );
  });

  it("keeps the history surface bound to the active pane session when the pane focus id is missing", () => {
    useTerminalStore.getState().addTab({
      id: "tab-1",
      title: "Terminal 1",
      isActive: true,
      workingDir: "/tmp/project",
      paneTree: { type: "terminal", sessionId: "pane-1" },
    });
    useTerminalStore.setState({
      workspaceView: "history",
      activePaneSessionId: null,
    });

    render(<Workspace />);

    expect(screen.getByTestId("history-panel")).toHaveAttribute(
      "data-session-id",
      "pane-1",
    );
  });

  it("handles menu events for sidebar and operator panel visibility", async () => {
    render(<Workspace />);

    await act(async () => {
      await new Promise((r) => setTimeout(r, 10));
    });

    expect(useTerminalStore.getState().sidebarOpen).toBe(false);
    expect(useTerminalStore.getState().agentPanelOpen).toBe(false);

    act(() => {
      menuEventCallback?.({ payload: "toggle-sidebar" });
    });

    expect(useTerminalStore.getState().sidebarOpen).toBe(true);

    now += 300;

    act(() => {
      menuEventCallback?.({ payload: "toggle-operator-panel" });
    });

    expect(useTerminalStore.getState().agentPanelOpen).toBe(true);
  });

  it("suppresses menu-backed keyboard shortcuts in Tauri runtime", async () => {
    window.__TAURI_INTERNALS__ = {};
    render(<Workspace />);

    fireEvent.keyDown(window, { key: "t", metaKey: true });

    await act(async () => {
      await Promise.resolve();
    });

    expect(useTerminalStore.getState().tabs).toHaveLength(0);
  });

  it("suppresses native menu-backed visibility shortcuts in Tauri runtime", () => {
    window.__TAURI_INTERNALS__ = {};
    render(<Workspace />);

    fireEvent.keyDown(window, { key: "b", metaKey: true });

    expect(useTerminalStore.getState().sidebarOpen).toBe(false);

    fireEvent.keyDown(window, { key: "o", metaKey: true, shiftKey: true });

    expect(useTerminalStore.getState().agentPanelOpen).toBe(false);
  });

  it("keeps settings and sessions keyboard fallbacks active outside Tauri", () => {
    render(<Workspace />);

    fireEvent.keyDown(window, { key: ",", metaKey: true });

    expect(useTerminalStore.getState().workspaceView).toBe("settings");
    expect(screen.getByTestId("settings-panel")).toBeInTheDocument();

    fireEvent.keyDown(window, { key: "0", metaKey: true });

    expect(useTerminalStore.getState().workspaceView).toBe("sessions");
  });

  it("shows shell readiness and last exit code for the active pane", () => {
    useTerminalStore.getState().addTab({
      id: "tab-1",
      title: "Terminal 1",
      isActive: true,
      workingDir: "/tmp/project",
      paneTree: { type: "terminal", sessionId: "pane-1" },
    });
    useTerminalStore.getState().setActivePaneSessionId("pane-1");
    useTerminalStore.getState().setSessionPromptReady("pane-1", true);
    useTerminalStore.getState().setSessionExitCode("pane-1", 0);

    render(<Workspace />);

    expect(screen.getByText("Shell: ready")).toBeInTheDocument();
    expect(screen.getByText("Last exit: 0")).toBeInTheDocument();
  });

  it("dedupes duplicate menu events for the same shortcut action", async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    vi.mocked(invoke).mockResolvedValueOnce("menu-session-1");
    render(<Workspace />);

    await act(async () => {
      await new Promise((r) => setTimeout(r, 10));
    });

    await act(async () => {
      menuEventCallback?.({ payload: "new-tab" });
      now += 50;
      menuEventCallback?.({ payload: "new-tab" });
      await Promise.resolve();
    });

    expect(useTerminalStore.getState().tabs).toHaveLength(1);
  });

  it("handles split-right menu event by adding a horizontal split", async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    vi.mocked(invoke)
      .mockResolvedValueOnce("initial-session")
      .mockResolvedValueOnce("split-session");
    render(<Workspace />);

    await act(async () => {
      await new Promise((r) => setTimeout(r, 10));
    });

    // Create a tab first
    await act(async () => {
      menuEventCallback?.({ payload: "new-tab" });
      await new Promise((r) => setTimeout(r, 10));
    });

    expect(useTerminalStore.getState().tabs).toHaveLength(1);

    now += 300;

    // Split right
    await act(async () => {
      menuEventCallback?.({ payload: "split-right" });
      await new Promise((r) => setTimeout(r, 10));
    });

    const tab = useTerminalStore.getState().tabs[0];
    expect(tab.paneTree.type).toBe("split");
    if (tab.paneTree.type === "split") {
      expect(tab.paneTree.direction).toBe("horizontal");
      expect(tab.paneTree.children).toHaveLength(2);
    }
  });

  it("handles split-down menu event by adding a vertical split", async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    vi.mocked(invoke)
      .mockResolvedValueOnce("initial-session")
      .mockResolvedValueOnce("split-session");
    render(<Workspace />);

    await act(async () => {
      await new Promise((r) => setTimeout(r, 10));
    });

    // Create a tab first
    await act(async () => {
      menuEventCallback?.({ payload: "new-tab" });
      await new Promise((r) => setTimeout(r, 10));
    });

    expect(useTerminalStore.getState().tabs).toHaveLength(1);

    now += 300;

    // Split down
    await act(async () => {
      menuEventCallback?.({ payload: "split-down" });
      await new Promise((r) => setTimeout(r, 10));
    });

    const tab = useTerminalStore.getState().tabs[0];
    expect(tab.paneTree.type).toBe("split");
    if (tab.paneTree.type === "split") {
      expect(tab.paneTree.direction).toBe("vertical");
      expect(tab.paneTree.children).toHaveLength(2);
    }
  });

  it("allows repeated menu shortcut actions after the dedupe window", async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    vi.mocked(invoke)
      .mockResolvedValueOnce("menu-session-1")
      .mockResolvedValueOnce("menu-session-2");
    render(<Workspace />);

    await act(async () => {
      await new Promise((r) => setTimeout(r, 10));
    });

    await act(async () => {
      menuEventCallback?.({ payload: "new-tab" });
      await Promise.resolve();
    });

    now += 300;

    await act(async () => {
      menuEventCallback?.({ payload: "new-tab" });
      await Promise.resolve();
    });

    expect(useTerminalStore.getState().tabs).toHaveLength(2);
  });
});
