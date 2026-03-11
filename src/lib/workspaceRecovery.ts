import type { CrashStateSnapshot } from "./tauri";
import type { PaneNode, SavedTabMeta, TerminalTab } from "../stores/terminalStore";
import { collectSessionIds } from "../stores/terminalStore";

function isPaneNode(value: unknown): value is PaneNode {
  if (!value || typeof value !== "object") return false;
  const node = value as Record<string, unknown>;
  if (node.type === "terminal") {
    return typeof node.sessionId === "string";
  }
  if (node.type === "split") {
    return (
      (node.direction === "horizontal" || node.direction === "vertical") &&
      Array.isArray(node.children) &&
      node.children.length === 2 &&
      isPaneNode(node.children[0]) &&
      isPaneNode(node.children[1])
    );
  }
  return false;
}

/** Walk a restored pane tree and fill missing `ratio` fields with 0.5. */
export function migratePaneTreeRatios(node: PaneNode): PaneNode {
  if (node.type === "terminal") return node;
  return {
    ...node,
    ratio: node.ratio ?? 0.5,
    children: [
      migratePaneTreeRatios(node.children[0]),
      migratePaneTreeRatios(node.children[1]),
    ],
  };
}

export function serializePaneTree(node: PaneNode): string {
  return JSON.stringify(node);
}

export function deserializePaneTree(
  serialized: string | null | undefined,
  fallbackSessionId: string
): PaneNode {
  if (!serialized) {
    return { type: "terminal", sessionId: fallbackSessionId };
  }

  try {
    const parsed = JSON.parse(serialized);
    return isPaneNode(parsed) ? migratePaneTreeRatios(parsed) : { type: "terminal", sessionId: fallbackSessionId };
  } catch {
    return { type: "terminal", sessionId: fallbackSessionId };
  }
}

export function buildCrashStateSnapshot(
  tabs: TerminalTab[],
  sessionWorkingDirs: Record<string, string>,
  activePaneSessionId: string | null = null,
  timestamp = new Date().toISOString(),
  scrollbackBySession: Record<string, string> = {}
): CrashStateSnapshot {
  const activeSessionIds = new Set(tabs.flatMap((tab) => collectSessionIds(tab.paneTree)));
  const workingDirs = Object.fromEntries(
    Object.entries(sessionWorkingDirs).filter(([sessionId]) => activeSessionIds.has(sessionId))
  );
  const filteredScrollback = Object.fromEntries(
    Object.entries(scrollbackBySession).filter(
      ([sessionId, scrollback]) => activeSessionIds.has(sessionId) && scrollback.length > 0
    )
  );

  const snapshot: CrashStateSnapshot = {
    tabLayouts: tabs.map((tab, index) => ({
      tabId: tab.id,
      title: tab.title,
      position: index,
      splitLayout: serializePaneTree(tab.paneTree),
      isActive: tab.isActive,
    })),
    workingDirs,
    timestamp,
  };

  if (activePaneSessionId && activeSessionIds.has(activePaneSessionId)) {
    snapshot.activePaneSessionId = activePaneSessionId;
  }

  if (Object.keys(filteredScrollback).length > 0) {
    snapshot.scrollbackBySession = filteredScrollback;
  }

  return snapshot;
}

export function savedTabsFromCrashState(snapshot: CrashStateSnapshot): SavedTabMeta[] {
  return [...snapshot.tabLayouts]
    .sort((left, right) => left.position - right.position)
    .map((layout) => {
      const paneTree = migratePaneTreeRatios(deserializePaneTree(layout.splitLayout ?? null, layout.tabId));
      const firstSessionId = collectSessionIds(paneTree)[0];
      return {
        title: layout.title ?? "Terminal",
        workingDir: (firstSessionId && snapshot.workingDirs[firstSessionId]) ?? "~",
        paneTree,
        isActive: layout.isActive,
      };
    });
}

export interface RestoredWorkspace {
  tabs: TerminalTab[];
  activePaneSessionId: string | null;
  sessionWorkingDirs: Record<string, string>;
  recoveredScrollbackBySession: Record<string, string>;
}

type CreateSession = (workingDir?: string) => Promise<string>;

async function recreatePaneTree(
  node: PaneNode,
  workingDirs: Record<string, string>,
  createSession: CreateSession,
  scrollbackBySession: Record<string, string>,
  activePaneSessionIdToRestore: string | null
): Promise<{
  paneTree: PaneNode;
  sessionWorkingDirs: Record<string, string>;
  recoveredScrollbackBySession: Record<string, string>;
  restoredActivePaneSessionId: string | null;
}> {
  if (node.type === "terminal") {
    const workingDir = workingDirs[node.sessionId] ?? "~";
    const newSessionId = await createSession(workingDir === "~" ? undefined : workingDir);
    return {
      paneTree: { type: "terminal", sessionId: newSessionId },
      sessionWorkingDirs: { [newSessionId]: workingDir },
      recoveredScrollbackBySession: scrollbackBySession[node.sessionId]
        ? { [newSessionId]: scrollbackBySession[node.sessionId] }
        : {},
      restoredActivePaneSessionId:
        node.sessionId === activePaneSessionIdToRestore ? newSessionId : null,
    };
  }

  const left = await recreatePaneTree(
    node.children[0],
    workingDirs,
    createSession,
    scrollbackBySession,
    activePaneSessionIdToRestore
  );
  const right = await recreatePaneTree(
    node.children[1],
    workingDirs,
    createSession,
    scrollbackBySession,
    activePaneSessionIdToRestore
  );

  return {
    paneTree: {
      type: "split",
      direction: node.direction,
      children: [left.paneTree, right.paneTree],
    },
    sessionWorkingDirs: {
      ...left.sessionWorkingDirs,
      ...right.sessionWorkingDirs,
    },
    recoveredScrollbackBySession: {
      ...left.recoveredScrollbackBySession,
      ...right.recoveredScrollbackBySession,
    },
    restoredActivePaneSessionId:
      left.restoredActivePaneSessionId ?? right.restoredActivePaneSessionId,
  };
}

export async function recreateWorkspaceFromSavedTabs(
  savedTabs: SavedTabMeta[],
  sessionWorkingDirs: Record<string, string>,
  createSession: CreateSession,
  scrollbackBySession: Record<string, string> = {},
  activePaneSessionIdToRestore: string | null = null
): Promise<RestoredWorkspace> {
  const tabs: TerminalTab[] = [];
  const restoredWorkingDirs: Record<string, string> = {};
  const recoveredScrollbackBySession: Record<string, string> = {};
  let restoredActivePaneSessionId: string | null = null;

  for (const savedTab of savedTabs) {
    const restored = await recreatePaneTree(
      savedTab.paneTree,
      sessionWorkingDirs,
      createSession,
      scrollbackBySession,
      savedTab.isActive ? activePaneSessionIdToRestore : null
    );
    Object.assign(restoredWorkingDirs, restored.sessionWorkingDirs);
    Object.assign(recoveredScrollbackBySession, restored.recoveredScrollbackBySession);
    if (savedTab.isActive && restored.restoredActivePaneSessionId) {
      restoredActivePaneSessionId = restored.restoredActivePaneSessionId;
    }

    const sessionIds = collectSessionIds(restored.paneTree);
    const tabId = sessionIds[0];
    if (!tabId) continue;

    tabs.push({
      id: tabId,
      title: savedTab.title,
      isActive: savedTab.isActive,
      workingDir: restoredWorkingDirs[tabId] ?? savedTab.workingDir,
      paneTree: restored.paneTree,
    });
  }

  const activeTab = tabs.find((tab) => tab.isActive) ?? tabs[0] ?? null;
  const activePaneSessionId =
    activeTab &&
    restoredActivePaneSessionId &&
    collectSessionIds(activeTab.paneTree).includes(restoredActivePaneSessionId)
      ? restoredActivePaneSessionId
      : activeTab
        ? collectSessionIds(activeTab.paneTree)[0] ?? null
        : null;

  return {
    tabs,
    activePaneSessionId,
    sessionWorkingDirs: restoredWorkingDirs,
    recoveredScrollbackBySession,
  };
}
