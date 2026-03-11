import { Terminal, Settings, History } from "lucide-react";
import AgentStatus from "../agents/AgentStatus";
import type { WorkspaceView } from "../../stores/terminalStore";

interface SidebarProps {
  isOpen: boolean;
  activeView: WorkspaceView;
  onSelectView: (view: WorkspaceView) => void;
}

function navButtonStyle(isActive: boolean) {
  return {
    color: "var(--text-primary)",
    backgroundColor: isActive ? "var(--bg-hover)" : "transparent",
  };
}

export default function Sidebar({ isOpen, activeView, onSelectView }: SidebarProps) {
  if (!isOpen) return null;

  return (
    <div
      className="flex flex-col h-full w-52 shrink-0"
      style={{
        backgroundColor: "var(--bg-secondary)",
        borderRight: "1px solid var(--border)",
      }}
    >
      {/* Navigation */}
      <nav className="flex flex-col py-2">
        <div
          className="text-[11px] uppercase tracking-wider px-3 py-1"
          style={{ color: "var(--text-secondary)" }}
        >
          Navigation
        </div>
        <button
          onClick={() => onSelectView("sessions")}
          aria-label="Sessions"
          className="flex items-center gap-2 px-3 py-1.5 text-xs text-left transition-colors hover:bg-white/5 cursor-pointer"
          style={navButtonStyle(activeView === "sessions")}
          aria-pressed={activeView === "sessions"}
        >
          <Terminal size={14} aria-hidden="true" />
          <span>Sessions</span>
        </button>
        <button
          onClick={() => onSelectView("settings")}
          aria-label="Settings"
          className="flex items-center gap-2 px-3 py-1.5 text-xs text-left transition-colors hover:bg-white/5 cursor-pointer"
          style={navButtonStyle(activeView === "settings")}
          aria-pressed={activeView === "settings"}
        >
          <Settings size={14} aria-hidden="true" />
          <span>Settings</span>
        </button>
        <button
          onClick={() => onSelectView("history")}
          aria-label="History"
          className="flex items-center gap-2 px-3 py-1.5 text-xs text-left transition-colors hover:bg-white/5 cursor-pointer"
          style={navButtonStyle(activeView === "history")}
          aria-pressed={activeView === "history"}
        >
          <History size={14} aria-hidden="true" />
          <span>History</span>
        </button>
      </nav>

      {/* Divider */}
      <div className="mx-3 my-1" style={{ borderTop: "1px solid var(--border)" }} />

      {/* Agent Status Summary */}
      <AgentStatus />
    </div>
  );
}
