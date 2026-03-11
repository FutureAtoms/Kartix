import { closePty } from "./tauri";
import { collectSessionIds, useTerminalStore } from "../stores/terminalStore";

interface CommandErrorLike {
  code?: string;
  message?: string;
}

function commandErrorDetails(error: unknown): {
  code: string | null;
  message: string;
} {
  if (typeof error === "object" && error !== null) {
    const maybeError = error as CommandErrorLike;
    return {
      code: typeof maybeError.code === "string" ? maybeError.code : null,
      message:
        typeof maybeError.message === "string"
          ? maybeError.message
          : error instanceof Error
            ? error.message
            : "Unexpected PTY close failure.",
    };
  }

  return {
    code: null,
    message:
      error instanceof Error ? error.message : "Unexpected PTY close failure.",
  };
}

export async function closeTerminalTab(tabId: string): Promise<boolean> {
  const store = useTerminalStore.getState();
  const tab = store.tabs.find((candidate) => candidate.id === tabId);
  if (!tab) {
    return true;
  }

  const sessionIds = collectSessionIds(tab.paneTree);
  for (const sessionId of sessionIds) {
    try {
      await closePty(sessionId);
    } catch (error) {
      const { code, message } = commandErrorDetails(error);
      if (code === "session_not_found") {
        continue;
      }

      store.showToast({
        type: "error",
        title: `Couldn't close ${tab.title}`,
        message,
      });
      return false;
    }
  }

  useTerminalStore.getState().removeTab(tabId);
  return true;
}

export async function closeTerminalTabs(tabIds: string[]): Promise<void> {
  for (const tabId of tabIds) {
    const closed = await closeTerminalTab(tabId);
    if (!closed) {
      return;
    }
  }
}
