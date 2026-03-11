import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import SettingsPanel from "./SettingsPanel";
import { useAgentStore } from "../../stores/agentStore";
import { useTerminalStore } from "../../stores/terminalStore";

const invokeMock = vi.fn();

vi.mock("@tauri-apps/api/core", () => ({
  invoke: (...args: unknown[]) => invokeMock(...args),
}));

function resetAgentStore() {
  useAgentStore.setState({
    agents: [
      {
        id: "claude_code_cli",
        name: "Claude Code (CLI)",
        status: "not_found",
        authStatus: "unknown",
      },
      {
        id: "codex_cli",
        name: "Codex CLI",
        status: "detected",
        authStatus: "authenticated",
      },
      {
        id: "gemini_cli",
        name: "Gemini CLI",
        status: "not_found",
        authStatus: "unknown",
      },
    ],
    selectedAgentId: null,
    draftPrompt: "",
    approvalMode: "edit",
    activeRunId: null,
    runs: [],
  });
}

function resetTerminalStore() {
  useTerminalStore.setState({
    tabs: [],
    activeTabId: null,
    activePaneSessionId: null,
    theme: "dark",
    fontSize: 14,
    fontFamily: "monospace",
    scrollbackLines: 5000,
    cursorStyle: "block",
    sidebarOpen: false,
    agentPanelOpen: false,
    workspaceView: "sessions",
    savedTabs: [],
    sessionWorkingDirs: {},
    sessionPromptReady: {},
    sessionLastExitCode: {},
    toasts: [],
  });
}

const DEFAULT_GENERAL_CONFIG = {
  default_shell: null,
  scrollback_lines: 5000,
  cursor_style: "block",
  font_family: "monospace",
  font_size: 14,
  theme: "dark",
  window_decorations: true,
};

function deferred<T>() {
  let resolve!: (value: T | PromiseLike<T>) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((resolvePromise, rejectPromise) => {
    resolve = resolvePromise;
    reject = rejectPromise;
  });
  return { promise, resolve, reject };
}

/** Helper: navigate to the Agents section tab */
function goToAgentsTab() {
  const agentsTab = screen.getByRole("tab", { name: "Agents" });
  fireEvent.click(agentsTab);
}

describe("SettingsPanel", () => {
  beforeEach(() => {
    invokeMock.mockReset();
    localStorage.clear();
    window.__TAURI_INTERNALS__ = {};
    resetAgentStore();
    resetTerminalStore();

    invokeMock.mockImplementation(
      (command: string, args?: { settings?: unknown }) => {
        switch (command) {
          case "get_general_config":
            return Promise.resolve(DEFAULT_GENERAL_CONFIG);
          case "get_agent_settings":
            return Promise.resolve({
              cliPaths: { claude_code_cli: "/opt/homebrew/bin/claude" },
              detectedCliPaths: { codex_cli: "/usr/local/bin/codex" },
              installChecks: {
                codex_cli: {
                  status: "detected",
                  authStatus: "authenticated",
                  version: "codex 0.1.0",
                  path: "/usr/local/bin/codex",
                  discoveryTier: "login_shell_path",
                  checkedAt: "2026-03-11T09:30:00Z",
                },
              },
              bootstrapCompletedAt: "2026-03-11T09:30:00Z",
              defaultProvider: "codex_cli",
              defaultApprovalMode: "review",
            });
          case "save_agent_settings":
            return Promise.resolve(args?.settings);
          case "detect_agents":
            return Promise.resolve([
              {
                id: "claude_code_cli",
                name: "Claude Code (CLI)",
                status: "detected",
                authStatus: "authenticated",
                path: "/opt/homebrew/bin/claude",
              },
              {
                id: "codex_cli",
                name: "Codex CLI",
                status: "detected",
                authStatus: "authenticated",
              },
              {
                id: "gemini_cli",
                name: "Gemini CLI",
                status: "detected_warn",
                authStatus: "unknown",
              },
            ]);
          default:
            return Promise.resolve(null);
        }
      },
    );
  });

  it("loads agent settings into the rendered form", async () => {
    render(<SettingsPanel onClose={vi.fn()} />);

    // Navigate to Agents tab
    goToAgentsTab();

    await waitFor(() => {
      expect(
        screen.getByRole("textbox", {
          name: "Claude Code (CLI) explicit path override",
        }),
      ).toHaveValue("/opt/homebrew/bin/claude");
    });
    expect(
      screen.getByRole("textbox", {
        name: "Codex CLI explicit path override",
      }),
    ).toHaveValue("");
    expect(screen.getByLabelText("Default provider")).toHaveValue("codex_cli");
    expect(screen.getByLabelText("Default operator mode")).toHaveValue(
      "review",
    );
    expect(
      screen.getByText("Effective path: /opt/homebrew/bin/claude"),
    ).toBeInTheDocument();
    expect(
      screen.getByText("Auto-configured path snapshot: /usr/local/bin/codex"),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Install check: Installed / Signed In via Repaired PATH at 2026-03-11T09:30:00Z",
      ),
    ).toBeInTheDocument();
    expect(screen.getAllByText("Signed In")).not.toHaveLength(0);
    expect(screen.getByRole("button", { name: "Save Changes" })).toBeDisabled();
    expect(useAgentStore.getState().approvalMode).toBe("review");
    expect(invokeMock).toHaveBeenCalledWith("detect_agents");
  }, 10_000);

  it("waits for config load before exposing editable override fields", async () => {
    const settingsDeferred = deferred<{
      cliPaths: Record<string, string>;
      defaultProvider: string;
      defaultApprovalMode: "review";
    }>();
    const agentsDeferred = deferred<
      Array<{
        id: string;
        name: string;
        status: string;
        authStatus: string;
      }>
    >();

    invokeMock.mockImplementation((command: string) => {
      switch (command) {
        case "get_general_config":
          return Promise.resolve(DEFAULT_GENERAL_CONFIG);
        case "get_agent_settings":
          return settingsDeferred.promise;
        case "detect_agents":
          return agentsDeferred.promise;
        default:
          return Promise.resolve(null);
      }
    });

    render(<SettingsPanel onClose={vi.fn()} />);

    // Navigate to Agents tab
    goToAgentsTab();

    expect(
      screen.getByText("Loading provider settings..."),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("textbox", {
        name: "Claude Code (CLI) explicit path override",
      }),
    ).not.toBeInTheDocument();

    settingsDeferred.resolve({
      cliPaths: { claude_code_cli: "/opt/homebrew/bin/claude" },
      defaultProvider: "claude_code_cli",
      defaultApprovalMode: "review",
    });
    agentsDeferred.resolve([
      {
        id: "claude_code_cli",
        name: "Claude Code (CLI)",
        status: "detected",
        authStatus: "authenticated",
      },
    ]);

    await waitFor(() => {
      expect(
        screen.getByRole("textbox", {
          name: "Claude Code (CLI) explicit path override",
        }),
      ).toHaveValue("/opt/homebrew/bin/claude");
    });
    expect(
      screen.queryByText("Loading provider settings..."),
    ).not.toBeInTheDocument();
  });

  it("keeps saved overrides editable when provider detection fails during load", async () => {
    invokeMock.mockImplementation((command: string) => {
      switch (command) {
        case "get_general_config":
          return Promise.resolve(DEFAULT_GENERAL_CONFIG);
        case "get_agent_settings":
          return Promise.resolve({
            cliPaths: { claude_code_cli: "/opt/homebrew/bin/claude" },
            defaultProvider: "codex_cli",
            defaultApprovalMode: "review",
          });
        case "detect_agents":
          return Promise.reject(new Error("detector offline"));
        default:
          return Promise.resolve(null);
      }
    });

    render(<SettingsPanel onClose={vi.fn()} />);

    // Navigate to Agents tab
    goToAgentsTab();

    expect(
      await screen.findByRole("textbox", {
        name: "Claude Code (CLI) explicit path override",
      }),
    ).toBeInTheDocument();
    expect(screen.getByLabelText("Default provider")).toHaveValue("codex_cli");
    expect(screen.getByLabelText("Default operator mode")).toHaveValue(
      "review",
    );
    expect(
      screen.getByText(
        "Provider detection refresh failed: detector offline. Existing overrides remain editable.",
      ),
    ).toBeInTheDocument();
    expect(useAgentStore.getState().approvalMode).toBe("review");
  });

  it("saves updated settings and refreshes agent detection", async () => {
    render(<SettingsPanel onClose={vi.fn()} />);

    // Navigate to Agents tab
    goToAgentsTab();

    await waitFor(() => {
      expect(
        screen.getByRole("button", { name: "Save Changes" }),
      ).toBeDisabled();
      expect(
        screen.getByRole("textbox", {
          name: "Claude Code (CLI) explicit path override",
        }),
      ).toHaveValue("/opt/homebrew/bin/claude");
    });

    fireEvent.change(
      screen.getByRole("textbox", {
        name: "Gemini CLI explicit path override",
      }),
      {
        target: { value: "/usr/local/bin/gemini" },
      },
    );
    fireEvent.change(screen.getByLabelText("Default provider"), {
      target: { value: "gemini_cli" },
    });
    fireEvent.change(screen.getByLabelText("Default operator mode"), {
      target: { value: "full_auto" },
    });

    expect(
      screen.getByText(
        "You have unsaved operator settings. Detection and runs still use the last saved config.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Pending change. Save Changes to apply this override to detection and Operator runs.",
      ),
    ).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Save Changes" })).toBeEnabled();

    fireEvent.click(screen.getByText("Save Changes"));

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith(
        "save_agent_settings",
        expect.objectContaining({
          settings: expect.objectContaining({
            cliPaths: expect.objectContaining({
              claude_code_cli: "/opt/homebrew/bin/claude",
              gemini_cli: "/usr/local/bin/gemini",
            }),
            defaultProvider: "gemini_cli",
            defaultApprovalMode: "full_auto",
          }),
        }),
      );
    });

    await screen.findByText(
      "Settings saved. Provider detection now uses these explicit paths first.",
    );
    expect(
      screen.queryByText(
        "You have unsaved operator settings. Detection and runs still use the last saved config.",
      ),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByText(
        "Pending change. Save Changes to apply this override to detection and Operator runs.",
      ),
    ).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Save Changes" })).toBeDisabled();

    expect(invokeMock).toHaveBeenCalledWith("detect_agents");
    expect(useAgentStore.getState().selectedAgentId).toBe("gemini_cli");
    expect(useAgentStore.getState().approvalMode).toBe("full_auto");
    expect(
      useAgentStore
        .getState()
        .agents.find((agent) => agent.id === "claude_code_cli")?.status,
    ).toBe("detected");
  });

  it("keeps saved settings when post-save detection refresh fails", async () => {
    let detectCallCount = 0;
    invokeMock.mockImplementation(
      (command: string, args?: { settings?: unknown }) => {
        switch (command) {
          case "get_general_config":
            return Promise.resolve(DEFAULT_GENERAL_CONFIG);
          case "get_agent_settings":
            return Promise.resolve({
              cliPaths: { claude_code_cli: "/opt/homebrew/bin/claude" },
              defaultProvider: "codex_cli",
              defaultApprovalMode: "review",
            });
          case "save_agent_settings":
            return Promise.resolve(args?.settings);
          case "detect_agents":
            detectCallCount += 1;
            if (detectCallCount === 1) {
              return Promise.resolve([
                {
                  id: "claude_code_cli",
                  name: "Claude Code (CLI)",
                  status: "detected",
                  authStatus: "authenticated",
                  path: "/opt/homebrew/bin/claude",
                },
              ]);
            }
            return Promise.reject(new Error("refresh offline"));
          default:
            return Promise.resolve(null);
        }
      },
    );

    render(<SettingsPanel onClose={vi.fn()} />);

    // Navigate to Agents tab
    goToAgentsTab();

    await waitFor(() => {
      expect(
        screen.getByRole("button", { name: "Save Changes" }),
      ).toBeDisabled();
      expect(
        screen.getByRole("textbox", {
          name: "Claude Code (CLI) explicit path override",
        }),
      ).toHaveValue("/opt/homebrew/bin/claude");
    });

    fireEvent.change(screen.getByLabelText("Default operator mode"), {
      target: { value: "edit" },
    });

    expect(screen.getByRole("button", { name: "Save Changes" })).toBeEnabled();
    fireEvent.click(screen.getByText("Save Changes"));

    expect(
      await screen.findByText(
        "Settings saved. Provider detection will refresh on the next successful check.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Settings saved, but provider detection refresh failed: refresh offline. Existing overrides remain saved.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByRole("textbox", {
        name: "Claude Code (CLI) explicit path override",
      }),
    ).toHaveValue("/opt/homebrew/bin/claude");
  });

  it("disables saving when the current settings could not be loaded", async () => {
    invokeMock.mockImplementation((command: string) => {
      switch (command) {
        case "get_general_config":
          return Promise.resolve(DEFAULT_GENERAL_CONFIG);
        case "get_agent_settings":
          return Promise.reject(new Error("config unreadable"));
        case "detect_agents":
          return Promise.resolve([
            {
              id: "claude_code_cli",
              name: "Claude Code (CLI)",
              status: "detected",
              authStatus: "authenticated",
              path: "/opt/homebrew/bin/claude",
            },
          ]);
        default:
          return Promise.resolve(null);
      }
    });

    render(<SettingsPanel onClose={vi.fn()} />);

    // Navigate to Agents tab
    goToAgentsTab();

    expect(await screen.findByText("config unreadable")).toBeInTheDocument();
    expect(
      screen.getByText(
        "Saving is disabled until Kartix can read the current config from disk.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.getByText(
        "Kartix could not read the current config from disk, so it keeps override editing hidden instead of exposing a form it cannot save honestly.",
      ),
    ).toBeInTheDocument();
    expect(
      screen.queryByRole("textbox", {
        name: "Claude Code (CLI) explicit path override",
      }),
    ).not.toBeInTheDocument();
    expect(
      screen.queryByRole("button", { name: "Save Changes" }),
    ).not.toBeInTheDocument();

    expect(invokeMock).not.toHaveBeenCalledWith(
      "save_agent_settings",
      expect.anything(),
    );
  });

  it("applies terminal config to the runtime store only after save succeeds", async () => {
    invokeMock.mockImplementation((command: string, args?: { config?: unknown }) => {
      switch (command) {
        case "get_general_config":
          return Promise.resolve(DEFAULT_GENERAL_CONFIG);
        case "save_general_config":
          return Promise.resolve(args?.config);
        case "get_agent_settings":
          return Promise.resolve({
            cliPaths: {},
            defaultProvider: "claude_code_cli",
            defaultApprovalMode: "edit",
          });
        case "detect_agents":
          return Promise.resolve([]);
        default:
          return Promise.resolve(null);
      }
    });

    render(<SettingsPanel onClose={vi.fn()} />);

    fireEvent.click(screen.getByRole("tab", { name: "Terminal" }));
    const scrollbackInput = await screen.findByLabelText("Scrollback lines");
    fireEvent.change(scrollbackInput, { target: { value: "6500" } });

    await waitFor(() => {
      expect(invokeMock).toHaveBeenCalledWith(
        "save_general_config",
        expect.objectContaining({
          config: expect.objectContaining({ scrollback_lines: 6500 }),
        }),
      );
    });

    await waitFor(() => {
      expect(useTerminalStore.getState().scrollbackLines).toBe(6500);
    });
    expect(screen.getByLabelText("Scrollback lines")).toHaveValue(6500);
  });

  it("reverts general settings when save_general_config fails", async () => {
    invokeMock.mockImplementation((command: string) => {
      switch (command) {
        case "get_general_config":
          return Promise.resolve(DEFAULT_GENERAL_CONFIG);
        case "save_general_config":
          return Promise.reject(new Error("disk full"));
        case "get_agent_settings":
          return Promise.resolve({
            cliPaths: {},
            defaultProvider: "claude_code_cli",
            defaultApprovalMode: "edit",
          });
        case "detect_agents":
          return Promise.resolve([]);
        default:
          return Promise.resolve(null);
      }
    });

    render(<SettingsPanel onClose={vi.fn()} />);

    fireEvent.click(screen.getByRole("tab", { name: "Terminal" }));
    const scrollbackInput = await screen.findByLabelText("Scrollback lines");
    fireEvent.change(scrollbackInput, { target: { value: "6500" } });

    await waitFor(() => {
      expect(
        screen.getByText(/Failed to save general settings: disk full/),
      ).toBeInTheDocument();
    });
    expect(useTerminalStore.getState().scrollbackLines).toBe(5000);
    expect(screen.getByLabelText("Scrollback lines")).toHaveValue(5000);
  });
});
