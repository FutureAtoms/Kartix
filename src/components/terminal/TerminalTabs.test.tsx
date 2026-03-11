import { describe, expect, it, vi, beforeEach } from "vitest";
import { render, screen, fireEvent, act } from "@testing-library/react";
import TerminalTabs from "./TerminalTabs";
import { useTerminalStore } from "../../stores/terminalStore";
import ToastContainer from "../layout/Toast";

// Mock Tauri invoke
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn().mockResolvedValue("mock-session-id"),
}));

function resetStore() {
  localStorage.clear();
  useTerminalStore.setState({
    tabs: [],
    activeTabId: null,
    activePaneSessionId: null,
    theme: "dark",
    fontSize: 14,
    fontFamily: "'JetBrains Mono', 'Fira Code', 'Cascadia Code', monospace",
    sidebarOpen: false,
    agentPanelOpen: false,
    workspaceView: "sessions",
    savedTabs: [],
    sessionWorkingDirs: {},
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

describe("TerminalTabs", () => {
  beforeEach(() => {
    resetStore();
  });

  it("renders tabs with correct ARIA roles", () => {
    addTestTabs(2);
    render(<TerminalTabs />);

    const tablist = screen.getByRole("tablist");
    expect(tablist).toBeInTheDocument();

    const tabs = screen.getAllByRole("tab");
    expect(tabs).toHaveLength(2);
  });

  it("marks the active tab with aria-selected=true", () => {
    addTestTabs(2);
    render(<TerminalTabs />);

    const tabs = screen.getAllByRole("tab");
    // Tab 2 is active (last added)
    expect(tabs[0]).toHaveAttribute("aria-selected", "false");
    expect(tabs[1]).toHaveAttribute("aria-selected", "true");
  });

  it("renders close button as a separate accessible button element", () => {
    addTestTabs(2);
    render(<TerminalTabs />);

    // Each tab should have a close button with proper aria-label
    const closeBtn1 = screen.getByLabelText("Close Terminal 1");
    const closeBtn2 = screen.getByLabelText("Close Terminal 2");

    expect(closeBtn1.tagName).toBe("BUTTON");
    expect(closeBtn2.tagName).toBe("BUTTON");

    // Close buttons should NOT be nested inside another button
    expect(closeBtn1.closest("button")).toBe(closeBtn1);
    expect(closeBtn2.closest("button")).toBe(closeBtn2);
  });

  it("close button is a direct child of the tab div, not nested in another button", () => {
    addTestTabs(1);
    render(<TerminalTabs />);

    const closeBtn = screen.getByLabelText("Close Terminal 1");
    const parentTab = closeBtn.parentElement;

    // Parent should be a div with role="tab", not a button
    expect(parentTab?.tagName).toBe("DIV");
    expect(parentTab).toHaveAttribute("role", "tab");
  });

  it("clicking close button calls stopPropagation (does not switch tab)", () => {
    addTestTabs(2);
    render(<TerminalTabs />);

    const closeBtn = screen.getByLabelText("Close Terminal 1");
    const clickEvent = new MouseEvent("click", { bubbles: true });
    const stopPropSpy = vi.spyOn(clickEvent, "stopPropagation");

    fireEvent(closeBtn, clickEvent);
    expect(stopPropSpy).toHaveBeenCalled();
  });

  it("renders new tab button with correct aria-label", () => {
    render(<TerminalTabs />);

    const newTabBtn = screen.getByLabelText("New terminal tab");
    expect(newTabBtn).toBeInTheDocument();
    expect(newTabBtn.tagName).toBe("BUTTON");
  });

  it("uses the highest current terminal suffix for the next tab title", async () => {
    const store = useTerminalStore.getState();
    store.addTab({
      id: "tab-1",
      title: "Terminal 1",
      isActive: true,
      workingDir: "~",
      paneTree: { type: "terminal", sessionId: "tab-1" },
    });
    store.addTab({
      id: "tab-3",
      title: "Terminal 3",
      isActive: true,
      workingDir: "~",
      paneTree: { type: "terminal", sessionId: "tab-3" },
    });

    render(<TerminalTabs />);

    await act(async () => {
      fireEvent.click(screen.getByLabelText("New terminal tab"));
      await Promise.resolve();
    });

    const tabs = useTerminalStore.getState().tabs;
    expect(tabs[tabs.length - 1]?.title).toBe("Terminal 4");
  });

  it("keeps the tab open when backend close fails", async () => {
    const { invoke } = await import("@tauri-apps/api/core");
    vi.mocked(invoke).mockRejectedValueOnce({
      code: "session_close_failed",
      message: "child refused to terminate",
    });
    addTestTabs(1);
    render(
      <>
        <TerminalTabs />
        <ToastContainer />
      </>,
    );

    await act(async () => {
      fireEvent.click(screen.getByLabelText("Close Terminal 1"));
      await Promise.resolve();
    });

    expect(useTerminalStore.getState().tabs).toHaveLength(1);
    expect(
      screen.getByText("Couldn't close Terminal 1"),
    ).toBeInTheDocument();
    expect(
      screen.getByText("child refused to terminate"),
    ).toBeInTheDocument();
  });
});
