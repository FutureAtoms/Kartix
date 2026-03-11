export interface Command {
  id: string;
  label: string;
  shortcut?: string;
  category: "Terminal" | "View" | "Agent" | "Navigation";
  action: () => void;
}

export function buildCommandRegistry(actions: {
  newTab: () => void;
  closeTab: () => void;
  splitRight: () => void;
  splitDown: () => void;
  toggleSidebar: () => void;
  toggleAgentPanel: () => void;
  showSettings: () => void;
  showSessions: () => void;
  showHistory: () => void;
  toggleSearch: () => void;
  selectTab: (n: number) => void;
}): Command[] {
  return [
    {
      id: "new-tab",
      label: "New Terminal Tab",
      shortcut: "\u2318T",
      category: "Terminal",
      action: actions.newTab,
    },
    {
      id: "close-tab",
      label: "Close Active Tab",
      shortcut: "\u2318W",
      category: "Terminal",
      action: actions.closeTab,
    },
    {
      id: "split-right",
      label: "Split Pane Right",
      shortcut: "\u2318D",
      category: "Terminal",
      action: actions.splitRight,
    },
    {
      id: "split-down",
      label: "Split Pane Down",
      shortcut: "\u2318\u21E7D",
      category: "Terminal",
      action: actions.splitDown,
    },
    {
      id: "find",
      label: "Find in Terminal",
      shortcut: "\u2318F",
      category: "Terminal",
      action: actions.toggleSearch,
    },
    {
      id: "toggle-sidebar",
      label: "Toggle Sidebar",
      shortcut: "\u2318B",
      category: "View",
      action: actions.toggleSidebar,
    },
    {
      id: "toggle-agent-panel",
      label: "Toggle Operator Panel",
      shortcut: "\u2318\u21E7O",
      category: "Agent",
      action: actions.toggleAgentPanel,
    },
    {
      id: "show-settings",
      label: "Open Settings",
      shortcut: "\u2318,",
      category: "Navigation",
      action: actions.showSettings,
    },
    {
      id: "show-sessions",
      label: "Show Sessions",
      shortcut: "\u23180",
      category: "Navigation",
      action: actions.showSessions,
    },
    {
      id: "show-history",
      label: "Show Command History",
      category: "Navigation",
      action: actions.showHistory,
    },
    {
      id: "tab-1",
      label: "Switch to Tab 1",
      shortcut: "\u23181",
      category: "Terminal",
      action: () => actions.selectTab(1),
    },
    {
      id: "tab-2",
      label: "Switch to Tab 2",
      shortcut: "\u23182",
      category: "Terminal",
      action: () => actions.selectTab(2),
    },
    {
      id: "tab-3",
      label: "Switch to Tab 3",
      shortcut: "\u23183",
      category: "Terminal",
      action: () => actions.selectTab(3),
    },
    {
      id: "tab-4",
      label: "Switch to Tab 4",
      shortcut: "\u23184",
      category: "Terminal",
      action: () => actions.selectTab(4),
    },
    {
      id: "tab-5",
      label: "Switch to Tab 5",
      shortcut: "\u23185",
      category: "Terminal",
      action: () => actions.selectTab(5),
    },
  ];
}

export function fuzzyMatch(query: string, label: string): boolean {
  if (!query) return true;
  const lowerQuery = query.toLowerCase();
  const lowerLabel = label.toLowerCase();

  // Simple substring match first
  if (lowerLabel.includes(lowerQuery)) return true;

  // Fuzzy: all chars of query appear in label in order
  let qi = 0;
  for (let li = 0; li < lowerLabel.length && qi < lowerQuery.length; li++) {
    if (lowerLabel[li] === lowerQuery[qi]) {
      qi++;
    }
  }
  return qi === lowerQuery.length;
}
