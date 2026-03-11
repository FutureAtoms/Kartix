import { render, fireEvent } from "@testing-library/react";
import { beforeEach, describe, expect, it, vi } from "vitest";
import SplitPane from "./SplitPane";
import { type PaneNode, useTerminalStore } from "../../stores/terminalStore";

// Mock Tauri
vi.mock("@tauri-apps/api/core", () => ({
  invoke: vi.fn(),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(() => Promise.resolve(() => {})),
}));

// Mock xterm
vi.mock("@xterm/xterm", () => ({
  Terminal: class MockTerminal {
    cols = 80;
    rows = 24;
    buffer = {
      normal: {
        length: 0,
        getLine: () => undefined,
      },
      active: {
        length: 0,
        getLine: () => undefined,
      },
    };
    open = vi.fn();
    dispose = vi.fn();
    write = vi.fn();
    onData = vi.fn(() => ({ dispose: vi.fn() }));
    loadAddon = vi.fn();
  },
}));
vi.mock("@xterm/addon-fit", () => ({
  FitAddon: class MockFitAddon {
    fit = vi.fn();
  },
}));
vi.mock("@xterm/addon-webgl", () => ({
  WebglAddon: class MockWebglAddon {
    dispose = vi.fn();
    onContextLoss = vi.fn();
  },
}));
vi.mock("@xterm/addon-search", () => ({
  SearchAddon: class MockSearchAddon {},
}));

// ResizeObserver polyfill
globalThis.ResizeObserver = class ResizeObserver {
  observe = vi.fn();
  unobserve = vi.fn();
  disconnect = vi.fn();
};

function resetStore() {
  localStorage.clear();
  useTerminalStore.setState({
    tabs: [
      {
        id: "tab-1",
        title: "Terminal 1",
        isActive: true,
        workingDir: "~",
        paneTree: { type: "terminal", sessionId: "pane-1" },
      },
    ],
    activeTabId: "tab-1",
    activePaneSessionId: "pane-1",
    theme: "dark",
    fontSize: 14,
    fontFamily: "'JetBrains Mono', 'Fira Code', 'Cascadia Code', monospace",
    sidebarOpen: false,
    agentPanelOpen: false,
    workspaceView: "sessions",
    savedTabs: [],
    sessionWorkingDirs: {},
    sessionPromptReady: {},
    sessionLastExitCode: {},
  });
}

describe("SplitPane", () => {
  beforeEach(() => {
    resetStore();
  });

  it("renders a single terminal pane for a terminal-type node", () => {
    const node: PaneNode = { type: "terminal", sessionId: "pane-1" };

    const { container } = render(
      <SplitPane node={node} tabId="tab-1" />
    );

    // Should render a wrapper div with flex-1 class containing the TerminalPane
    const wrapper = container.firstElementChild as HTMLElement;
    expect(wrapper).toBeInTheDocument();
    expect(wrapper.className).toContain("flex-1");
    expect(wrapper.className).toContain("min-h-0");
    expect(wrapper.className).toContain("min-w-0");
  });

  it("active pane gets accent outline, inactive gets transparent outline", () => {
    // pane-1 is active in the store
    const activeNode: PaneNode = { type: "terminal", sessionId: "pane-1" };
    const { container: activeContainer } = render(
      <SplitPane node={activeNode} tabId="tab-1" />
    );
    const activeWrapper = activeContainer.firstElementChild as HTMLElement;
    expect(activeWrapper.style.outline).toBe("1px solid var(--accent)");

    // pane-2 is not active
    const inactiveNode: PaneNode = { type: "terminal", sessionId: "pane-2" };
    const { container: inactiveContainer } = render(
      <SplitPane node={inactiveNode} tabId="tab-1" />
    );
    const inactiveWrapper = inactiveContainer.firstElementChild as HTMLElement;
    expect(inactiveWrapper.style.outline).toBe("1px solid transparent");
  });

  it("mouseDown on pane sets it as active via setActivePaneSessionId", () => {
    const node: PaneNode = { type: "terminal", sessionId: "pane-2" };

    const { container } = render(
      <SplitPane node={node} tabId="tab-1" />
    );

    const wrapper = container.firstElementChild as HTMLElement;
    fireEvent.mouseDown(wrapper);

    expect(useTerminalStore.getState().activePaneSessionId).toBe("pane-2");
  });

  it("renders horizontal split with two children and a divider", () => {
    const node: PaneNode = {
      type: "split",
      direction: "horizontal",
      children: [
        { type: "terminal", sessionId: "pane-1" },
        { type: "terminal", sessionId: "pane-2" },
      ],
    };

    const { container } = render(
      <SplitPane node={node} tabId="tab-1" />
    );

    const splitContainer = container.firstElementChild as HTMLElement;
    expect(splitContainer.className).toContain("flex-row");
    // Two child SplitPanes + one divider = 3 children
    expect(splitContainer.children).toHaveLength(3);
  });

  it("renders vertical split with flex-col layout", () => {
    const node: PaneNode = {
      type: "split",
      direction: "vertical",
      children: [
        { type: "terminal", sessionId: "pane-1" },
        { type: "terminal", sessionId: "pane-2" },
      ],
    };

    const { container } = render(
      <SplitPane node={node} tabId="tab-1" />
    );

    const splitContainer = container.firstElementChild as HTMLElement;
    expect(splitContainer.className).toContain("flex-col");
    expect(splitContainer.className).not.toContain("flex-row");
  });

  it("horizontal split divider has width:1px, vertical has height:1px", () => {
    const horizontalNode: PaneNode = {
      type: "split",
      direction: "horizontal",
      children: [
        { type: "terminal", sessionId: "pane-1" },
        { type: "terminal", sessionId: "pane-2" },
      ],
    };

    const { container: hContainer } = render(
      <SplitPane node={horizontalNode} tabId="tab-1" />
    );

    const hSplitContainer = hContainer.firstElementChild as HTMLElement;
    const hDivider = hSplitContainer.children[1] as HTMLElement;
    expect(hDivider.style.width).toBe("1px");

    const verticalNode: PaneNode = {
      type: "split",
      direction: "vertical",
      children: [
        { type: "terminal", sessionId: "pane-3" },
        { type: "terminal", sessionId: "pane-4" },
      ],
    };

    const { container: vContainer } = render(
      <SplitPane node={verticalNode} tabId="tab-1" />
    );

    const vSplitContainer = vContainer.firstElementChild as HTMLElement;
    const vDivider = vSplitContainer.children[1] as HTMLElement;
    expect(vDivider.style.height).toBe("1px");
  });

  it("recursively renders nested splits (split containing a split)", () => {
    const node: PaneNode = {
      type: "split",
      direction: "horizontal",
      children: [
        { type: "terminal", sessionId: "pane-1" },
        {
          type: "split",
          direction: "vertical",
          children: [
            { type: "terminal", sessionId: "pane-2" },
            { type: "terminal", sessionId: "pane-3" },
          ],
        },
      ],
    };

    const { container } = render(
      <SplitPane node={node} tabId="tab-1" />
    );

    // Top-level: horizontal split with flex-row
    const topSplit = container.firstElementChild as HTMLElement;
    expect(topSplit.className).toContain("flex-row");
    expect(topSplit.children).toHaveLength(3);

    // The recursive SplitPane for the right child renders a div with flex-col.
    const flexColElements = container.querySelectorAll('[class*="flex-col"]');
    expect(flexColElements.length).toBeGreaterThanOrEqual(1);
  });

  it("passes onSearchAddonChange through to TerminalPane", () => {
    const onSearchAddonChange = vi.fn();
    const node: PaneNode = { type: "terminal", sessionId: "pane-1" };

    render(
      <SplitPane
        node={node}
        tabId="tab-1"
        onSearchAddonChange={onSearchAddonChange}
      />
    );

    // TerminalPane calls onSearchAddonChange during its useEffect setup
    // Since the mock TerminalPane loads a SearchAddon and calls the callback,
    // we verify it was called with the sessionId
    expect(onSearchAddonChange).toHaveBeenCalledWith(
      "pane-1",
      expect.anything()
    );
  });
});
