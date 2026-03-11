import { useCallback, useRef } from "react";
import type { SearchAddon } from "@xterm/addon-search";
import TerminalPane from "./TerminalPane";
import { type PaneNode, collectSessionIds, useTerminalStore } from "../../stores/terminalStore";

interface SplitPaneProps {
  node: PaneNode;
  tabId: string;
  onSearchAddonChange?: (sessionId: string, searchAddon: SearchAddon | null) => void;
}

export default function SplitPane({ node, tabId, onSearchAddonChange }: SplitPaneProps) {
  const activePaneSessionId = useTerminalStore((s) => s.activePaneSessionId);
  const setActivePaneSessionId = useTerminalStore((s) => s.setActivePaneSessionId);
  const updatePaneRatio = useTerminalStore((s) => s.updatePaneRatio);
  const containerRef = useRef<HTMLDivElement>(null);

  const handlePaneFocus = useCallback(
    (sessionId: string) => {
      setActivePaneSessionId(sessionId);
    },
    [setActivePaneSessionId]
  );

  if (node.type === "terminal") {
    const isActive = activePaneSessionId === node.sessionId;
    return (
      <div
        className="flex-1 min-h-0 min-w-0 relative"
        role="tabpanel"
        aria-labelledby={`tab-${node.sessionId}`}
        style={{
          outline: isActive ? "1px solid var(--accent)" : "1px solid transparent",
          outlineOffset: "-1px",
        }}
        onMouseDown={() => handlePaneFocus(node.sessionId)}
      >
        <TerminalPane
          sessionId={node.sessionId}
          onSearchAddonChange={onSearchAddonChange}
        />
      </div>
    );
  }

  // Split node: render two children with a draggable divider
  const isHorizontal = node.direction === "horizontal";
  const ratio = node.ratio ?? 0.5;
  const splitLeftFirstSessionId = collectSessionIds(node.children[0])[0];

  const handleMouseDown = (e: React.MouseEvent) => {
    e.preventDefault();
    const container = containerRef.current;
    if (!container) return;

    const rect = container.getBoundingClientRect();
    const startPos = isHorizontal ? e.clientX : e.clientY;
    const totalSize = isHorizontal ? rect.width : rect.height;
    const startRatio = ratio;

    // Create overlay to prevent iframe/terminal from stealing mouse events
    const overlay = document.createElement("div");
    overlay.style.cssText = "position:fixed;inset:0;z-index:9999;cursor:" +
      (isHorizontal ? "col-resize" : "row-resize");
    document.body.appendChild(overlay);

    const onMouseMove = (moveEvent: MouseEvent) => {
      const currentPos = isHorizontal ? moveEvent.clientX : moveEvent.clientY;
      const delta = currentPos - startPos;
      const newRatio = Math.min(0.9, Math.max(0.1, startRatio + delta / totalSize));
      updatePaneRatio(tabId, splitLeftFirstSessionId, newRatio);
    };

    const onMouseUp = () => {
      document.removeEventListener("mousemove", onMouseMove);
      document.removeEventListener("mouseup", onMouseUp);
      overlay.remove();
    };

    document.addEventListener("mousemove", onMouseMove);
    document.addEventListener("mouseup", onMouseUp);
  };

  const firstBasis = `${ratio * 100}%`;
  const secondBasis = `${(1 - ratio) * 100}%`;

  return (
    <div
      ref={containerRef}
      className={`flex flex-1 min-h-0 min-w-0 ${isHorizontal ? "flex-row" : "flex-col"}`}
    >
      <div
        className="min-h-0 min-w-0 flex"
        style={{ flexBasis: firstBasis, flexGrow: 0, flexShrink: 0 }}
      >
        <SplitPane
          node={node.children[0]}
          tabId={tabId}
          onSearchAddonChange={onSearchAddonChange}
        />
      </div>
      <div
        className="shrink-0 relative group"
        style={{
          backgroundColor: "var(--border)",
          [isHorizontal ? "width" : "height"]: "1px",
          cursor: isHorizontal ? "col-resize" : "row-resize",
        }}
        onMouseDown={handleMouseDown}
        role="separator"
        aria-orientation={isHorizontal ? "vertical" : "horizontal"}
        aria-valuenow={Math.round(ratio * 100)}
        tabIndex={0}
        onKeyDown={(e) => {
          const step = 0.02;
          if (
            (isHorizontal && e.key === "ArrowLeft") ||
            (!isHorizontal && e.key === "ArrowUp")
          ) {
            e.preventDefault();
            updatePaneRatio(tabId, splitLeftFirstSessionId, Math.max(0.1, ratio - step));
          } else if (
            (isHorizontal && e.key === "ArrowRight") ||
            (!isHorizontal && e.key === "ArrowDown")
          ) {
            e.preventDefault();
            updatePaneRatio(tabId, splitLeftFirstSessionId, Math.min(0.9, ratio + step));
          }
        }}
      >
        {/* Invisible hit target for easier grabbing */}
        <div
          className="absolute"
          style={{
            [isHorizontal ? "width" : "height"]: "5px",
            [isHorizontal ? "height" : "width"]: "100%",
            [isHorizontal ? "left" : "top"]: "-2px",
            cursor: isHorizontal ? "col-resize" : "row-resize",
          }}
        />
      </div>
      <div
        className="min-h-0 min-w-0 flex"
        style={{ flexBasis: secondBasis, flexGrow: 0, flexShrink: 0 }}
      >
        <SplitPane
          node={node.children[1]}
          tabId={tabId}
          onSearchAddonChange={onSearchAddonChange}
        />
      </div>
    </div>
  );
}
