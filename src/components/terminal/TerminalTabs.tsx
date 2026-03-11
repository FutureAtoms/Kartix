import { useCallback, useRef, useState } from "react";
import { Plus, X } from "lucide-react";
import { useTerminalStore, nextTerminalTitle } from "../../stores/terminalStore";
import { createPty } from "../../lib/tauri";
import ContextMenu, { type ContextMenuItem } from "../ui/ContextMenu";
import { closeTerminalTab, closeTerminalTabs } from "../../lib/tabLifecycle";

interface TerminalTabsProps {
  /** When true, renders in compact overlay (tabs-in-titlebar) style */
  overlay?: boolean;
}

export default function TerminalTabs({ overlay }: TerminalTabsProps = {}) {
  const tabs = useTerminalStore((s) => s.tabs);
  const activeTabId = useTerminalStore((s) => s.activeTabId);
  const addTab = useTerminalStore((s) => s.addTab);
  const setActiveTab = useTerminalStore((s) => s.setActiveTab);
  const showSessionsView = useTerminalStore((s) => s.showSessionsView);
  const moveTab = useTerminalStore((s) => s.moveTab);
  const splitPane = useTerminalStore((s) => s.splitPane);
  const updateTabTitle = useTerminalStore((s) => s.updateTabTitle);
  const tabRefs = useRef<Map<string, HTMLDivElement>>(new Map());

  const [dragOverIndex, setDragOverIndex] = useState<number | null>(null);
  const [dragFromIndex, setDragFromIndex] = useState<number | null>(null);
  const [contextMenu, setContextMenu] = useState<{
    x: number;
    y: number;
    tabId: string;
    tabIndex: number;
  } | null>(null);

  const handleNewTab = useCallback(async () => {
    try {
      showSessionsView();
      const sessionId = await createPty();
      const store = useTerminalStore.getState();
      addTab({
        id: sessionId,
        title: nextTerminalTitle(store.tabs),
        isActive: true,
        workingDir: "~",
        paneTree: { type: "terminal", sessionId },
      });
    } catch (err) {
      console.error("Failed to create new PTY session:", err);
    }
  }, [addTab, showSessionsView]);

  const handleCloseTab = useCallback(
    async (e: React.MouseEvent, tabId: string) => {
      e.stopPropagation();
      showSessionsView();
      const closed = await closeTerminalTab(tabId);
      if (!closed) {
        return;
      }

      requestAnimationFrame(() => {
        const nextActiveId = useTerminalStore.getState().activeTabId;
        if (nextActiveId) {
          tabRefs.current.get(nextActiveId)?.focus();
        }
      });
    },
    [showSessionsView]
  );

  const handleSelectTab = useCallback(
    (tabId: string) => {
      showSessionsView();
      setActiveTab(tabId);
    },
    [setActiveTab, showSessionsView]
  );

  const handleTabKeyDown = useCallback(
    (e: React.KeyboardEvent, tabId: string) => {
      const currentIndex = tabs.findIndex((t) => t.id === tabId);
      if (currentIndex === -1) return;

      let targetIndex: number | null = null;

      switch (e.key) {
        case "ArrowLeft":
          e.preventDefault();
          targetIndex = currentIndex > 0 ? currentIndex - 1 : tabs.length - 1;
          break;
        case "ArrowRight":
          e.preventDefault();
          targetIndex = currentIndex < tabs.length - 1 ? currentIndex + 1 : 0;
          break;
        case "Home":
          e.preventDefault();
          targetIndex = 0;
          break;
        case "End":
          e.preventDefault();
          targetIndex = tabs.length - 1;
          break;
        default:
          return;
      }

      if (targetIndex !== null && tabs[targetIndex]) {
        const targetTab = tabs[targetIndex];
        handleSelectTab(targetTab.id);
        tabRefs.current.get(targetTab.id)?.focus();
      }
    },
    [tabs, handleSelectTab]
  );

  // Drag-and-drop handlers
  const handleDragStart = useCallback((e: React.DragEvent, index: number) => {
    setDragFromIndex(index);
    e.dataTransfer.effectAllowed = "move";
    e.dataTransfer.setData("text/plain", String(index));
  }, []);

  const handleDragOver = useCallback((e: React.DragEvent, index: number) => {
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
    setDragOverIndex(index);
  }, []);

  const handleDrop = useCallback(
    (e: React.DragEvent, toIndex: number) => {
      e.preventDefault();
      const fromIndex = parseInt(e.dataTransfer.getData("text/plain"), 10);
      if (!isNaN(fromIndex) && fromIndex !== toIndex) {
        moveTab(fromIndex, toIndex);
      }
      setDragOverIndex(null);
      setDragFromIndex(null);
    },
    [moveTab]
  );

  const handleDragEnd = useCallback(() => {
    setDragOverIndex(null);
    setDragFromIndex(null);
  }, []);

  // Context menu handler
  const handleContextMenu = useCallback(
    (e: React.MouseEvent, tabId: string, tabIndex: number) => {
      e.preventDefault();
      setContextMenu({ x: e.clientX, y: e.clientY, tabId, tabIndex });
    },
    []
  );

  const closeContextMenu = useCallback(() => {
    setContextMenu(null);
  }, []);

  const contextMenuItems: ContextMenuItem[] = contextMenu
    ? [
        {
          id: "close",
          label: "Close Tab",
          action: async () => {
            showSessionsView();
            await closeTerminalTab(contextMenu.tabId);
          },
        },
        {
          id: "close-others",
          label: "Close Others",
          disabled: tabs.length <= 1,
          action: async () => {
            showSessionsView();
            const tabIdsToClose = tabs
              .filter((tab) => tab.id !== contextMenu.tabId)
              .map((tab) => tab.id);
            await closeTerminalTabs(tabIdsToClose);
            setActiveTab(contextMenu.tabId);
          },
        },
        {
          id: "close-right",
          label: "Close to Right",
          disabled: contextMenu.tabIndex >= tabs.length - 1,
          action: async () => {
            showSessionsView();
            const tabIdsToClose = tabs
              .slice(contextMenu.tabIndex + 1)
              .reverse()
              .map((tab) => tab.id);
            await closeTerminalTabs(tabIdsToClose);
          },
        },
        {
          id: "sep1",
          label: "",
          separator: true,
          action: () => {},
        },
        {
          id: "duplicate",
          label: "Duplicate Tab",
          action: () => {
            showSessionsView();
            createPty()
              .then((sessionId) => {
                const store = useTerminalStore.getState();
                addTab({
                  id: sessionId,
                  title: nextTerminalTitle(store.tabs),
                  isActive: true,
                  workingDir: tabs[contextMenu.tabIndex]?.workingDir ?? "~",
                  paneTree: { type: "terminal", sessionId },
                });
              })
              .catch((err) => {
                console.error("Failed to duplicate tab:", err);
              });
          },
        },
        {
          id: "rename",
          label: "Rename",
          action: () => {
            const tab = tabs[contextMenu.tabIndex];
            if (!tab) return;
            const newTitle = window.prompt("Tab name:", tab.title);
            if (newTitle && newTitle.trim()) {
              updateTabTitle(tab.id, newTitle.trim());
            }
          },
        },
        {
          id: "sep2",
          label: "",
          separator: true,
          action: () => {},
        },
        {
          id: "split-right",
          label: "Split Right",
          action: () => {
            showSessionsView();
            createPty()
              .then((newSessionId) => {
                splitPane(contextMenu.tabId, "horizontal", newSessionId);
              })
              .catch((err) => {
                console.error("Failed to create PTY for split:", err);
              });
          },
        },
        {
          id: "split-down",
          label: "Split Down",
          action: () => {
            showSessionsView();
            createPty()
              .then((newSessionId) => {
                splitPane(contextMenu.tabId, "vertical", newSessionId);
              })
              .catch((err) => {
                console.error("Failed to create PTY for split:", err);
              });
          },
        },
      ]
    : [];

  return (
    <div
      className={`flex items-center select-none ${overlay ? "h-full" : "h-9"}`}
      style={
        overlay
          ? {}
          : {
              backgroundColor: "var(--bg-secondary)",
              borderBottom: "1px solid var(--border)",
            }
      }
    >
      <div className="flex flex-1 items-center overflow-x-auto min-w-0" role="tablist">
        {tabs.map((tab, index) => {
          const isActive = tab.id === activeTabId;
          return (
            <div
              key={tab.id}
              ref={(el) => {
                if (el) {
                  tabRefs.current.set(tab.id, el);
                } else {
                  tabRefs.current.delete(tab.id);
                }
              }}
              role="tab"
              id={`tab-${tab.id}`}
              aria-selected={isActive}
              tabIndex={isActive ? 0 : -1}
              onClick={() => handleSelectTab(tab.id)}
              onKeyDown={(e) => handleTabKeyDown(e, tab.id)}
              onContextMenu={(e) => handleContextMenu(e, tab.id, index)}
              draggable
              onDragStart={(e) => handleDragStart(e, index)}
              onDragOver={(e) => handleDragOver(e, index)}
              onDrop={(e) => handleDrop(e, index)}
              onDragEnd={handleDragEnd}
              className="flex items-center gap-1.5 px-3 h-9 text-xs whitespace-nowrap border-r transition-colors duration-150 cursor-pointer relative focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)]"
              style={{
                backgroundColor: isActive
                  ? "var(--bg-primary)"
                  : "transparent",
                color: isActive
                  ? "var(--text-primary)"
                  : "var(--text-secondary)",
                borderColor: "var(--border)",
                borderTop: isActive
                  ? "2px solid var(--accent)"
                  : "2px solid transparent",
                opacity: dragFromIndex === index ? 0.5 : 1,
              }}
            >
              {dragOverIndex === index && dragFromIndex !== index && (
                <div className="tab-drag-indicator" style={{ left: 0 }} />
              )}
              <span className="truncate max-w-[120px]">{tab.title}</span>
              <button
                onClick={(e) => handleCloseTab(e, tab.id)}
                className="ml-1 rounded hover:bg-white/10 w-4 h-4 flex items-center justify-center leading-none cursor-pointer focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)]"
                aria-label={`Close ${tab.title}`}
                tabIndex={-1}
              >
                <X size={11} />
              </button>
            </div>
          );
        })}
      </div>
      <button
        onClick={handleNewTab}
        className="flex items-center justify-center w-9 h-9 transition-colors duration-150 cursor-pointer hover:bg-white/10 focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)]"
        style={{ color: "var(--text-secondary)" }}
        aria-label="New terminal tab"
        title="New terminal tab"
      >
        <Plus size={16} />
      </button>

      {contextMenu && (
        <ContextMenu
          items={contextMenuItems}
          x={contextMenu.x}
          y={contextMenu.y}
          onClose={closeContextMenu}
        />
      )}
    </div>
  );
}
