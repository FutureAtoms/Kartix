import { beforeEach, describe, expect, it } from "vitest";
import {
  captureTerminalScrollback,
  clearTerminalScrollbackRegistry,
  consumeRecoveredScrollback,
  registerTerminalScrollbackReader,
  stageRecoveredScrollback,
} from "./terminalScrollback";

describe("terminalScrollback", () => {
  beforeEach(() => {
    clearTerminalScrollbackRegistry();
  });

  it("falls back to staged recovered scrollback until a live reader is registered", () => {
    stageRecoveredScrollback({ "pane-1": "restored output" });

    expect(captureTerminalScrollback(["pane-1"])).toEqual({
      "pane-1": "restored output",
    });
    expect(consumeRecoveredScrollback("pane-1")).toBe("restored output");
  });

  it("prefers trimmed live scrollback over staged fallback once a reader exists", () => {
    stageRecoveredScrollback({ "pane-1": "restored output" });
    registerTerminalScrollbackReader("pane-1", () => "\ncurrent prompt\ncurrent result\n");

    expect(captureTerminalScrollback(["pane-1"])).toEqual({
      "pane-1": "current prompt\ncurrent result",
    });
  });
});
