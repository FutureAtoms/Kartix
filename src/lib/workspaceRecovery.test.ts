import { describe, expect, it } from "vitest";
import {
  buildCrashStateSnapshot,
  deserializePaneTree,
  recreateWorkspaceFromSavedTabs,
  savedTabsFromCrashState,
  serializePaneTree,
} from "./workspaceRecovery";
import type { SavedTabMeta, TerminalTab } from "../stores/terminalStore";

describe("workspaceRecovery", () => {
  it("round-trips a pane tree through JSON serialization", () => {
    const paneTree = {
      type: "split" as const,
      direction: "horizontal" as const,
      children: [
        { type: "terminal" as const, sessionId: "left" },
        { type: "terminal" as const, sessionId: "right" },
      ] as [{ type: "terminal"; sessionId: string }, { type: "terminal"; sessionId: string }],
    };

    expect(deserializePaneTree(serializePaneTree(paneTree), "fallback")).toEqual({
      ...paneTree,
      ratio: 0.5,
    });
  });

  it("builds crash snapshots with titles, active state, and filtered working dirs", () => {
    const tabs: TerminalTab[] = [
      {
        id: "tab-1",
        title: "Terminal 1",
        isActive: true,
        workingDir: "/tmp/project",
        paneTree: { type: "terminal", sessionId: "tab-1" },
      },
    ];

    const snapshot = buildCrashStateSnapshot(
      tabs,
      { "tab-1": "/tmp/project", unused: "/tmp/ignore" },
      "tab-1",
      "2026-03-10T10:00:00Z",
      { "tab-1": "$ pwd\n/tmp/project", unused: "ignore me" }
    );

    expect(snapshot.tabLayouts).toEqual([
      {
        tabId: "tab-1",
        title: "Terminal 1",
        position: 0,
        splitLayout: "{\"type\":\"terminal\",\"sessionId\":\"tab-1\"}",
        isActive: true,
      },
    ]);
    expect(snapshot.activePaneSessionId).toBe("tab-1");
    expect(snapshot.workingDirs).toEqual({ "tab-1": "/tmp/project" });
    expect(snapshot.scrollbackBySession).toEqual({ "tab-1": "$ pwd\n/tmp/project" });
  });

  it("recreates a split workspace with fresh PTY ids while preserving saved cwd state", async () => {
    const savedTabs: SavedTabMeta[] = [
      {
        title: "Terminal 2",
        workingDir: "/tmp/root",
        isActive: true,
        paneTree: {
          type: "split",
          direction: "vertical",
          children: [
            { type: "terminal", sessionId: "old-left" },
            { type: "terminal", sessionId: "old-right" },
          ],
        },
      },
    ];

    let nextId = 1;
    const restored = await recreateWorkspaceFromSavedTabs(
      savedTabs,
      {
        "old-left": "/tmp/root",
        "old-right": "/tmp/right",
      },
      async () => `new-${nextId++}`
    );

    expect(restored.tabs).toHaveLength(1);
    expect(restored.tabs[0].title).toBe("Terminal 2");
    expect(restored.tabs[0].paneTree).toEqual({
      type: "split",
      direction: "vertical",
      children: [
        { type: "terminal", sessionId: "new-1" },
        { type: "terminal", sessionId: "new-2" },
      ],
    });
    expect(restored.sessionWorkingDirs).toEqual({
      "new-1": "/tmp/root",
      "new-2": "/tmp/right",
    });
    expect(restored.recoveredScrollbackBySession).toEqual({});
    expect(restored.activePaneSessionId).toBe("new-1");
  });

  it("remaps recovered scrollback onto fresh session ids during restore", async () => {
    const savedTabs: SavedTabMeta[] = [
      {
        title: "Terminal 3",
        workingDir: "/tmp/replay",
        isActive: true,
        paneTree: {
          type: "split",
          direction: "horizontal",
          children: [
            { type: "terminal", sessionId: "old-a" },
            { type: "terminal", sessionId: "old-b" },
          ],
        },
      },
    ];

    let nextId = 1;
    const restored = await recreateWorkspaceFromSavedTabs(
      savedTabs,
      {
        "old-a": "/tmp/replay",
        "old-b": "/tmp/other",
      },
      async () => `restored-${nextId++}`,
      {
        "old-a": "left scrollback",
        "old-b": "right scrollback",
      }
    );

    expect(restored.recoveredScrollbackBySession).toEqual({
      "restored-1": "left scrollback",
      "restored-2": "right scrollback",
    });
  });

  it("restores the previously active pane for a recovered split workspace", async () => {
    const savedTabs: SavedTabMeta[] = [
      {
        title: "Terminal 4",
        workingDir: "/tmp/root",
        isActive: true,
        paneTree: {
          type: "split",
          direction: "horizontal",
          children: [
            { type: "terminal", sessionId: "old-left" },
            { type: "terminal", sessionId: "old-right" },
          ],
        },
      },
    ];

    let nextId = 1;
    const restored = await recreateWorkspaceFromSavedTabs(
      savedTabs,
      {
        "old-left": "/tmp/root",
        "old-right": "/tmp/active",
      },
      async () => `restored-${nextId++}`,
      {},
      "old-right"
    );

    expect(restored.activePaneSessionId).toBe("restored-2");
  });

  it("converts crash-state snapshots into saved-tab metadata", () => {
    const savedTabs = savedTabsFromCrashState({
      tabLayouts: [
        {
          tabId: "tab-2",
          title: "Terminal 2",
          position: 1,
          splitLayout: null,
          isActive: false,
        },
        {
          tabId: "tab-1",
          title: "Terminal 1",
          position: 0,
          splitLayout: null,
          isActive: true,
        },
      ],
      workingDirs: {
        "tab-1": "/tmp/one",
        "tab-2": "/tmp/two",
      },
      activePaneSessionId: "tab-1",
      timestamp: "2026-03-10T10:00:00Z",
    });

    expect(savedTabs.map((tab) => tab.title)).toEqual(["Terminal 1", "Terminal 2"]);
    expect(savedTabs[0].workingDir).toBe("/tmp/one");
    expect(savedTabs[0].isActive).toBe(true);
  });
});
