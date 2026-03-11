/**
 * Zustand store for terminal UI state ONLY.
 * PTY output does NOT flow through this store -- it goes directly to xterm.write().
 */
import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { Toast } from "../components/layout/Toast";

/** A node in the pane tree: either a single terminal or a split with two children. */
export type PaneNode =
  | { type: "terminal"; sessionId: string }
  | { type: "split"; direction: "horizontal" | "vertical"; children: [PaneNode, PaneNode]; ratio?: number };

/** Collect all sessionIds from a pane tree. */
export function collectSessionIds(node: PaneNode): string[] {
  if (node.type === "terminal") return [node.sessionId];
  return [...collectSessionIds(node.children[0]), ...collectSessionIds(node.children[1])];
}

export interface TerminalTab {
  id: string;
  title: string;
  isActive: boolean;
  workingDir: string;
  paneTree: PaneNode;
}

export interface SavedTabMeta {
  title: string;
  workingDir: string;
  paneTree: PaneNode;
  isActive: boolean;
}

export type WorkspaceView = "sessions" | "settings" | "history";

export function nextTerminalTitle(
  tabs: Array<Pick<TerminalTab, "title"> | Pick<SavedTabMeta, "title">>
): string {
  const numbers = tabs
    .map(({ title }) => title.match(/^Terminal (\d+)$/))
    .flatMap((match) => (match ? [Number.parseInt(match[1], 10)] : []));

  const nextNumber = numbers.length > 0 ? Math.max(...numbers) + 1 : 1;
  return `Terminal ${nextNumber}`;
}

interface TerminalState {
  tabs: TerminalTab[];
  activeTabId: string | null;
  activePaneSessionId: string | null;
  theme: "dark" | "light" | "system";
  fontSize: number;
  fontFamily: string;
  scrollbackLines: number;
  cursorStyle: string;
  sidebarOpen: boolean;
  agentPanelOpen: boolean;
  workspaceView: WorkspaceView;
  savedTabs: SavedTabMeta[];
  sessionWorkingDirs: Record<string, string>;
  /** Whether each session is at a shell prompt (ready for input). */
  sessionPromptReady: Record<string, boolean>;
  /** Last exit code per session from shell-command-end events. */
  sessionLastExitCode: Record<string, number | null>;
  /** Toast notifications. */
  toasts: Toast[];

  // Actions
  addTab: (tab: TerminalTab) => void;
  removeTab: (id: string) => void;
  setActiveTab: (id: string) => void;
  updateTabTitle: (id: string, title: string) => void;
  updateTabWorkingDir: (id: string, workingDir: string) => void;
  setSessionWorkingDir: (sessionId: string, workingDir: string) => void;
  setSessionPromptReady: (sessionId: string, ready: boolean) => void;
  setSessionExitCode: (sessionId: string, exitCode: number | null) => void;
  setTheme: (theme: "dark" | "light" | "system") => void;
  setFontSize: (size: number) => void;
  setFontFamily: (family: string) => void;
  setScrollbackLines: (lines: number) => void;
  setCursorStyle: (style: string) => void;
  toggleSidebar: () => void;
  toggleAgentPanel: () => void;
  showSessionsView: () => void;
  showSettingsView: () => void;
  showHistoryView: () => void;
  setActivePaneSessionId: (sessionId: string) => void;
  splitPane: (tabId: string, direction: "horizontal" | "vertical", newSessionId: string) => void;
  closePane: (tabId: string, sessionId: string) => void;
  updatePaneRatio: (tabId: string, sessionId: string, ratio: number) => void;
  moveTab: (fromIndex: number, toIndex: number) => void;
  showToast: (config: Omit<Toast, "id" | "timestamp">) => void;
  dismissToast: (id: string) => void;
  restoreWorkspace: (
    tabs: TerminalTab[],
    activePaneSessionId: string | null,
    sessionWorkingDirs: Record<string, string>
  ) => void;
}

function buildSavedTabs(tabs: TerminalTab[]): SavedTabMeta[] {
  return tabs.map((tab) => ({
    title: tab.title,
    workingDir: tab.workingDir,
    paneTree: tab.paneTree,
    isActive: tab.isActive,
  }));
}

function stripSessionWorkingDirs(
  sessionWorkingDirs: Record<string, string>,
  removedSessionIds: string[]
): Record<string, string> {
  if (removedSessionIds.length === 0) return sessionWorkingDirs;
  const next = { ...sessionWorkingDirs };
  for (const sessionId of removedSessionIds) {
    delete next[sessionId];
  }
  return next;
}

function refreshTabsWorkingDir(
  tabs: TerminalTab[],
  activeTabId: string | null,
  activePaneSessionId: string | null,
  sessionWorkingDirs: Record<string, string>
): TerminalTab[] {
  return tabs.map((tab) => {
    const sessionIds = collectSessionIds(tab.paneTree);
    const preferredSessionId =
      tab.id === activeTabId && activePaneSessionId && sessionIds.includes(activePaneSessionId)
        ? activePaneSessionId
        : sessionIds[0] ?? null;

    const nextWorkingDir =
      (preferredSessionId ? sessionWorkingDirs[preferredSessionId] : undefined) ?? tab.workingDir;

    return nextWorkingDir === tab.workingDir ? tab : { ...tab, workingDir: nextWorkingDir };
  });
}

/**
 * Helper: find the pane node containing a given sessionId and replace it.
 * Returns a new tree, or null if the sessionId was not found.
 */
function replacePaneNode(
  tree: PaneNode,
  sessionId: string,
  replacer: (node: PaneNode) => PaneNode
): PaneNode | null {
  if (tree.type === "terminal") {
    if (tree.sessionId === sessionId) return replacer(tree);
    return null;
  }
  const leftResult = replacePaneNode(tree.children[0], sessionId, replacer);
  if (leftResult) {
    return { ...tree, children: [leftResult, tree.children[1]] };
  }
  const rightResult = replacePaneNode(tree.children[1], sessionId, replacer);
  if (rightResult) {
    return { ...tree, children: [tree.children[0], rightResult] };
  }
  return null;
}

/**
 * Helper: update the ratio of a split node identified by the first sessionId of its left child.
 * Returns a new tree, or null if the target split was not found.
 */
function updateSplitRatio(
  tree: PaneNode,
  splitLeftFirstSessionId: string,
  ratio: number
): PaneNode | null {
  if (tree.type === "terminal") return null;
  const leftFirstId = collectSessionIds(tree.children[0])[0];
  if (leftFirstId === splitLeftFirstSessionId) {
    return { ...tree, ratio };
  }
  const leftResult = updateSplitRatio(tree.children[0], splitLeftFirstSessionId, ratio);
  if (leftResult) return { ...tree, children: [leftResult, tree.children[1]] };
  const rightResult = updateSplitRatio(tree.children[1], splitLeftFirstSessionId, ratio);
  if (rightResult) return { ...tree, children: [tree.children[0], rightResult] };
  return null;
}

/**
 * Helper: remove a pane node by sessionId, returning its sibling (to collapse the split).
 * Returns the new tree, or null if the sessionId was not found.
 */
function removePaneNode(tree: PaneNode, sessionId: string): PaneNode | null {
  if (tree.type === "terminal") {
    // Cannot remove the root terminal itself from here
    return null;
  }
  // Check if one of the direct children is the target
  if (tree.children[0].type === "terminal" && tree.children[0].sessionId === sessionId) {
    return tree.children[1]; // Return sibling
  }
  if (tree.children[1].type === "terminal" && tree.children[1].sessionId === sessionId) {
    return tree.children[0]; // Return sibling
  }
  // Recurse into children
  const leftResult = removePaneNode(tree.children[0], sessionId);
  if (leftResult) {
    return { ...tree, children: [leftResult, tree.children[1]] };
  }
  const rightResult = removePaneNode(tree.children[1], sessionId);
  if (rightResult) {
    return { ...tree, children: [tree.children[0], rightResult] };
  }
  return null;
}

export const useTerminalStore = create<TerminalState>()(
  persist(
    (set) => ({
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

      addTab: (tab) =>
        set((state) => {
          const newTabs = [
            ...state.tabs.map((t) => ({ ...t, isActive: false })),
            { ...tab, isActive: true },
          ];
          const nextSessionWorkingDirs = {
            ...state.sessionWorkingDirs,
            [tab.id]: state.sessionWorkingDirs[tab.id] ?? tab.workingDir,
          };
          const syncedTabs = refreshTabsWorkingDir(
            newTabs,
            tab.id,
            tab.id,
            nextSessionWorkingDirs
          );
          return {
            tabs: syncedTabs,
            activeTabId: tab.id,
            activePaneSessionId: tab.id,
            sessionWorkingDirs: nextSessionWorkingDirs,
            savedTabs: buildSavedTabs(syncedTabs),
          };
        }),

      removeTab: (id) =>
        set((state) => {
          const removedTab = state.tabs.find((t) => t.id === id);
          const removedSessionIds = removedTab ? collectSessionIds(removedTab.paneTree) : [];
          const remaining = state.tabs.filter((t) => t.id !== id);
          const wasActive = state.activeTabId === id;
          let nextActiveId = state.activeTabId;

          if (wasActive && remaining.length > 0) {
            // Activate the last tab
            nextActiveId = remaining[remaining.length - 1].id;
          } else if (remaining.length === 0) {
            nextActiveId = null;
          }

          const updatedTabs = remaining.map((t) => ({
            ...t,
            isActive: t.id === nextActiveId,
          }));

          // Update activePaneSessionId
          let nextPaneSessionId = state.activePaneSessionId;
          if (wasActive && nextActiveId) {
            const nextTab = updatedTabs.find((t) => t.id === nextActiveId);
            if (nextTab) {
              const sessions = collectSessionIds(nextTab.paneTree);
              nextPaneSessionId = sessions[0] ?? null;
            }
          } else if (remaining.length === 0) {
            nextPaneSessionId = null;
          }

          const nextSessionWorkingDirs = stripSessionWorkingDirs(
            state.sessionWorkingDirs,
            removedSessionIds
          );
          const syncedTabs = refreshTabsWorkingDir(
            updatedTabs,
            nextActiveId,
            nextPaneSessionId,
            nextSessionWorkingDirs
          );

          return {
            tabs: syncedTabs,
            activeTabId: nextActiveId,
            activePaneSessionId: nextPaneSessionId,
            sessionWorkingDirs: nextSessionWorkingDirs,
            savedTabs: buildSavedTabs(syncedTabs),
          };
        }),

      setActiveTab: (id) =>
        set((state) => {
          const targetTab = state.tabs.find((t) => t.id === id);
          let nextPaneSessionId = state.activePaneSessionId;
          if (targetTab) {
            const sessions = collectSessionIds(targetTab.paneTree);
            // Keep current active pane if it belongs to this tab, otherwise pick the first
            if (!sessions.includes(nextPaneSessionId ?? "")) {
              nextPaneSessionId = sessions[0] ?? null;
            }
          }
          const nextTabs = refreshTabsWorkingDir(
            state.tabs.map((t) => ({
              ...t,
              isActive: t.id === id,
            })),
            id,
            nextPaneSessionId,
            state.sessionWorkingDirs
          );
          return {
            tabs: nextTabs,
            activeTabId: id,
            activePaneSessionId: nextPaneSessionId,
            savedTabs: buildSavedTabs(nextTabs),
          };
        }),

      updateTabTitle: (id, title) =>
        set((state) => {
          const newTabs = state.tabs.map((t) =>
            t.id === id ? { ...t, title } : t
          );
          return {
            tabs: newTabs,
            savedTabs: buildSavedTabs(newTabs),
          };
        }),

      updateTabWorkingDir: (sessionId, workingDir) =>
        set((state) => {
          const nextSessionWorkingDirs = {
            ...state.sessionWorkingDirs,
            [sessionId]: workingDir,
          };
          const syncedTabs = refreshTabsWorkingDir(
            state.tabs,
            state.activeTabId,
            state.activePaneSessionId,
            nextSessionWorkingDirs
          );
          return {
            tabs: syncedTabs,
            sessionWorkingDirs: nextSessionWorkingDirs,
            savedTabs: buildSavedTabs(syncedTabs),
          };
        }),

      setSessionWorkingDir: (sessionId, workingDir) =>
        set((state) => {
          const nextSessionWorkingDirs = {
            ...state.sessionWorkingDirs,
            [sessionId]: workingDir,
          };
          const syncedTabs = refreshTabsWorkingDir(
            state.tabs,
            state.activeTabId,
            state.activePaneSessionId,
            nextSessionWorkingDirs
          );
          return {
            tabs: syncedTabs,
            sessionWorkingDirs: nextSessionWorkingDirs,
            savedTabs: buildSavedTabs(syncedTabs),
          };
        }),

      setSessionPromptReady: (sessionId, ready) =>
        set((state) => ({
          sessionPromptReady: { ...state.sessionPromptReady, [sessionId]: ready },
        })),

      setSessionExitCode: (sessionId, exitCode) =>
        set((state) => ({
          sessionLastExitCode: { ...state.sessionLastExitCode, [sessionId]: exitCode },
        })),

      setTheme: (theme) => set({ theme }),

      setFontSize: (fontSize) => set({ fontSize }),

      setFontFamily: (fontFamily) => set({ fontFamily }),

      setScrollbackLines: (scrollbackLines) => set({ scrollbackLines }),

      setCursorStyle: (cursorStyle) => set({ cursorStyle }),

      toggleSidebar: () =>
        set((state) => ({ sidebarOpen: !state.sidebarOpen })),

      toggleAgentPanel: () =>
        set((state) => ({ agentPanelOpen: !state.agentPanelOpen })),

      showSessionsView: () => set({ workspaceView: "sessions" }),

      showSettingsView: () => set({ workspaceView: "settings" }),

      showHistoryView: () => set({ workspaceView: "history" }),

      setActivePaneSessionId: (sessionId) =>
        set((state) => {
          const syncedTabs = refreshTabsWorkingDir(
            state.tabs,
            state.activeTabId,
            sessionId,
            state.sessionWorkingDirs
          );
          return {
            tabs: syncedTabs,
            activePaneSessionId: sessionId,
            savedTabs: buildSavedTabs(syncedTabs),
          };
        }),

      splitPane: (tabId, direction, newSessionId) =>
        set((state) => {
          const currentPaneSessionId = state.activePaneSessionId;
          if (!currentPaneSessionId) return state;

          const nextTabs = state.tabs.map((tab) => {
            if (tab.id !== tabId) return tab;
            const newTree = replacePaneNode(tab.paneTree, currentPaneSessionId, (node) => ({
              type: "split" as const,
              direction,
              children: [node, { type: "terminal" as const, sessionId: newSessionId }],
            }));
            return newTree ? { ...tab, paneTree: newTree } : tab;
          });
          const nextSessionWorkingDirs = {
            ...state.sessionWorkingDirs,
            [newSessionId]:
              state.sessionWorkingDirs[currentPaneSessionId] ??
              state.tabs.find((tab) => tab.id === tabId)?.workingDir ??
              "~",
          };
          const syncedTabs = refreshTabsWorkingDir(
            nextTabs,
            state.activeTabId,
            newSessionId,
            nextSessionWorkingDirs
          );
          return {
            tabs: syncedTabs,
            activePaneSessionId: newSessionId,
            sessionWorkingDirs: nextSessionWorkingDirs,
            savedTabs: buildSavedTabs(syncedTabs),
          };
        }),

      closePane: (tabId, sessionId) =>
        set((state) => {
          const tab = state.tabs.find((t) => t.id === tabId);
          if (!tab) return state;

          // If it's the only pane (root terminal), don't close it
          if (tab.paneTree.type === "terminal" && tab.paneTree.sessionId === sessionId) {
            return state;
          }

          const newTree = removePaneNode(tab.paneTree, sessionId);
          if (!newTree) return state;

          // Find a new active pane session
          const remainingSessions = collectSessionIds(newTree);
          const nextPaneSessionId = remainingSessions.includes(state.activePaneSessionId ?? "")
            ? state.activePaneSessionId
            : remainingSessions[0] ?? null;
          const nextTabs = state.tabs.map((t) =>
            t.id === tabId ? { ...t, paneTree: newTree } : t
          );
          const nextSessionWorkingDirs = stripSessionWorkingDirs(state.sessionWorkingDirs, [sessionId]);
          const syncedTabs = refreshTabsWorkingDir(
            nextTabs,
            state.activeTabId,
            nextPaneSessionId,
            nextSessionWorkingDirs
          );

          return {
            tabs: syncedTabs,
            activePaneSessionId: nextPaneSessionId,
            sessionWorkingDirs: nextSessionWorkingDirs,
            savedTabs: buildSavedTabs(syncedTabs),
          };
        }),

      updatePaneRatio: (tabId, splitLeftFirstSessionId, ratio) =>
        set((state) => {
          const tab = state.tabs.find((t) => t.id === tabId);
          if (!tab || tab.paneTree.type === "terminal") return state;
          const newTree = updateSplitRatio(tab.paneTree, splitLeftFirstSessionId, ratio);
          if (!newTree) return state;
          const nextTabs = state.tabs.map((t) =>
            t.id === tabId ? { ...t, paneTree: newTree } : t
          );
          return {
            tabs: nextTabs,
            savedTabs: buildSavedTabs(nextTabs),
          };
        }),

      moveTab: (fromIndex, toIndex) =>
        set((state) => {
          if (fromIndex === toIndex) return state;
          const nextTabs = [...state.tabs];
          const [moved] = nextTabs.splice(fromIndex, 1);
          nextTabs.splice(toIndex, 0, moved);
          return {
            tabs: nextTabs,
            savedTabs: buildSavedTabs(nextTabs),
          };
        }),

      showToast: (config) =>
        set((state) => ({
          toasts: [
            ...state.toasts,
            {
              ...config,
              id: `${Date.now()}-${Math.random().toString(36).slice(2, 9)}`,
              timestamp: Date.now(),
            },
          ],
        })),

      dismissToast: (id) =>
        set((state) => ({
          toasts: state.toasts.filter((t) => t.id !== id),
        })),

      restoreWorkspace: (tabs, activePaneSessionId, sessionWorkingDirs) =>
        set(() => {
          const activeTabId = tabs.find((tab) => tab.isActive)?.id ?? tabs[0]?.id ?? null;
          const resolvedActivePaneSessionId =
            activePaneSessionId ??
            (activeTabId ? collectSessionIds(tabs.find((tab) => tab.id === activeTabId)!.paneTree)[0] ?? null : null);
          const syncedTabs = refreshTabsWorkingDir(
            tabs,
            activeTabId,
            resolvedActivePaneSessionId,
            sessionWorkingDirs
          );
          return {
            tabs: syncedTabs,
            activeTabId,
            activePaneSessionId: resolvedActivePaneSessionId,
            sessionWorkingDirs,
            savedTabs: buildSavedTabs(syncedTabs),
          };
        }),
    }),
    {
      name: "kartix-terminal-store",
      // Persist UI layout preferences and tab metadata (not PTY sessions).
      // theme, fontSize, fontFamily are sourced from Rust config on launch
      // and are NOT persisted to localStorage.
      partialize: (state) => ({
        sidebarOpen: state.sidebarOpen,
        agentPanelOpen: state.agentPanelOpen,
        workspaceView: state.workspaceView,
        savedTabs: state.savedTabs,
        sessionWorkingDirs: state.sessionWorkingDirs,
      }),
    }
  )
);
