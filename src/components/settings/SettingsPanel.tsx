import { useEffect, useMemo, useState, useCallback } from "react";
import { Sun, Moon, Monitor } from "lucide-react";
import Spinner from "../ui/Spinner";
import {
  detectAgents,
  getAgentSettings,
  getGeneralConfig,
  isTauriRuntime,
  saveAgentSettings,
  saveGeneralConfig,
  type AgentInstallCheck,
  type AgentSettings,
  type ApprovalMode,
  type GeneralConfig,
} from "../../lib/tauri";
import { useAgentStore } from "../../stores/agentStore";
import { useTerminalStore } from "../../stores/terminalStore";

type SettingsSection = "appearance" | "terminal" | "agents" | "keybindings";

interface ProviderOption {
  id: string;
  name: string;
  binaryName: string;
}

const CORE_AGENT_SURFACES: readonly ProviderOption[] = [
  { id: "claude_code_cli", name: "Claude Code (CLI)", binaryName: "claude" },
  { id: "codex_cli", name: "Codex CLI", binaryName: "codex" },
  { id: "gemini_cli", name: "Gemini CLI", binaryName: "gemini" },
];

const EMPTY_SETTINGS: AgentSettings = {
  cliPaths: {},
  detectedCliPaths: {},
  installChecks: {},
  bootstrapCompletedAt: null,
  defaultProvider: "claude_code_cli",
  defaultApprovalMode: "edit",
};

const DEFAULT_GENERAL_CONFIG: GeneralConfig = {
  default_shell: null,
  scrollback_lines: 5000,
  cursor_style: "block",
  font_family: "monospace",
  font_size: 14,
  theme: "dark",
  window_decorations: true,
};

const KEYBOARD_SHORTCUTS: { label: string; shortcut: string }[] = [
  { label: "New Terminal Tab", shortcut: "Cmd+T" },
  { label: "Close Active Tab", shortcut: "Cmd+W" },
  { label: "Split Pane Right", shortcut: "Cmd+D" },
  { label: "Split Pane Down", shortcut: "Cmd+Shift+D" },
  { label: "Find in Terminal", shortcut: "Cmd+F" },
  { label: "Toggle Sidebar", shortcut: "Cmd+B" },
  { label: "Toggle Operator Panel", shortcut: "Cmd+Shift+O" },
  { label: "Command Palette", shortcut: "Cmd+Shift+P" },
  { label: "Open Settings", shortcut: "Cmd+," },
  { label: "Show Sessions", shortcut: "Cmd+0" },
  { label: "Switch to Tab 1–9", shortcut: "Cmd+1 … Cmd+9" },
  { label: "Copy", shortcut: "Cmd+C" },
  { label: "Paste", shortcut: "Cmd+V" },
];

function normalizeCliPaths(cliPaths: AgentSettings["cliPaths"]) {
  return Object.fromEntries(
    Object.entries(cliPaths)
      .map(([providerId, value]) => [providerId, value.trim()] as const)
      .filter(([, value]) => value.length > 0)
      .sort(([left], [right]) => left.localeCompare(right)),
  );
}

function normalizeEditableSettings(settings: AgentSettings) {
  return {
    cliPaths: normalizeCliPaths(settings.cliPaths),
    defaultProvider: settings.defaultProvider,
    defaultApprovalMode: settings.defaultApprovalMode,
  };
}

function settingsFingerprint(settings: AgentSettings | null) {
  if (!settings) {
    return null;
  }

  return JSON.stringify(normalizeEditableSettings(settings));
}

function messageFromError(error: unknown, fallback: string) {
  return error instanceof Error ? error.message : fallback;
}

function statusLabel(status: string | undefined) {
  switch (status) {
    case "detected":
      return "Installed";
    case "detected_warn":
      return "Installed with version warning";
    case "version_bad":
      return "Blocked by version";
    case "version_old":
      return "Upgrade required";
    case "not_found":
      return "Not found";
    default:
      return "Unknown";
  }
}

function authLabel(authStatus: string | undefined) {
  switch (authStatus) {
    case "authenticated":
      return "Signed In";
    case "unauthenticated":
      return "Sign-In Required";
    case "unknown":
    default:
      return "Auth Unknown";
  }
}

function discoveryTierLabel(discoveryTier: AgentInstallCheck["discoveryTier"]) {
  switch (discoveryTier) {
    case "bootstrap_snapshot":
      return "Saved bootstrap snapshot";
    case "explicit_path":
      return "Explicit path";
    case "login_shell_path":
      return "Repaired PATH";
    case "known_location_scan":
      return "Known-location scan";
    default:
      return "Unknown source";
  }
}

const SECTION_TABS: { id: SettingsSection; label: string }[] = [
  { id: "appearance", label: "Appearance" },
  { id: "terminal", label: "Terminal" },
  { id: "agents", label: "Agents" },
  { id: "keybindings", label: "Keybindings" },
];

interface SettingsPanelProps {
  onClose: () => void;
}

export default function SettingsPanel({ onClose }: SettingsPanelProps) {
  const agents = useAgentStore((s) => s.agents);
  const selectAgent = useAgentStore((s) => s.selectAgent);
  const setAgents = useAgentStore((s) => s.setAgents);
  const setApprovalMode = useAgentStore((s) => s.setApprovalMode);
  const storeTheme = useTerminalStore((s) => s.theme);
  const tauriRuntime = isTauriRuntime();

  const [activeSection, setActiveSection] =
    useState<SettingsSection>("appearance");

  // Agent settings state
  const [settings, setSettings] = useState<AgentSettings>(EMPTY_SETTINGS);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [saveMessage, setSaveMessage] = useState<string | null>(null);
  const [settingsLoaded, setSettingsLoaded] = useState(false);
  const [savedSettingsSnapshot, setSavedSettingsSnapshot] =
    useState<AgentSettings | null>(null);

  // General config state
  const [generalConfig, setGeneralConfig] = useState<GeneralConfig>(
    DEFAULT_GENERAL_CONFIG,
  );
  const [generalConfigLoaded, setGeneralConfigLoaded] = useState(false);
  const [savingGeneral, setSavingGeneral] = useState(false);
  const [generalSaveError, setGeneralSaveError] = useState<string | null>(null);

  const providerOptions = useMemo(() => {
    const byId = new Map<string, ProviderOption>(
      CORE_AGENT_SURFACES.map((provider) => [provider.id, { ...provider }]),
    );

    for (const agent of agents) {
      const fallback = byId.get(agent.id);
      byId.set(agent.id, {
        id: agent.id,
        name: agent.name,
        binaryName: fallback?.binaryName ?? agent.id,
      });
    }

    return Array.from(byId.values());
  }, [agents]);

  const isDirty =
    settingsLoaded &&
    settingsFingerprint(settings) !==
      settingsFingerprint(savedSettingsSnapshot);
  const showEditableSettings = !tauriRuntime || settingsLoaded;
  const showLoadingState = tauriRuntime && loading && !settingsLoaded;
  const showConfigUnavailableState =
    tauriRuntime && !loading && !settingsLoaded;

  // Load agent settings
  useEffect(() => {
    if (!tauriRuntime) return;

    let cancelled = false;
    setLoading(true);
    setError(null);
    setSettingsLoaded(false);
    Promise.allSettled([getAgentSettings(), detectAgents()])
      .then(([settingsResult, agentsResult]) => {
        if (cancelled) return;
        const loadErrors: string[] = [];

        if (settingsResult.status === "fulfilled") {
          const loadedSettings = {
            ...settingsResult.value,
            cliPaths: normalizeCliPaths(settingsResult.value.cliPaths),
            detectedCliPaths: normalizeCliPaths(
              settingsResult.value.detectedCliPaths ?? {},
            ),
            installChecks: settingsResult.value.installChecks ?? {},
            bootstrapCompletedAt:
              settingsResult.value.bootstrapCompletedAt ?? null,
          };
          setSettings(loadedSettings);
          setSavedSettingsSnapshot(loadedSettings);
          setApprovalMode(loadedSettings.defaultApprovalMode);
          setSettingsLoaded(true);
        } else {
          loadErrors.push(
            messageFromError(settingsResult.reason, "Failed to load settings."),
          );
          setSavedSettingsSnapshot(null);
          setSettingsLoaded(false);
        }

        if (agentsResult.status === "fulfilled") {
          setAgents(agentsResult.value);
        } else {
          loadErrors.push(
            `Provider detection refresh failed: ${messageFromError(
              agentsResult.reason,
              "Failed to detect providers.",
            )}. Existing overrides remain editable.`,
          );
        }

        setError(loadErrors.length > 0 ? loadErrors.join(" ") : null);
      })
      .finally(() => {
        if (cancelled) return;
        setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [setAgents, setApprovalMode, tauriRuntime]);

  // Load general config
  useEffect(() => {
    if (!tauriRuntime) return;
    let cancelled = false;
    getGeneralConfig()
      .then((config) => {
        if (cancelled) return;
        setGeneralConfig(config);
        setGeneralConfigLoaded(true);
      })
      .catch((err) => {
        if (cancelled) return;
        console.error("Failed to load general config:", err);
      });
    return () => {
      cancelled = true;
    };
  }, [tauriRuntime]);

  const persistGeneralConfig = useCallback(
    async (next: GeneralConfig) => {
      if (!tauriRuntime) return;
      const previous = generalConfig;
      setGeneralConfig(next);
      setSavingGeneral(true);
      setGeneralSaveError(null);
      try {
        await saveGeneralConfig(next);
        const store = useTerminalStore.getState();
        store.setTheme(next.theme);
        store.setFontSize(next.font_size);
        store.setFontFamily(next.font_family);
        store.setScrollbackLines(next.scrollback_lines);
        store.setCursorStyle(next.cursor_style);
      } catch (err) {
        setGeneralConfig(previous);
        setGeneralSaveError(
          messageFromError(err, "Failed to save general settings."),
        );
      } finally {
        setSavingGeneral(false);
      }
    },
    [generalConfig, tauriRuntime],
  );

  const handleThemeChange = useCallback(
    (value: "dark" | "light" | "system") => {
      const next = { ...generalConfig, theme: value };
      void persistGeneralConfig(next);
    },
    [generalConfig, persistGeneralConfig],
  );

  const handleWindowDecorationsChange = useCallback(
    (value: boolean) => {
      const next = { ...generalConfig, window_decorations: value };
      void persistGeneralConfig(next);
    },
    [generalConfig, persistGeneralConfig],
  );

  const handleFontSizeChange = useCallback(
    (value: number) => {
      const next = { ...generalConfig, font_size: value };
      void persistGeneralConfig(next);
    },
    [generalConfig, persistGeneralConfig],
  );

  const handleFontFamilyChange = useCallback(
    (value: string) => {
      const next = { ...generalConfig, font_family: value };
      void persistGeneralConfig(next);
    },
    [generalConfig, persistGeneralConfig],
  );

  const handleScrollbackChange = useCallback(
    (value: number) => {
      const next = { ...generalConfig, scrollback_lines: value };
      void persistGeneralConfig(next);
    },
    [generalConfig, persistGeneralConfig],
  );

  const handleCursorStyleChange = useCallback(
    (value: string) => {
      const next = { ...generalConfig, cursor_style: value };
      void persistGeneralConfig(next);
    },
    [generalConfig, persistGeneralConfig],
  );

  const handlePathChange = (providerId: string, value: string) => {
    setSaveMessage(null);
    setSettings((current) => ({
      ...current,
      cliPaths: {
        ...current.cliPaths,
        [providerId]: value,
      },
    }));
  };

  const handleDefaultProviderChange = (value: string) => {
    setSaveMessage(null);
    setSettings((current) => ({
      ...current,
      defaultProvider: value,
    }));
  };

  const handleApprovalModeChange = (value: ApprovalMode) => {
    setSaveMessage(null);
    setSettings((current) => ({
      ...current,
      defaultApprovalMode: value,
    }));
  };

  const handleBrowsePath = useCallback(
    async (providerId: string) => {
      try {
        const { open } = await import("@tauri-apps/plugin-dialog");
        const selected = await open({
          multiple: false,
          title: `Select CLI binary for ${providerId}`,
        });
        if (selected && typeof selected === "string") {
          handlePathChange(providerId, selected);
        }
      } catch (err) {
        console.error("File dialog failed:", err);
      }
    },
    [],
  );

  const handleSave = async () => {
    if (!tauriRuntime) return;
    if (!settingsLoaded) {
      setError(
        "Settings could not be loaded, so Kartix will not overwrite the current config.",
      );
      return;
    }

    setSaving(true);
    setError(null);
    setSaveMessage(null);

    try {
      const nextSettings = normalizeEditableSettings(settings);
      const savedSettingsResponse = await saveAgentSettings(nextSettings);
      const savedSettings = {
        ...savedSettingsResponse,
        cliPaths: normalizeCliPaths(savedSettingsResponse.cliPaths),
        detectedCliPaths: normalizeCliPaths(
          savedSettingsResponse.detectedCliPaths ?? {},
        ),
        installChecks: savedSettingsResponse.installChecks ?? {},
        bootstrapCompletedAt:
          savedSettingsResponse.bootstrapCompletedAt ?? null,
      };
      setSettings(savedSettings);
      setSavedSettingsSnapshot(savedSettings);
      setApprovalMode(savedSettings.defaultApprovalMode);
      selectAgent(savedSettings.defaultProvider);

      try {
        const refreshedAgents = await detectAgents();
        setAgents(refreshedAgents);
        if (
          refreshedAgents.some(
            (agent) => agent.id === savedSettings.defaultProvider,
          )
        ) {
          selectAgent(savedSettings.defaultProvider);
        }
        setSaveMessage(
          "Settings saved. Provider detection now uses these explicit paths first.",
        );
      } catch (refreshError) {
        setError(
          `Settings saved, but provider detection refresh failed: ${messageFromError(
            refreshError,
            "Failed to detect providers.",
          )}. Existing overrides remain saved.`,
        );
        setSaveMessage(
          "Settings saved. Provider detection will refresh on the next successful check.",
        );
      }
    } catch (saveError) {
      setError(messageFromError(saveError, "Failed to save settings."));
    } finally {
      setSaving(false);
    }
  };

  // -----------------------------------------------------------------------
  // Shared styles
  // -----------------------------------------------------------------------
  const inputClasses =
    "w-full rounded px-3 py-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)]";
  const inputStyle = {
    backgroundColor: "var(--bg-primary)",
    border: "1px solid var(--border)",
    color: "var(--text-primary)",
  };

  // -----------------------------------------------------------------------
  // Section renderers
  // -----------------------------------------------------------------------

  function renderAppearanceSection() {
    return (
      <section
        className="rounded-lg border p-4 space-y-6"
        style={{
          borderColor: "var(--border)",
          backgroundColor: "var(--bg-surface)",
        }}
      >
        <div className="space-y-1">
          <div
            className="text-sm font-semibold"
            style={{ color: "var(--text-primary)" }}
          >
            Theme
          </div>
          <div className="text-xs" style={{ color: "var(--text-secondary)" }}>
            Choose dark, light, or follow your operating system preference.
          </div>
        </div>

        <div className="flex flex-wrap gap-3">
          {(
            [
              { value: "dark", icon: Moon, label: "Dark" },
              { value: "light", icon: Sun, label: "Light" },
              { value: "system", icon: Monitor, label: "System" },
            ] as const
          ).map(({ value, icon: Icon, label }) => {
            const active = (generalConfigLoaded ? generalConfig.theme : storeTheme) === value;
            return (
              <button
                key={value}
                onClick={() => handleThemeChange(value)}
                disabled={savingGeneral}
                className="flex items-center gap-2 rounded-md px-4 py-2.5 text-sm font-medium transition-colors disabled:opacity-60"
                style={{
                  backgroundColor: active
                    ? "var(--accent)"
                    : "var(--bg-primary)",
                  color: active ? "var(--bg-primary)" : "var(--text-primary)",
                  border: active
                    ? "1px solid var(--accent)"
                    : "1px solid var(--border)",
                }}
              >
                <Icon size={16} aria-hidden="true" />
                {label}
              </button>
            );
          })}
        </div>

        <div className="space-y-1">
          <div
            className="text-sm font-semibold"
            style={{ color: "var(--text-primary)" }}
          >
            Window decorations
          </div>
          <div className="text-xs" style={{ color: "var(--text-secondary)" }}>
            Show native window title bar and controls.
          </div>
        </div>

        <div className="flex items-center gap-3">
          <button
            onClick={() =>
              handleWindowDecorationsChange(!generalConfig.window_decorations)
            }
            disabled={savingGeneral}
            className="relative inline-flex h-6 w-11 items-center rounded-full transition-colors disabled:opacity-60"
            style={{
              backgroundColor: generalConfig.window_decorations
                ? "var(--accent)"
                : "var(--bg-hover)",
            }}
            role="switch"
            aria-checked={generalConfig.window_decorations}
            aria-label="Toggle window decorations"
          >
            <span
              className="inline-block h-4 w-4 rounded-full transition-transform"
              style={{
                backgroundColor: "var(--bg-primary)",
                transform: generalConfig.window_decorations
                  ? "translateX(22px)"
                  : "translateX(4px)",
              }}
            />
          </button>
          <span className="text-sm" style={{ color: "var(--text-primary)" }}>
            {generalConfig.window_decorations ? "Enabled" : "Disabled"}
          </span>
          <span
            className="ml-2 rounded px-2 py-0.5 text-[11px]"
            style={{
              backgroundColor: "var(--surface-warning)",
              color: "var(--warning)",
            }}
          >
            Restart to apply
          </span>
        </div>

        {savingGeneral && (
          <div className="flex items-center gap-2 text-xs" style={{ color: "var(--text-secondary)" }}>
            <Spinner size={12} /> Saving...
          </div>
        )}

        {generalSaveError && (
          <div
            className="rounded-md px-3 py-3 text-sm"
            style={{
              backgroundColor: "var(--surface-error)",
              border: "1px solid var(--surface-error-border)",
              color: "var(--error)",
            }}
          >
            Failed to save general settings: {generalSaveError}
          </div>
        )}
      </section>
    );
  }

  function renderTerminalSection() {
    return (
      <section
        className="rounded-lg border p-4 space-y-6"
        style={{
          borderColor: "var(--border)",
          backgroundColor: "var(--bg-surface)",
        }}
      >
        <div className="space-y-1">
          <div
            className="text-sm font-semibold"
            style={{ color: "var(--text-primary)" }}
          >
            Terminal preferences
          </div>
          <div className="text-xs" style={{ color: "var(--text-secondary)" }}>
            Adjust font, cursor, and scrollback settings. Changes are saved
            immediately.
          </div>
        </div>

        <div className="grid gap-4 md:grid-cols-2">
          {/* Font size */}
          <div>
            <label
              htmlFor="font-size"
              className="mb-1 block text-[11px]"
              style={{ color: "var(--text-secondary)" }}
            >
              Font size: {generalConfig.font_size}px
            </label>
            <input
              id="font-size"
              type="range"
              min={10}
              max={24}
              step={1}
              value={generalConfig.font_size}
              onChange={(e) => handleFontSizeChange(Number(e.target.value))}
              disabled={savingGeneral}
              className="w-full accent-[var(--accent)]"
            />
            <div
              className="mt-1 flex justify-between text-[11px]"
              style={{ color: "var(--text-secondary)" }}
            >
              <span>10px</span>
              <span>24px</span>
            </div>
          </div>

          {/* Font family */}
          <div>
            <label
              htmlFor="font-family"
              className="mb-1 block text-[11px]"
              style={{ color: "var(--text-secondary)" }}
            >
              Font family
            </label>
            <select
              id="font-family"
              value={generalConfig.font_family}
              onChange={(e) => handleFontFamilyChange(e.target.value)}
              disabled={savingGeneral}
              className={inputClasses}
              style={inputStyle}
            >
              <option value="monospace">monospace (system default)</option>
              <option value="'JetBrains Mono', monospace">JetBrains Mono</option>
              <option value="'Fira Code', monospace">Fira Code</option>
              <option value="'Source Code Pro', monospace">Source Code Pro</option>
              <option value="'Cascadia Code', monospace">Cascadia Code</option>
              <option value="'SF Mono', monospace">SF Mono</option>
              <option value="'Menlo', monospace">Menlo</option>
              <option value="'Consolas', monospace">Consolas</option>
            </select>
          </div>

          {/* Scrollback lines */}
          <div>
            <label
              htmlFor="scrollback-lines"
              className="mb-1 block text-[11px]"
              style={{ color: "var(--text-secondary)" }}
            >
              Scrollback lines
            </label>
            <input
              id="scrollback-lines"
              type="number"
              min={500}
              max={100000}
              step={500}
              value={generalConfig.scrollback_lines}
              onChange={(e) => {
                const val = Number(e.target.value);
                if (!Number.isNaN(val) && val >= 500 && val <= 100000) {
                  handleScrollbackChange(val);
                }
              }}
              disabled={savingGeneral}
              className={inputClasses}
              style={inputStyle}
            />
          </div>

          {/* Cursor style */}
          <div>
            <label
              htmlFor="cursor-style"
              className="mb-1 block text-[11px]"
              style={{ color: "var(--text-secondary)" }}
            >
              Cursor style
            </label>
            <select
              id="cursor-style"
              value={generalConfig.cursor_style}
              onChange={(e) => handleCursorStyleChange(e.target.value)}
              disabled={savingGeneral}
              className={inputClasses}
              style={inputStyle}
            >
              <option value="block">Block</option>
              <option value="underline">Underline</option>
              <option value="bar">Bar</option>
            </select>
          </div>
        </div>

        {savingGeneral && (
          <div className="flex items-center gap-2 text-xs" style={{ color: "var(--text-secondary)" }}>
            <Spinner size={12} /> Saving...
          </div>
        )}

        {generalSaveError && (
          <div
            className="rounded-md px-3 py-3 text-sm"
            style={{
              backgroundColor: "var(--surface-error)",
              border: "1px solid var(--surface-error-border)",
              color: "var(--error)",
            }}
          >
            Failed to save general settings: {generalSaveError}
          </div>
        )}
      </section>
    );
  }

  function renderAgentsSection() {
    return (
      <>
        {!tauriRuntime && (
          <div
            className="rounded-md px-3 py-3 text-sm"
            style={{
              backgroundColor: "var(--surface-warning)",
              border: "1px solid var(--surface-warning-border)",
              color: "var(--warning)",
            }}
          >
            The browser preview can render this panel, but saving Settings
            requires the Tauri desktop runtime.
          </div>
        )}

        {error && (
          <div
            className="rounded-md px-3 py-3 text-sm"
            style={{
              backgroundColor: "var(--surface-error)",
              border: "1px solid var(--surface-error-border)",
              color: "var(--error)",
            }}
          >
            {error}
          </div>
        )}

        {saveMessage && (
          <div
            className="rounded-md px-3 py-3 text-sm"
            style={{
              backgroundColor: "var(--surface-success)",
              border: "1px solid var(--surface-success-border)",
              color: "var(--success)",
            }}
          >
            {saveMessage}
          </div>
        )}

        {isDirty && (
          <div
            className="rounded-md px-3 py-3 text-sm"
            style={{
              backgroundColor: "var(--surface-warning)",
              border: "1px solid var(--surface-warning-border)",
              color: "var(--warning)",
            }}
          >
            You have unsaved operator settings. Detection and runs still use the
            last saved config.
          </div>
        )}

        {!loading && tauriRuntime && !settingsLoaded && (
          <div
            className="rounded-md px-3 py-3 text-sm"
            style={{
              backgroundColor: "var(--surface-warning)",
              border: "1px solid var(--surface-warning-border)",
              color: "var(--warning)",
            }}
          >
            Saving is disabled until Kartix can read the current config from
            disk.
          </div>
        )}

        {showLoadingState && (
          <section
            className="rounded-lg border p-4"
            style={{
              borderColor: "var(--border)",
              backgroundColor: "var(--bg-surface)",
            }}
          >
            <div
              className="text-sm font-semibold"
              style={{ color: "var(--text-primary)" }}
            >
              <span className="flex items-center gap-2">
                <Spinner size={14} /> Loading provider settings...
              </span>
            </div>
            <div
              className="mt-2 text-xs"
              style={{ color: "var(--text-secondary)" }}
            >
              Kartix waits for the on-disk config before exposing editable path
              overrides and operator defaults.
            </div>
          </section>
        )}

        {showConfigUnavailableState && (
          <section
            className="rounded-lg border p-4"
            style={{
              borderColor: "var(--border)",
              backgroundColor: "var(--bg-surface)",
            }}
          >
            <div
              className="text-sm font-semibold"
              style={{ color: "var(--text-primary)" }}
            >
              Settings unavailable
            </div>
            <div
              className="mt-2 text-xs"
              style={{ color: "var(--text-secondary)" }}
            >
              Kartix could not read the current config from disk, so it keeps
              override editing hidden instead of exposing a form it cannot save
              honestly.
            </div>
          </section>
        )}

        {showEditableSettings && (
          <>
            <section
              className="rounded-lg border p-4"
              style={{
                borderColor: "var(--border)",
                backgroundColor: "var(--bg-surface)",
              }}
            >
              <div className="mb-4 space-y-1">
                <div
                  className="text-sm font-semibold"
                  style={{ color: "var(--text-primary)" }}
                >
                  Provider CLI paths
                </div>
                <div
                  className="text-xs"
                  style={{ color: "var(--text-secondary)" }}
                >
                  These values override login-shell PATH repair and
                  known-location scanning for the selected provider only.
                </div>
              </div>

              <div className="space-y-3">
                {providerOptions.map((provider) => {
                  const detectedAgent = agents.find(
                    (agent) => agent.id === provider.id,
                  );
                  const installCheck = settings.installChecks?.[provider.id];
                  const detectedSnapshotPath =
                    settings.detectedCliPaths?.[provider.id] ?? "";
                  const currentOverrideValue =
                    settings.cliPaths[provider.id] ?? "";
                  const savedOverrideValue =
                    savedSettingsSnapshot?.cliPaths[provider.id] ?? "";
                  const overrideDirty =
                    currentOverrideValue.trim() !== savedOverrideValue;
                  const effectivePath =
                    detectedAgent?.path ?? (detectedSnapshotPath || null);

                  return (
                    <div
                      key={provider.id}
                      className="rounded-md border p-3"
                      style={{
                        borderColor: "var(--border)",
                        backgroundColor: "var(--bg-primary)",
                      }}
                    >
                      <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
                        <div>
                          <div
                            className="text-sm font-medium"
                            style={{ color: "var(--text-primary)" }}
                          >
                            {provider.name}
                          </div>
                          <div
                            className="text-[11px]"
                            style={{ color: "var(--text-secondary)" }}
                          >
                            Expected binary: `{provider.binaryName}`
                          </div>
                        </div>
                        <div
                          className="text-right text-[11px]"
                          style={{ color: "var(--text-secondary)" }}
                        >
                          <div>{statusLabel(detectedAgent?.status)}</div>
                          <div>{authLabel(detectedAgent?.authStatus)}</div>
                        </div>
                      </div>

                      <div
                        className="mb-2 text-[11px]"
                        style={{ color: "var(--text-secondary)" }}
                      >
                        Effective path:{" "}
                        {effectivePath ?? "Not currently detected"}
                      </div>

                      {detectedSnapshotPath && (
                        <div
                          className="mb-2 text-[11px]"
                          style={{ color: "var(--text-secondary)" }}
                        >
                          Auto-configured path snapshot: {detectedSnapshotPath}
                        </div>
                      )}

                      {installCheck && (
                        <div
                          className="mb-2 rounded px-2 py-2 text-[11px]"
                          style={{
                            backgroundColor: "var(--surface-info-subtle)",
                            color: "var(--text-secondary)",
                          }}
                        >
                          Install check: {statusLabel(installCheck.status)} /{" "}
                          {authLabel(installCheck.authStatus)}
                          {installCheck.discoveryTier
                            ? ` via ${discoveryTierLabel(installCheck.discoveryTier)}`
                            : ""}
                          {installCheck.checkedAt
                            ? ` at ${installCheck.checkedAt}`
                            : ""}
                        </div>
                      )}

                      <label
                        htmlFor={`${provider.id}-path`}
                        className="mb-1 block text-[11px]"
                        style={{ color: "var(--text-secondary)" }}
                      >
                        Explicit path override
                      </label>
                      <div className="flex gap-2">
                        <input
                          id={`${provider.id}-path`}
                          aria-label={`${provider.name} explicit path override`}
                          title={`${provider.name} explicit path override`}
                          value={currentOverrideValue}
                          onChange={(event) =>
                            handlePathChange(provider.id, event.target.value)
                          }
                          disabled={
                            !tauriRuntime ||
                            loading ||
                            saving ||
                            !settingsLoaded
                          }
                          placeholder={`/absolute/path/to/${provider.binaryName}`}
                          className="flex-1 rounded px-3 py-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)]"
                          style={{
                            backgroundColor: "var(--bg-surface)",
                            border: "1px solid var(--border)",
                            color: "var(--text-primary)",
                          }}
                        />
                        {tauriRuntime && (
                          <button
                            type="button"
                            onClick={() => handleBrowsePath(provider.id)}
                            disabled={loading || saving || !settingsLoaded}
                            className="rounded px-3 py-2 text-xs transition-colors hover:bg-white/10 disabled:opacity-60 disabled:cursor-not-allowed"
                            style={{
                              backgroundColor: "var(--bg-surface)",
                              border: "1px solid var(--border)",
                              color: "var(--text-primary)",
                            }}
                          >
                            Browse...
                          </button>
                        )}
                      </div>
                      {overrideDirty && settingsLoaded && (
                        <div
                          className="mt-2 rounded px-2 py-2 text-[11px]"
                          style={{
                            backgroundColor: "var(--surface-warning)",
                            color: "var(--warning)",
                          }}
                        >
                          Pending change. Save Changes to apply this override to
                          detection and Operator runs.
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
            </section>

            <section
              className="grid gap-4 rounded-lg border p-4 md:grid-cols-2"
              style={{
                borderColor: "var(--border)",
                backgroundColor: "var(--bg-surface)",
              }}
            >
              <div>
                <label
                  htmlFor="default-provider"
                  className="mb-1 block text-[11px]"
                  style={{ color: "var(--text-secondary)" }}
                >
                  Default provider
                </label>
                <select
                  id="default-provider"
                  value={settings.defaultProvider}
                  onChange={(event) =>
                    handleDefaultProviderChange(event.target.value)
                  }
                  disabled={
                    !tauriRuntime || loading || saving || !settingsLoaded
                  }
                  className={inputClasses}
                  style={inputStyle}
                >
                  {providerOptions.map((provider) => (
                    <option key={provider.id} value={provider.id}>
                      {provider.name}
                    </option>
                  ))}
                </select>
              </div>

              <div>
                <label
                  htmlFor="default-approval-mode"
                  className="mb-1 block text-[11px]"
                  style={{ color: "var(--text-secondary)" }}
                >
                  Default operator mode
                </label>
                <select
                  id="default-approval-mode"
                  value={settings.defaultApprovalMode}
                  onChange={(event) =>
                    handleApprovalModeChange(
                      event.target.value as ApprovalMode,
                    )
                  }
                  disabled={
                    !tauriRuntime || loading || saving || !settingsLoaded
                  }
                  className={inputClasses}
                  style={inputStyle}
                >
                  <option value="review">Review</option>
                  <option value="edit">Edit</option>
                  <option value="full_auto">Full Auto</option>
                </select>
              </div>
            </section>

            <div className="flex items-center justify-between gap-3">
              <div
                className="text-xs"
                style={{ color: "var(--text-secondary)" }}
              >
                Save Changes writes `kartix.toml`, updates in-memory detection
                overrides, and refreshes provider detection immediately.
              </div>
              <button
                onClick={handleSave}
                disabled={
                  !tauriRuntime ||
                  loading ||
                  saving ||
                  !settingsLoaded ||
                  !isDirty
                }
                className="rounded px-4 py-2 text-sm font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-60"
                style={{
                  backgroundColor: "var(--accent)",
                  color: "var(--bg-primary)",
                }}
              >
                {saving ? (
                  <span className="flex items-center gap-1.5">
                    <Spinner size={14} /> Saving...
                  </span>
                ) : (
                  "Save Changes"
                )}
              </button>
            </div>
          </>
        )}
      </>
    );
  }

  function renderKeybindingsSection() {
    return (
      <section
        className="rounded-lg border p-4"
        style={{
          borderColor: "var(--border)",
          backgroundColor: "var(--bg-surface)",
        }}
      >
        <div className="mb-4 space-y-1">
          <div
            className="text-sm font-semibold"
            style={{ color: "var(--text-primary)" }}
          >
            Keyboard shortcuts
          </div>
          <div className="text-xs" style={{ color: "var(--text-secondary)" }}>
            Read-only reference of all available shortcuts. On non-macOS
            platforms, replace Cmd with Ctrl.
          </div>
        </div>

        <div
          className="overflow-hidden rounded-md border"
          style={{ borderColor: "var(--border)" }}
        >
          <table className="w-full text-sm">
            <thead>
              <tr
                style={{
                  backgroundColor: "var(--bg-primary)",
                  borderBottom: "1px solid var(--border)",
                }}
              >
                <th
                  className="px-4 py-2 text-left text-[11px] font-medium uppercase tracking-wider"
                  style={{ color: "var(--text-secondary)" }}
                >
                  Action
                </th>
                <th
                  className="px-4 py-2 text-right text-[11px] font-medium uppercase tracking-wider"
                  style={{ color: "var(--text-secondary)" }}
                >
                  Shortcut
                </th>
              </tr>
            </thead>
            <tbody>
              {KEYBOARD_SHORTCUTS.map(({ label, shortcut }, index) => (
                <tr
                  key={label}
                  style={{
                    backgroundColor:
                      index % 2 === 0
                        ? "var(--bg-surface)"
                        : "var(--bg-primary)",
                    borderBottom:
                      index < KEYBOARD_SHORTCUTS.length - 1
                        ? "1px solid var(--border)"
                        : undefined,
                  }}
                >
                  <td
                    className="px-4 py-2"
                    style={{ color: "var(--text-primary)" }}
                  >
                    {label}
                  </td>
                  <td className="px-4 py-2 text-right">
                    <kbd
                      className="rounded px-2 py-0.5 font-mono text-[11px]"
                      style={{
                        backgroundColor: "var(--bg-primary)",
                        border: "1px solid var(--border)",
                        color: "var(--text-secondary)",
                      }}
                    >
                      {shortcut}
                    </kbd>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
    );
  }

  return (
    <div
      className="flex flex-col flex-1 min-h-0 overflow-y-auto"
      style={{ backgroundColor: "var(--bg-primary)" }}
    >
      <div className="mx-auto flex w-full max-w-4xl flex-col gap-4 px-6 py-6">
        <div className="flex items-start justify-between gap-4">
          <div className="space-y-1">
            <div
              className="text-[11px] uppercase tracking-[0.24em]"
              style={{ color: "var(--text-secondary)" }}
            >
              Settings
            </div>
            <h2
              className="text-xl font-semibold"
              style={{ color: "var(--text-primary)" }}
            >
              Configuration
            </h2>
            <p
              className="max-w-2xl text-sm"
              style={{ color: "var(--text-secondary)" }}
            >
              Manage appearance, terminal preferences, agent providers, and
              keyboard shortcuts.
            </p>
          </div>
          <button
            onClick={onClose}
            aria-label="Back to Sessions"
            className="rounded px-3 py-2 text-xs transition-colors hover:bg-white/10"
            style={{
              backgroundColor: "var(--bg-surface)",
              border: "1px solid var(--border)",
              color: "var(--text-primary)",
            }}
          >
            Back to Sessions
          </button>
        </div>

        {/* Section tabs */}
        <nav
          className="flex gap-1 rounded-lg p-1"
          style={{ backgroundColor: "var(--bg-surface)" }}
          aria-label="Settings sections"
        >
          {SECTION_TABS.map(({ id, label }) => {
            const active = activeSection === id;
            return (
              <button
                key={id}
                onClick={() => setActiveSection(id)}
                className="rounded-md px-4 py-2 text-sm font-medium transition-colors"
                style={{
                  backgroundColor: active
                    ? "var(--bg-primary)"
                    : "transparent",
                  color: active
                    ? "var(--text-primary)"
                    : "var(--text-secondary)",
                  boxShadow: active
                    ? "0 1px 3px rgba(0,0,0,0.12)"
                    : undefined,
                }}
                aria-selected={active}
                role="tab"
              >
                {label}
              </button>
            );
          })}
        </nav>

        {/* Section content */}
        {activeSection === "appearance" && renderAppearanceSection()}
        {activeSection === "terminal" && renderTerminalSection()}
        {activeSection === "agents" && renderAgentsSection()}
        {activeSection === "keybindings" && renderKeybindingsSection()}
      </div>
    </div>
  );
}
