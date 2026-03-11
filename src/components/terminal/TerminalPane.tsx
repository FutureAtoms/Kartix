import { useEffect, useRef, useCallback, useImperativeHandle, forwardRef } from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { WebglAddon } from "@xterm/addon-webgl";
import { SearchAddon } from "@xterm/addon-search";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { writePty, resizePty, pasteToPty } from "../../lib/tauri";
import { useTerminalStore } from "../../stores/terminalStore";
import {
  consumeRecoveredScrollback,
  registerTerminalScrollbackReader,
} from "../../lib/terminalScrollback";
import "@xterm/xterm/css/xterm.css";

export interface TerminalPaneHandle {
  searchAddon: SearchAddon | null;
}

interface TerminalPaneProps {
  sessionId: string;
  onSearchAddonChange?: (sessionId: string, searchAddon: SearchAddon | null) => void;
}

interface PtyOutputPayload {
  session_id: string;
  data: string; // base64-encoded
}

interface ShellCwdChangePayload {
  session_id: string;
  cwd: string;
}

interface ShellPromptPayload {
  session_id: string;
}

interface ShellCommandStartPayload {
  session_id: string;
}

interface ShellCommandEndPayload {
  session_id: string;
  exit_code: number | null;
}

interface ScrollbackBuffer {
  length: number;
  getLine: (index: number) => { translateToString: (trimRight?: boolean) => string } | undefined;
}

function readTerminalScrollback(terminal: Terminal): string {
  const bufferSet = (terminal as Terminal & {
    buffer?: {
      normal?: ScrollbackBuffer;
      active?: ScrollbackBuffer;
    };
  }).buffer;
  const buffer = bufferSet?.normal ?? bufferSet?.active;
  if (!buffer) {
    return "";
  }

  const lines: string[] = [];

  for (let index = 0; index < buffer.length; index += 1) {
    lines.push(buffer.getLine(index)?.translateToString(true) ?? "");
  }

  while (lines.length > 0 && lines[0] === "") {
    lines.shift();
  }

  while (lines.length > 0 && lines[lines.length - 1] === "") {
    lines.pop();
  }

  return lines.join("\n");
}

export function getXtermTheme(mode: "dark" | "light") {
  if (mode === "light") {
    return {
      background: "#eff1f5",
      foreground: "#4c4f69",
      cursor: "#dc8a78",
      selectionBackground: "#ccd0da",
      black: "#5c5f77",
      red: "#d20f39",
      green: "#40a02b",
      yellow: "#df8e1d",
      blue: "#1e66f5",
      magenta: "#ea76cb",
      cyan: "#179299",
      white: "#acb0be",
      brightBlack: "#6c6f85",
      brightRed: "#d20f39",
      brightGreen: "#40a02b",
      brightYellow: "#df8e1d",
      brightBlue: "#1e66f5",
      brightMagenta: "#ea76cb",
      brightCyan: "#179299",
      brightWhite: "#bcc0cc",
    };
  }
  return {
    background: "#1e1e2e",
    foreground: "#cdd6f4",
    cursor: "#f5e0dc",
    selectionBackground: "#45475a",
    black: "#45475a",
    red: "#f38ba8",
    green: "#a6e3a1",
    yellow: "#f9e2af",
    blue: "#89b4fa",
    magenta: "#f5c2e7",
    cyan: "#94e2d5",
    white: "#bac2de",
    brightBlack: "#585b70",
    brightRed: "#f38ba8",
    brightGreen: "#a6e3a1",
    brightYellow: "#f9e2af",
    brightBlue: "#89b4fa",
    brightMagenta: "#f5c2e7",
    brightCyan: "#94e2d5",
    brightWhite: "#a6adc8",
  };
}

function prefersDarkMode() {
  return typeof window.matchMedia === "function"
    ? window.matchMedia("(prefers-color-scheme: dark)").matches
    : true;
}

function resolveThemeMode(theme: "dark" | "light" | "system"): "dark" | "light" {
  if (theme === "system") {
    return prefersDarkMode() ? "dark" : "light";
  }
  return theme;
}

function formatRecoveredScrollback(scrollback: string): string {
  const normalized = scrollback.replace(/\r\n/g, "\n").replace(/\r/g, "\n");
  if (normalized.length === 0) return "";
  const replay = normalized.replace(/\n/g, "\r\n");
  return replay.endsWith("\r\n") ? replay : `${replay}\r\n`;
}

const TerminalPane = forwardRef<TerminalPaneHandle, TerminalPaneProps>(function TerminalPane(
  { sessionId, onSearchAddonChange },
  ref
) {
  const containerRef = useRef<HTMLDivElement>(null);
  const terminalRef = useRef<Terminal | null>(null);
  const fitAddonRef = useRef<FitAddon | null>(null);
  const searchAddonRef = useRef<SearchAddon | null>(null);
  const resizeTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useImperativeHandle(ref, () => ({
    get searchAddon() {
      return searchAddonRef.current;
    },
  }));

  const fontSize = useTerminalStore((s) => s.fontSize);
  const fontFamily = useTerminalStore((s) => s.fontFamily);
  const theme = useTerminalStore((s) => s.theme);
  const scrollbackLines = useTerminalStore((s) => s.scrollbackLines);
  const cursorStyle = useTerminalStore((s) => s.cursorStyle);

  // Debounced resize handler
  const handleResize = useCallback(() => {
    if (resizeTimeoutRef.current) {
      clearTimeout(resizeTimeoutRef.current);
    }
    resizeTimeoutRef.current = setTimeout(() => {
      const fitAddon = fitAddonRef.current;
      const terminal = terminalRef.current;
      if (fitAddon && terminal) {
        try {
          fitAddon.fit();
          const { cols, rows } = terminal;
          resizePty(sessionId, cols, rows).catch((err) => {
            console.error("Failed to resize PTY:", err);
          });
        } catch {
          // fit() can throw if container has zero dimensions
        }
      }
    }, 100);
  }, [sessionId]);

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    // Create terminal instance
    const resolvedMode = resolveThemeMode(theme);
    const terminal = new Terminal({
      fontSize,
      fontFamily,
      theme: getXtermTheme(resolvedMode),
      cursorBlink: true,
      cursorStyle: (cursorStyle === "underline" ? "underline" : cursorStyle === "bar" ? "bar" : "block") as "block" | "underline" | "bar",
      scrollback: scrollbackLines,
      allowProposedApi: true,
    });

    const fitAddon = new FitAddon();
    terminal.loadAddon(fitAddon);

    const searchAddon = new SearchAddon();
    terminal.loadAddon(searchAddon);
    searchAddonRef.current = searchAddon;
    onSearchAddonChange?.(sessionId, searchAddon);

    terminal.open(container);

    // Try to load WebGL addon for better performance
    try {
      const webglAddon = new WebglAddon();
      webglAddon.onContextLoss(() => {
        webglAddon.dispose();
      });
      terminal.loadAddon(webglAddon);
    } catch {
      console.warn("WebGL addon failed to load, falling back to canvas renderer");
    }

    // Fit terminal to container
    try {
      fitAddon.fit();
    } catch {
      // Container may not have dimensions yet
    }

    terminalRef.current = terminal;
    fitAddonRef.current = fitAddon;

    const unregisterScrollbackReader = registerTerminalScrollbackReader(sessionId, () =>
      readTerminalScrollback(terminal)
    );
    const recoveredScrollback = consumeRecoveredScrollback(sessionId);
    if (recoveredScrollback) {
      const replay = formatRecoveredScrollback(recoveredScrollback);
      if (replay.length > 0) {
        terminal.write(replay);
      }
    }

    // Handle user input -> write to PTY
    const onDataDisposable = terminal.onData((data) => {
      writePty(sessionId, data).catch((err) => {
        console.error("Failed to write to PTY:", err);
      });
    });

    // Handle paste events through the backend paste pipeline
    const handlePaste = async (e: ClipboardEvent) => {
      const clipboardText = e.clipboardData?.getData("text");
      if (!clipboardText) return;
      e.preventDefault();

      try {
        const result = await pasteToPty(sessionId, clipboardText);
        if (result.confirmRequired) {
          const sizeKb = Math.round((result.size ?? 0) / 1024);
          const confirmed = window.confirm(
            `Paste is ${sizeKb} KB. Continue?`
          );
          if (confirmed) {
            await pasteToPty(sessionId, clipboardText, true);
          }
        }
      } catch (err) {
        console.error("Paste failed:", err);
      }
    };
    container.addEventListener("paste", handlePaste);

    // Listen for PTY output from Tauri backend (filtered by session_id)
    // PTY output flows DIRECTLY to xterm.write(), NOT through React state
    let unlisten: UnlistenFn | undefined;
    let unlistenCwd: UnlistenFn | undefined;
    let unlistenPrompt: UnlistenFn | undefined;
    let unlistenCommandStart: UnlistenFn | undefined;
    let unlistenCommandEnd: UnlistenFn | undefined;
    let mounted = true;
    // Listen for session-specific events from the Rust backend.
    // Event names are suffixed with the session ID so each pane only
    // receives data for its own session — no client-side filtering needed.
    const setupListener = async () => {
      const unlistenFn = await listen<PtyOutputPayload>(
        `pty-output-${sessionId}`,
        (event) => {
          try {
            // Decode base64 to Uint8Array to handle binary data correctly
            // (atob() corrupts multi-byte UTF-8 since it produces Latin-1)
            const binaryString = atob(event.payload.data);
            const bytes = new Uint8Array(binaryString.length);
            for (let i = 0; i < binaryString.length; i++) {
              bytes[i] = binaryString.charCodeAt(i);
            }
            terminal.write(bytes);
          } catch {
            // If base64 decoding fails, write raw string
            terminal.write(event.payload.data);
          }
        }
      );

      // Listen for working directory changes (OSC 7 / shell integration)
      const unlistenCwdFn = await listen<ShellCwdChangePayload>(
        `shell-cwd-change-${sessionId}`,
        (event) => {
          useTerminalStore.getState().setSessionWorkingDir(sessionId, event.payload.cwd);
        }
      );

      // Listen for shell prompt events (OSC 133;A — prompt start)
      const unlistenPromptFn = await listen<ShellPromptPayload>(
        `shell-prompt-${sessionId}`,
        (_event) => {
          useTerminalStore.getState().setSessionPromptReady(sessionId, true);
        }
      );

      const unlistenCommandStartFn = await listen<ShellCommandStartPayload>(
        `shell-command-start-${sessionId}`,
        (_event) => {
          useTerminalStore.getState().setSessionPromptReady(sessionId, false);
        }
      );

      // Listen for shell command-end events (OSC 133;D — command finished)
      const unlistenCommandEndFn = await listen<ShellCommandEndPayload>(
        `shell-command-end-${sessionId}`,
        (event) => {
          const store = useTerminalStore.getState();
          store.setSessionExitCode(sessionId, event.payload.exit_code);
          // After a command ends, prompt hasn't appeared yet
          store.setSessionPromptReady(sessionId, false);
        }
      );

      if (mounted) {
        unlisten = unlistenFn;
        unlistenCwd = unlistenCwdFn;
        unlistenPrompt = unlistenPromptFn;
        unlistenCommandStart = unlistenCommandStartFn;
        unlistenCommandEnd = unlistenCommandEndFn;
      } else {
        // Already unmounted, cleanup immediately
        unlistenFn();
        unlistenCwdFn();
        unlistenPromptFn();
        unlistenCommandStartFn();
        unlistenCommandEndFn();
      }
    };
    setupListener();

    // ResizeObserver for auto-fitting
    const resizeObserver = new ResizeObserver(() => {
      handleResize();
    });
    resizeObserver.observe(container);

    // Initial resize notification to backend
    const initialCols = terminal.cols;
    const initialRows = terminal.rows;
    resizePty(sessionId, initialCols, initialRows).catch(() => {
      // PTY may not be ready yet
    });

    // Cleanup
    return () => {
      mounted = false;
      if (resizeTimeoutRef.current) {
        clearTimeout(resizeTimeoutRef.current);
      }
      resizeObserver.disconnect();
      onDataDisposable.dispose();
      container.removeEventListener("paste", handlePaste);
      if (unlisten) {
        unlisten();
      }
      if (unlistenCwd) {
        unlistenCwd();
      }
      if (unlistenPrompt) {
        unlistenPrompt();
      }
      if (unlistenCommandStart) {
        unlistenCommandStart();
      }
      if (unlistenCommandEnd) {
        unlistenCommandEnd();
      }
      unregisterScrollbackReader();
      terminal.dispose();
      terminalRef.current = null;
      fitAddonRef.current = null;
      onSearchAddonChange?.(sessionId, null);
      searchAddonRef.current = null;
    };
  }, [sessionId, fontSize, fontFamily, scrollbackLines, cursorStyle, handleResize, onSearchAddonChange]);

  useEffect(() => {
    const terminal = terminalRef.current;
    if (!terminal) return;

    const applyTheme = () => {
      const terminalWithOptions = terminal as Terminal & {
        options?: { theme?: ReturnType<typeof getXtermTheme> };
      };
      if (!terminalWithOptions.options) {
        return;
      }
      terminalWithOptions.options.theme = getXtermTheme(resolveThemeMode(theme));
    };

    applyTheme();

    if (theme !== "system" || typeof window.matchMedia !== "function") {
      return;
    }

    const mediaQuery = window.matchMedia("(prefers-color-scheme: dark)");
    mediaQuery.addEventListener("change", applyTheme);
    return () => mediaQuery.removeEventListener("change", applyTheme);
  }, [theme]);

  const handleDragOver = useCallback((e: React.DragEvent) => {
    e.preventDefault();
  }, []);

  const handleDrop = useCallback(
    (e: React.DragEvent) => {
      e.preventDefault();
      // Try to extract a file path from the drag event
      const files = e.dataTransfer.files;
      if (files.length > 0) {
        const paths: string[] = [];
        for (let i = 0; i < files.length; i++) {
          const file = files[i];
          // Use the webkitRelativePath or name; Tauri provides the full path via file.path
          const filePath = (file as File & { path?: string }).path || file.name;
          // Shell-escape: wrap in single quotes, escape existing single quotes
          const escaped = "'" + filePath.replace(/'/g, "'\\''") + "'";
          paths.push(escaped);
        }
        const text = paths.join(" ");
        writePty(sessionId, text).catch((err) => {
          console.error("Failed to write dropped path to PTY:", err);
        });
      } else {
        // Fallback: try text/plain or text/uri-list
        const text = e.dataTransfer.getData("text/plain");
        if (text) {
          const escaped = "'" + text.replace(/'/g, "'\\''") + "'";
          writePty(sessionId, escaped).catch((err) => {
            console.error("Failed to write dropped text to PTY:", err);
          });
        }
      }
    },
    [sessionId],
  );

  return (
    <div
      ref={containerRef}
      className="flex-1 min-h-0"
      style={{
        backgroundColor: "var(--bg-primary)",
        padding: "4px",
      }}
      onDragOver={handleDragOver}
      onDrop={handleDrop}
    />
  );
});

export default TerminalPane;
