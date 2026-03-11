import { useState, useEffect, useCallback, useRef, useMemo } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { SearchAddon } from "@xterm/addon-search";
import { Menu, ChevronLeft } from "lucide-react";
import {
  useTerminalStore,
  collectSessionIds,
  nextTerminalTitle,
} from "../../stores/terminalStore";
import TerminalTabs from "../terminal/TerminalTabs";
import SplitPane from "../terminal/SplitPane";
import SearchBar from "../terminal/SearchBar";
import AgentPanel from "../agents/AgentPanel";
import HistoryPanel from "../history/HistoryPanel";
import SettingsPanel from "../settings/SettingsPanel";
import Sidebar from "./Sidebar";
import ToastContainer from "./Toast";
import CommandPalette from "./CommandPalette";
import { buildCommandRegistry } from "../../lib/commands";
import { createPty, isTauriRuntime, getGeneralConfig } from "../../lib/tauri";
import { closeTerminalTab } from "../../lib/tabLifecycle";

export default function Workspace() {
  const SAME_SOURCE_SHORTCUT_DEDUPE_MS = 120;
  const CROSS_SOURCE_SHORTCUT_DEDUPE_MS = 250;

  const activeTabId = useTerminalStore((s) => s.activeTabId);
  const tabs = useTerminalStore((s) => s.tabs);
  const sidebarOpen = useTerminalStore((s) => s.sidebarOpen);
  const agentPanelOpen = useTerminalStore((s) => s.agentPanelOpen);
  const workspaceView = useTerminalStore((s) => s.workspaceView);
  const toggleSidebar = useTerminalStore((s) => s.toggleSidebar);
  const toggleAgentPanel = useTerminalStore((s) => s.toggleAgentPanel);
  const showSessionsView = useTerminalStore((s) => s.showSessionsView);
  const showSettingsView = useTerminalStore((s) => s.showSettingsView);
  const showHistoryView = useTerminalStore((s) => s.showHistoryView);
  const addTab = useTerminalStore((s) => s.addTab);
  const setActiveTab = useTerminalStore((s) => s.setActiveTab);
  const splitPane = useTerminalStore((s) => s.splitPane);
  const activePaneSessionId = useTerminalStore((s) => s.activePaneSessionId);
  const sessionPromptReady = useTerminalStore((s) => s.sessionPromptReady);
  const sessionLastExitCode = useTerminalStore((s) => s.sessionLastExitCode);

  const [searchBarOpen, setSearchBarOpen] = useState(false);
  const [commandPaletteOpen, setCommandPaletteOpen] = useState(false);
  const [searchAddons, setSearchAddons] = useState<
    Record<string, SearchAddon | null>
  >({});
  const lastShortcutRef = useRef<{
    action: string | null;
    source: "menu" | "keyboard" | null;
    timestamp: number;
  }>({
    action: null,
    source: null,
    timestamp: 0,
  });
  const nativeMenuShortcutsReadyRef = useRef(false);
  const tauriRuntime = isTauriRuntime();
  const [overlayMode, setOverlayMode] = useState(false);
  const workspaceRef = useRef<HTMLDivElement>(null);

  // Load general config to determine overlay (tabs-in-titlebar) mode
  useEffect(() => {
    if (!tauriRuntime) return;
    getGeneralConfig()
      .then((config) => {
        if (!config.window_decorations) {
          setOverlayMode(true);
        }
      })
      .catch(() => {
        // Config unavailable — default to standard decorations
      });
  }, [tauriRuntime]);

  const activeTab = tabs.find((t) => t.id === activeTabId);
  const activeTabSessionId = activeTab
    ? (collectSessionIds(activeTab.paneTree)[0] ?? null)
    : null;
  const activeStatusSessionId = activePaneSessionId ?? activeTabSessionId;
  const activeSearchAddon = activePaneSessionId
    ? (searchAddons[activePaneSessionId] ?? null)
    : null;
  const activePromptReady = activeStatusSessionId
    ? sessionPromptReady[activeStatusSessionId]
    : undefined;
  const activeLastExitCode = activeStatusSessionId
    ? sessionLastExitCode[activeStatusSessionId]
    : undefined;

  // --- Responsive layout guards ---
  useEffect(() => {
    const el = workspaceRef.current;
    if (!el) return;

    const observer = new ResizeObserver((entries) => {
      for (const entry of entries) {
        const width = entry.contentRect.width;
        const store = useTerminalStore.getState();

        // Auto-collapse agent panel below 1000px
        if (width < 1000 && store.agentPanelOpen) {
          useTerminalStore.getState().toggleAgentPanel();
        }
        // Auto-collapse sidebar below 700px
        if (width < 700 && store.sidebarOpen) {
          useTerminalStore.getState().toggleSidebar();
        }
      }
    });

    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  // --- Shared action handlers (used by both menu events and keyboard) ---

  const handleNewTab = useCallback(() => {
    showSessionsView();
    createPty()
      .then((sessionId) => {
        const store = useTerminalStore.getState();
        addTab({
          id: sessionId,
          title: nextTerminalTitle(store.tabs),
          isActive: true,
          workingDir: "~",
          paneTree: { type: "terminal", sessionId },
        });
      })
      .catch((err) => {
        console.error("Failed to create new PTY session:", err);
      });
  }, [addTab, showSessionsView]);

  const handleCloseActiveTab = useCallback(() => {
    const store = useTerminalStore.getState();
    const currentTabId = store.activeTabId;
    if (!currentTabId) return;
    showSessionsView();
    void closeTerminalTab(currentTabId);
  }, [showSessionsView]);

  const handleSplitRight = useCallback(() => {
    const store = useTerminalStore.getState();
    const currentTabId = store.activeTabId;
    if (!currentTabId) return;
    showSessionsView();
    createPty()
      .then((newSessionId) => {
        splitPane(currentTabId, "horizontal", newSessionId);
      })
      .catch((err) => {
        console.error("Failed to create PTY for split:", err);
      });
  }, [showSessionsView, splitPane]);

  const handleSplitDown = useCallback(() => {
    const store = useTerminalStore.getState();
    const currentTabId = store.activeTabId;
    if (!currentTabId) return;
    showSessionsView();
    createPty()
      .then((newSessionId) => {
        splitPane(currentTabId, "vertical", newSessionId);
      })
      .catch((err) => {
        console.error("Failed to create PTY for split:", err);
      });
  }, [showSessionsView, splitPane]);

  const handleSelectTabN = useCallback(
    (n: number) => {
      const store = useTerminalStore.getState();
      const targetTab = store.tabs[n - 1];
      if (targetTab) {
        showSessionsView();
        setActiveTab(targetTab.id);
      }
    },
    [setActiveTab, showSessionsView],
  );

  const handleToggleSidebar = useCallback(() => {
    // Prevent opening if terminal area would be too small
    const el = workspaceRef.current;
    if (el) {
      const width = el.getBoundingClientRect().width;
      const store = useTerminalStore.getState();
      if (!store.sidebarOpen && width < 700) return;
    }
    toggleSidebar();
  }, [toggleSidebar]);

  const handleToggleAgentPanel = useCallback(() => {
    const el = workspaceRef.current;
    if (el) {
      const width = el.getBoundingClientRect().width;
      const store = useTerminalStore.getState();
      if (!store.agentPanelOpen && width < 1000) return;
      // Prevent both panels from opening if terminal area < 400px
      if (!store.agentPanelOpen && store.sidebarOpen) {
        const sidebarWidth = 208; // w-52 = 13rem = ~208px
        const agentPanelWidth = 416; // w-[26rem] = ~416px
        if (width - sidebarWidth - agentPanelWidth < 400) return;
      }
    }
    toggleAgentPanel();
  }, [toggleAgentPanel]);

  const handleShowSettings = useCallback(() => {
    showSettingsView();
  }, [showSettingsView]);

  const handleShowSessions = useCallback(() => {
    showSessionsView();
  }, [showSessionsView]);

  const handleShowHistory = useCallback(() => {
    showHistoryView();
  }, [showHistoryView]);

  const handleToggleSearch = useCallback(() => {
    showSessionsView();
    setSearchBarOpen((prev) => !prev);
  }, [showSessionsView]);

  // Use refs so the menu event listener always sees the latest handlers
  const actionsRef = useRef({
    handleNewTab,
    handleCloseActiveTab,
    handleSplitRight,
    handleSplitDown,
    handleSelectTabN,
    handleToggleSidebar,
    handleToggleAgentPanel,
    handleShowSettings,
    handleShowSessions,
    handleShowHistory,
    handleToggleSearch,
  });
  actionsRef.current = {
    handleNewTab,
    handleCloseActiveTab,
    handleSplitRight,
    handleSplitDown,
    handleSelectTabN,
    handleToggleSidebar,
    handleToggleAgentPanel,
    handleShowSettings,
    handleShowSessions,
    handleShowHistory,
    handleToggleSearch,
  };

  // Command palette registry
  const commands = useMemo(
    () =>
      buildCommandRegistry({
        newTab: handleNewTab,
        closeTab: handleCloseActiveTab,
        splitRight: handleSplitRight,
        splitDown: handleSplitDown,
        toggleSidebar: handleToggleSidebar,
        toggleAgentPanel: handleToggleAgentPanel,
        showSettings: handleShowSettings,
        showSessions: handleShowSessions,
        showHistory: handleShowHistory,
        toggleSearch: handleToggleSearch,
        selectTab: handleSelectTabN,
      }),
    [
      handleNewTab,
      handleCloseActiveTab,
      handleSplitRight,
      handleSplitDown,
      handleToggleSidebar,
      handleToggleAgentPanel,
      handleShowSettings,
      handleShowSessions,
      handleShowHistory,
      handleToggleSearch,
      handleSelectTabN,
    ],
  );

  const dispatchShortcutAction = useCallback(
    (action: string, source: "menu" | "keyboard") => {
      const now = Date.now();
      const lastShortcut = lastShortcutRef.current;
      if (lastShortcut.action === action) {
        const dedupeWindow =
          lastShortcut.source === source
            ? SAME_SOURCE_SHORTCUT_DEDUPE_MS
            : CROSS_SOURCE_SHORTCUT_DEDUPE_MS;
        if (now - lastShortcut.timestamp < dedupeWindow) {
          return;
        }
      }

      lastShortcutRef.current = { action, source, timestamp: now };

      const actions = actionsRef.current;
      switch (action) {
        case "new-tab":
          actions.handleNewTab();
          break;
        case "close-tab":
          actions.handleCloseActiveTab();
          break;
        case "find":
          actions.handleToggleSearch();
          break;
        case "toggle-sidebar":
          actions.handleToggleSidebar();
          break;
        case "show-settings":
          actions.handleShowSettings();
          break;
        case "show-sessions":
          actions.handleShowSessions();
          break;
        case "show-history":
          actions.handleShowHistory();
          break;
        case "toggle-operator-panel":
          actions.handleToggleAgentPanel();
          break;
        case "split-right":
          actions.handleSplitRight();
          break;
        case "split-down":
          actions.handleSplitDown();
          break;
        default: {
          const match = action.match(/^tab-(\d)$/);
          if (match) {
            actions.handleSelectTabN(parseInt(match[1], 10));
          }
          break;
        }
      }
    },
    [],
  );

  // --- Listen for native menu events from Tauri (fixes BUG-1 and BUG-2) ---
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    listen<string>("menu-action", (event) => {
      if (cancelled) return;
      dispatchShortcutAction(event.payload, "menu");
    })
      .then((fn) => {
        if (cancelled) {
          fn();
          return;
        }

        nativeMenuShortcutsReadyRef.current = true;
        unlisten = fn;
      })
      .catch(() => {
        // Browser preview does not expose the native menu IPC bridge.
      });

    return () => {
      cancelled = true;
      nativeMenuShortcutsReadyRef.current = false;
      unlisten?.();
    };
  }, [dispatchShortcutAction]);

  // --- Keyboard shortcuts (fallback for in-webview key events) ---
  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey;

      // Command palette: Cmd+Shift+P
      if (mod && e.shiftKey && e.key.toLowerCase() === "p") {
        e.preventDefault();
        setCommandPaletteOpen((prev) => !prev);
        return;
      }

      if (!mod) return;
      const key = e.key.toLowerCase();
      const nativeMenuOwnsShortcut =
        (tauriRuntime || nativeMenuShortcutsReadyRef.current) &&
        (key === "t" ||
          key === "w" ||
          key === "f" ||
          key === "d" ||
          key === "b" ||
          key === "0" ||
          key === "," ||
          (key === "o" && e.shiftKey) ||
          /^[1-9]$/.test(key));

      if (nativeMenuOwnsShortcut) {
        return;
      }

      if (key === "t") {
        e.preventDefault();
        dispatchShortcutAction("new-tab", "keyboard");
        return;
      }
      if (key === "w") {
        e.preventDefault();
        dispatchShortcutAction("close-tab", "keyboard");
        return;
      }
      if (key === "d" && !e.shiftKey) {
        e.preventDefault();
        dispatchShortcutAction("split-right", "keyboard");
        return;
      }
      if (key === "d" && e.shiftKey) {
        e.preventDefault();
        dispatchShortcutAction("split-down", "keyboard");
        return;
      }
      if (key === "f") {
        e.preventDefault();
        dispatchShortcutAction("find", "keyboard");
        return;
      }
      if (key === "b") {
        e.preventDefault();
        dispatchShortcutAction("toggle-sidebar", "keyboard");
        return;
      }
      if (key === "0") {
        e.preventDefault();
        dispatchShortcutAction("show-sessions", "keyboard");
        return;
      }
      if (key === ",") {
        e.preventDefault();
        dispatchShortcutAction("show-settings", "keyboard");
        return;
      }
      if (key === "o" && e.shiftKey) {
        e.preventDefault();
        dispatchShortcutAction("toggle-operator-panel", "keyboard");
        return;
      }

      const num = parseInt(key, 10);
      if (num >= 1 && num <= 9) {
        e.preventDefault();
        dispatchShortcutAction(`tab-${num}`, "keyboard");
        return;
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [dispatchShortcutAction, tauriRuntime]);

  // --- Dynamic window title: update when active session CWD changes ---
  useEffect(() => {
    if (!tauriRuntime || !activeTab) return;
    const cwd = activeTab.workingDir;
    const basename = cwd.split("/").pop() || cwd;
    const title = `${basename} \u2014 Kartix`;
    getCurrentWindow()
      .setTitle(title)
      .catch(() => {
        // Window title update failed — non-critical
      });
  }, [tauriRuntime, activeTab?.workingDir, activeTab]);

  const handleCloseSearch = useCallback(() => {
    setSearchBarOpen(false);
  }, []);

  const handleSearchAddonChange = useCallback(
    (sessionId: string, searchAddon: SearchAddon | null) => {
      setSearchAddons((current) => {
        if (searchAddon === null) {
          if (!(sessionId in current)) return current;
          const next = { ...current };
          delete next[sessionId];
          return next;
        }

        if (current[sessionId] === searchAddon) {
          return current;
        }

        return { ...current, [sessionId]: searchAddon };
      });
    },
    [],
  );

  return (
    <div ref={workspaceRef} className="flex flex-col h-screen">
      {overlayMode ? (
        /* Overlay mode: merged titlebar with traffic light padding, tabs, and controls */
        <div
          data-tauri-drag-region
          className="flex items-center h-10 shrink-0"
          style={{
            backgroundColor: "var(--bg-secondary)",
            borderBottom: "1px solid var(--border)",
            paddingLeft: "78px",
          }}
        >
          <div style={{ WebkitAppRegion: "no-drag" } as React.CSSProperties}>
            <button
              onClick={handleToggleSidebar}
              aria-label="Toggle sidebar"
              aria-pressed={sidebarOpen}
              className="text-xs px-2 py-0.5 rounded transition-colors hover:bg-white/10 cursor-pointer"
              style={{ color: "var(--text-secondary)" }}
              title={sidebarOpen ? "Close sidebar" : "Open sidebar"}
            >
              {sidebarOpen ? <ChevronLeft size={14} /> : <Menu size={16} />}
            </button>
          </div>
          <div
            className="flex-1 min-w-0"
            style={{ WebkitAppRegion: "no-drag" } as React.CSSProperties}
          >
            <TerminalTabs overlay />
          </div>
          <div style={{ WebkitAppRegion: "no-drag" } as React.CSSProperties}>
            <button
              onClick={handleToggleAgentPanel}
              aria-label="Toggle operator panel"
              aria-pressed={agentPanelOpen}
              className="text-xs px-2 py-0.5 rounded transition-colors hover:bg-white/10 cursor-pointer mr-2"
              style={{
                color: agentPanelOpen
                  ? "var(--accent)"
                  : "var(--text-secondary)",
              }}
              title={
                agentPanelOpen
                  ? "Close operator panel"
                  : "Open operator panel"
              }
            >
              Operator
            </button>
          </div>
        </div>
      ) : (
        <>
          {/* Top bar with controls */}
          <div
            className="flex items-center h-8 shrink-0 px-2"
            style={{
              backgroundColor: "var(--bg-secondary)",
              borderBottom: "1px solid var(--border)",
            }}
          >
            <button
              onClick={handleToggleSidebar}
              aria-label="Toggle sidebar"
              aria-pressed={sidebarOpen}
              className="text-xs px-2 py-0.5 rounded transition-colors hover:bg-white/10 cursor-pointer"
              style={{ color: "var(--text-secondary)" }}
              title={sidebarOpen ? "Close sidebar" : "Open sidebar"}
            >
              {sidebarOpen ? <ChevronLeft size={14} /> : <Menu size={16} />}
            </button>
            <div className="flex-1" />
            <button
              onClick={handleToggleAgentPanel}
              aria-label="Toggle operator panel"
              aria-pressed={agentPanelOpen}
              className="text-xs px-2 py-0.5 rounded transition-colors hover:bg-white/10 cursor-pointer"
              style={{
                color: agentPanelOpen
                  ? "var(--accent)"
                  : "var(--text-secondary)",
              }}
              title={
                agentPanelOpen
                  ? "Close operator panel"
                  : "Open operator panel"
              }
            >
              Operator
            </button>
          </div>

          {/* Tab bar */}
          <TerminalTabs />
        </>
      )}

      {/* Main content area */}
      <div className="flex flex-1 min-h-0">
        {/* Sidebar with slide animation */}
        <div
          style={{
            width: sidebarOpen ? "13rem" : "0",
            overflow: "hidden",
            transition: "width 200ms ease-out",
            willChange: "width",
          }}
        >
          <Sidebar
            isOpen={sidebarOpen}
            activeView={workspaceView}
            onSelectView={(view) => {
              if (view === "settings") {
                showSettingsView();
                return;
              }
              if (view === "history") {
                showHistoryView();
                return;
              }
              showSessionsView();
            }}
          />
        </div>

        {/* Terminal area — keep it mounted so Settings does not tear down PTY listeners */}
        <div className="flex flex-col flex-1 min-w-0 min-h-0 relative">
          <div
            className="flex flex-col flex-1 min-w-0 min-h-0"
            aria-hidden={workspaceView !== "sessions"}
            style={{ display: workspaceView === "sessions" ? "flex" : "none" }}
          >
            <>
              {searchBarOpen && activeTabId && (
                <SearchBar
                  searchAddon={activeSearchAddon}
                  onClose={handleCloseSearch}
                />
              )}
              {tabs.map((tab) => (
                <div
                  key={tab.id}
                  className="flex flex-col flex-1 min-w-0 min-h-0"
                  style={{ display: tab.id === activeTabId ? "flex" : "none" }}
                >
                  <SplitPane
                    node={tab.paneTree}
                    tabId={tab.id}
                    onSearchAddonChange={handleSearchAddonChange}
                  />
                </div>
              ))}
              {tabs.length === 0 && (
                <div
                  className="flex items-center justify-center flex-1 text-sm"
                  style={{ color: "var(--text-secondary)" }}
                >
                  No active terminal. Click + to open a new tab.
                </div>
              )}
            </>
          </div>
          <div
            className="flex flex-col flex-1 min-h-0"
            style={{ display: workspaceView === "settings" ? "flex" : "none" }}
          >
            <SettingsPanel onClose={showSessionsView} />
          </div>
          <div
            className="flex flex-col flex-1 min-h-0"
            style={{ display: workspaceView === "history" ? "flex" : "none" }}
          >
            <HistoryPanel
              activeSessionId={activeStatusSessionId}
              activeWorkingDir={activeTab?.workingDir ?? "~"}
              onClose={showSessionsView}
            />
          </div>
        </div>

        {/* Agent panel - always mounted for slide animation */}
        <div
          style={{
            width: agentPanelOpen ? "26rem" : "0",
            overflow: "hidden",
            transition: "width 200ms ease-out",
            willChange: "width",
          }}
        >
          {agentPanelOpen && <AgentPanel />}
        </div>
      </div>

      {/* Status bar */}
      <div
        className="flex items-center h-6 shrink-0 px-3 text-[11px]"
        style={{
          backgroundColor: "var(--bg-secondary)",
          borderTop: "1px solid var(--border)",
          color: "var(--text-secondary)",
        }}
        aria-live="polite"
      >
        <span>Kartix</span>
        <span className="mx-2">|</span>
        {activeTab ? (
          <>
            <span>Session: {activeTab.id.slice(0, 8)}...</span>
            <span className="mx-2">|</span>
            <span>{activeTab.workingDir}</span>
            <span className="mx-2">|</span>
            <span>
              Shell:{" "}
              {activePromptReady === undefined
                ? "unknown"
                : activePromptReady
                  ? "ready"
                  : "busy"}
            </span>
            <span className="mx-2">|</span>
            <span>
              Last exit:{" "}
              {activeLastExitCode === undefined || activeLastExitCode === null
                ? "n/a"
                : activeLastExitCode}
            </span>
          </>
        ) : (
          <span>No active session</span>
        )}
        <div className="flex-1" />
        <span>
          {tabs.length} tab{tabs.length !== 1 ? "s" : ""}
        </span>
      </div>

      {/* Toast notifications */}
      <ToastContainer />

      {/* Command palette */}
      {commandPaletteOpen && (
        <CommandPalette
          commands={commands}
          onClose={() => setCommandPaletteOpen(false)}
        />
      )}
    </div>
  );
}
