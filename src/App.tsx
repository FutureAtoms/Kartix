import { useEffect, useRef } from "react";
import Workspace from "./components/layout/Workspace";
import { collectSessionIds, useTerminalStore } from "./stores/terminalStore";
import { useAgentStore } from "./stores/agentStore";
import {
  closePty,
  createPty,
  detectAgents,
  getAgentSettings,
  getGeneralConfig,
  getTabSessions,
  isTauriRuntime,
  saveCrashState,
  takeRecoveredCrashState,
} from "./lib/tauri";
import {
  buildCrashStateSnapshot,
  recreateWorkspaceFromSavedTabs,
  savedTabsFromCrashState,
} from "./lib/workspaceRecovery";
import {
  captureTerminalScrollback,
  stageRecoveredScrollback,
} from "./lib/terminalScrollback";

function prefersDarkMode() {
  return typeof window.matchMedia === "function"
    ? window.matchMedia("(prefers-color-scheme: dark)").matches
    : true;
}

function App() {
  const tabs = useTerminalStore((s) => s.tabs);
  const savedTabs = useTerminalStore((s) => s.savedTabs);
  const sessionWorkingDirs = useTerminalStore((s) => s.sessionWorkingDirs);
  const activePaneSessionId = useTerminalStore((s) => s.activePaneSessionId);
  const theme = useTerminalStore((s) => s.theme);
  const restoreWorkspace = useTerminalStore((s) => s.restoreWorkspace);
  const initializedRef = useRef(false);
  const tauriRuntime = isTauriRuntime();

  // Restore tabs from persisted metadata, or create the first session on mount
  useEffect(() => {
    if (initializedRef.current) return;
    initializedRef.current = true;

    const initSessions = async () => {
      // Only create if there are no tabs yet
      if (tabs.length > 0) return;

      // Hydrate terminal/appearance config from Rust backend
      if (tauriRuntime) {
        try {
          const generalConfig = await getGeneralConfig();
          const store = useTerminalStore.getState();
          store.setTheme(generalConfig.theme);
          store.setFontSize(generalConfig.font_size);
          store.setFontFamily(generalConfig.font_family);
          store.setScrollbackLines(generalConfig.scrollback_lines);
          store.setCursorStyle(generalConfig.cursor_style);

          // Apply theme to document element for CSS
          const resolvedTheme =
            generalConfig.theme === "system"
              ? prefersDarkMode()
                ? "dark"
                : "light"
              : generalConfig.theme;
          document.documentElement.dataset.theme = resolvedTheme;
        } catch (err) {
          console.warn("Failed to load general config from backend:", err);
        }
      }

      let tabsToRestore = savedTabs;
      let workingDirsToRestore = sessionWorkingDirs;
      let scrollbackToRestore: Record<string, string> = {};
      let activePaneSessionIdToRestore: string | null = null;

      const seedFreshWorkspace = async () => {
        if (tauriRuntime) {
          try {
            const backendSessionIds = await getTabSessions();
            await Promise.allSettled(
              backendSessionIds.map((sessionId) => closePty(sessionId))
            );
          } catch (cleanupError) {
            console.warn("Failed to clear partially restored sessions:", cleanupError);
          }
        }

        const sessionId = await createPty();
        restoreWorkspace(
          [
            {
              id: sessionId,
              title: "Terminal 1",
              workingDir: "~",
              paneTree: { type: "terminal", sessionId },
              isActive: true,
            },
          ],
          sessionId,
          { [sessionId]: "~" }
        );
        stageRecoveredScrollback({});
      };

      if (tauriRuntime) {
        try {
          const recoveredCrashState = await takeRecoveredCrashState();
          if (recoveredCrashState) {
            tabsToRestore = savedTabsFromCrashState(recoveredCrashState);
            workingDirsToRestore = recoveredCrashState.workingDirs;
            scrollbackToRestore = recoveredCrashState.scrollbackBySession ?? {};
            activePaneSessionIdToRestore = recoveredCrashState.activePaneSessionId ?? null;
            useTerminalStore.getState().showToast({
              type: "info",
              title: "Session recovered",
              message: `Restored ${tabsToRestore.length} tab(s) from previous session.`,
            });
          }
        } catch (err) {
          console.warn("Failed to load recovered crash state:", err);
        }
      }

      try {
        if (tabsToRestore.length === 0) {
          await seedFreshWorkspace();
        } else {
          const restoredWorkspace = await recreateWorkspaceFromSavedTabs(
            tabsToRestore,
            workingDirsToRestore,
            createPty,
            scrollbackToRestore,
            activePaneSessionIdToRestore
          );
          restoreWorkspace(
            restoredWorkspace.tabs,
            restoredWorkspace.activePaneSessionId,
            restoredWorkspace.sessionWorkingDirs
          );
          stageRecoveredScrollback(restoredWorkspace.recoveredScrollbackBySession);
        }
      } catch (err) {
        console.error("Failed to restore workspace:", err);
        try {
          await seedFreshWorkspace();
        } catch (fallbackErr) {
          console.error("Failed to create a fresh workspace after restore failure:", fallbackErr);
        }
      }

      // Detect AI agents after creating tabs
      let defaultProvider: string | null = null;
      try {
        if (tauriRuntime) {
          const settings = await getAgentSettings();
          defaultProvider = settings.defaultProvider;
          useAgentStore.getState().setApprovalMode(settings.defaultApprovalMode);
        }
      } catch (err) {
        console.warn("Failed to load agent settings:", err);
      }

      try {
        const agents = await detectAgents();
        const agentStore = useAgentStore.getState();
        agentStore.setAgents(agents);
        if (defaultProvider && agents.some((agent) => agent.id === defaultProvider)) {
          agentStore.selectAgent(defaultProvider);
        }
      } catch (err) {
        console.warn("Agent detection failed:", err);
      }
    };

    initSessions();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (!tauriRuntime || tabs.length === 0) return;

    const timeoutId = window.setTimeout(() => {
      void saveCrashState(
        buildCrashStateSnapshot(
          tabs,
          sessionWorkingDirs,
          activePaneSessionId,
          new Date().toISOString(),
          captureTerminalScrollback(tabs.flatMap((tab) => collectSessionIds(tab.paneTree)))
        )
      );
    }, 250);

    return () => window.clearTimeout(timeoutId);
  }, [activePaneSessionId, sessionWorkingDirs, tabs, tauriRuntime]);

  // Theme sync: apply [data-theme] to <html> and follow OS changes when the
  // selected theme is `system`.
  useEffect(() => {
    function resolveAndApply(themeValue: "dark" | "light" | "system") {
      const resolved =
        themeValue === "system"
          ? prefersDarkMode()
            ? "dark"
            : "light"
          : themeValue;
      document.documentElement.dataset.theme = resolved;
    }

    resolveAndApply(theme);

    if (typeof window.matchMedia !== "function") {
      return;
    }

    const mediaQuery = window.matchMedia("(prefers-color-scheme: dark)");
    const handleMediaChange = () => {
      if (theme === "system") {
        resolveAndApply("system");
      }
    };

    if (theme === "system") {
      mediaQuery.addEventListener("change", handleMediaChange);
    }

    return () => {
      if (theme === "system") {
        mediaQuery.removeEventListener("change", handleMediaChange);
      }
    };
  }, [theme]);

  useEffect(() => {
    if (!tauriRuntime) return;

    const flushSnapshot = () => {
      if (tabs.length === 0) return;
      void saveCrashState(
        buildCrashStateSnapshot(
          tabs,
          sessionWorkingDirs,
          activePaneSessionId,
          new Date().toISOString(),
          captureTerminalScrollback(tabs.flatMap((tab) => collectSessionIds(tab.paneTree)))
        )
      );
    };

    window.addEventListener("beforeunload", flushSnapshot);
    return () => window.removeEventListener("beforeunload", flushSnapshot);
  }, [activePaneSessionId, sessionWorkingDirs, tabs, tauriRuntime]);

  return <Workspace />;
}

export default App;
