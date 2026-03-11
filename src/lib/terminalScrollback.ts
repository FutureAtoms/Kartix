type ScrollbackReader = () => string;

const scrollbackReaders = new Map<string, ScrollbackReader>();
const recoveredScrollback = new Map<string, string>();

function trimEmptyLines(lines: string[]): string[] {
  let start = 0;
  let end = lines.length;

  while (start < end && lines[start] === "") {
    start += 1;
  }

  while (end > start && lines[end - 1] === "") {
    end -= 1;
  }

  return lines.slice(start, end);
}

export function registerTerminalScrollbackReader(
  sessionId: string,
  reader: ScrollbackReader
): () => void {
  scrollbackReaders.set(sessionId, reader);

  return () => {
    if (scrollbackReaders.get(sessionId) === reader) {
      scrollbackReaders.delete(sessionId);
    }
  };
}

export function captureTerminalScrollback(sessionIds: string[]): Record<string, string> {
  const snapshot: Record<string, string> = {};

  for (const sessionId of sessionIds) {
    const reader = scrollbackReaders.get(sessionId);
    const scrollback = reader
      ? trimEmptyLines(reader().split("\n")).join("\n")
      : recoveredScrollback.get(sessionId) ?? "";
    if (scrollback.length === 0) continue;

    snapshot[sessionId] = scrollback;
  }

  return snapshot;
}

export function stageRecoveredScrollback(snapshot: Record<string, string>): void {
  recoveredScrollback.clear();
  for (const [sessionId, scrollback] of Object.entries(snapshot)) {
    if (scrollback.length === 0) continue;
    recoveredScrollback.set(sessionId, scrollback);
  }
}

export function consumeRecoveredScrollback(sessionId: string): string | null {
  const scrollback = recoveredScrollback.get(sessionId) ?? null;
  if (scrollback !== null) {
    recoveredScrollback.delete(sessionId);
  }
  return scrollback;
}

export function clearTerminalScrollbackRegistry(): void {
  scrollbackReaders.clear();
  recoveredScrollback.clear();
}
