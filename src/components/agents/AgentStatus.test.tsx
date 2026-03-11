import { beforeEach, describe, expect, it } from "vitest";
import { render, screen } from "@testing-library/react";
import AgentStatus from "./AgentStatus";
import { useAgentStore } from "../../stores/agentStore";

describe("AgentStatus", () => {
  beforeEach(() => {
    useAgentStore.setState({
      agents: [],
      selectedAgentId: null,
      draftPrompt: "",
      approvalMode: "edit",
      activeRunId: null,
      runs: [],
    });
  });

  it("shows an empty-state message when no agents are configured", () => {
    render(<AgentStatus />);

    expect(screen.getByText("No agents configured")).toBeTruthy();
  });

  it("renders detected agents with version and auth status", () => {
    useAgentStore.setState({
      agents: [
        {
          id: "claude_code_cli",
          name: "Claude Code",
          status: "detected",
          version: "1.2.3",
          authStatus: "authenticated",
        },
      ],
      selectedAgentId: "claude_code_cli",
    });

    render(<AgentStatus />);

    expect(screen.getByText("Claude Code")).toBeTruthy();
    expect(screen.getByText("v1.2.3")).toBeTruthy();
    expect(screen.getByText("Signed In")).toBeTruthy();
  });

  it("renders unauthenticated agent with 'Sign-In Required' label", () => {
    useAgentStore.setState({
      agents: [
        {
          id: "codex_cli",
          name: "Codex",
          status: "detected",
          version: "0.5.0",
          authStatus: "unauthenticated",
        },
      ],
      selectedAgentId: null,
    });

    render(<AgentStatus />);

    expect(screen.getByText("Codex")).toBeTruthy();
    expect(screen.getByText("Sign-In Required")).toBeTruthy();
  });

  it("renders agent with unknown auth as 'Auth Unknown'", () => {
    useAgentStore.setState({
      agents: [
        {
          id: "gemini_cli",
          name: "Gemini CLI",
          status: "detected",
          authStatus: "unknown",
        },
      ],
      selectedAgentId: null,
    });

    render(<AgentStatus />);

    expect(screen.getByText("Gemini CLI")).toBeTruthy();
    expect(screen.getByText("Auth Unknown")).toBeTruthy();
  });

  it("renders not_found agent without version", () => {
    useAgentStore.setState({
      agents: [
        {
          id: "codex_cli",
          name: "Codex",
          status: "not_found",
          authStatus: "unknown",
        },
      ],
      selectedAgentId: null,
    });

    render(<AgentStatus />);

    expect(screen.getByText("Codex")).toBeTruthy();
    // No version should be shown
    expect(screen.queryByText(/^v/)).toBeNull();
  });

  it("renders multiple agents", () => {
    useAgentStore.setState({
      agents: [
        {
          id: "claude_code_cli",
          name: "Claude Code",
          status: "detected",
          version: "1.0.0",
          authStatus: "authenticated",
        },
        {
          id: "codex_cli",
          name: "Codex",
          status: "not_found",
          authStatus: "unknown",
        },
        {
          id: "gemini_cli",
          name: "Gemini CLI",
          status: "detected",
          version: "0.3.0",
          authStatus: "unauthenticated",
        },
      ],
      selectedAgentId: "claude_code_cli",
    });

    render(<AgentStatus />);

    expect(screen.getByText("Claude Code")).toBeTruthy();
    expect(screen.getByText("Codex")).toBeTruthy();
    expect(screen.getByText("Gemini CLI")).toBeTruthy();
  });

  it("renders the Agents section header when agents exist", () => {
    useAgentStore.setState({
      agents: [
        {
          id: "claude_code_cli",
          name: "Claude Code",
          status: "detected",
          authStatus: "authenticated",
        },
      ],
      selectedAgentId: null,
    });

    render(<AgentStatus />);
    expect(screen.getByText("Agents")).toBeTruthy();
  });

  it("renders version_bad status agent", () => {
    useAgentStore.setState({
      agents: [
        {
          id: "codex_cli",
          name: "Codex",
          status: "version_bad",
          version: "0.0.1",
          authStatus: "unknown",
        },
      ],
      selectedAgentId: null,
    });

    render(<AgentStatus />);
    expect(screen.getByText("Codex")).toBeTruthy();
    expect(screen.getByText("v0.0.1")).toBeTruthy();
  });

  it("renders version_old status agent", () => {
    useAgentStore.setState({
      agents: [
        {
          id: "gemini_cli",
          name: "Gemini CLI",
          status: "version_old",
          version: "0.0.2",
          authStatus: "unknown",
        },
      ],
      selectedAgentId: null,
    });

    render(<AgentStatus />);
    expect(screen.getByText("Gemini CLI")).toBeTruthy();
  });

  it("renders checking status agent", () => {
    useAgentStore.setState({
      agents: [
        {
          id: "claude_code_cli",
          name: "Claude Code",
          status: "checking",
          authStatus: "unknown",
        },
      ],
      selectedAgentId: null,
    });

    render(<AgentStatus />);
    expect(screen.getByText("Claude Code")).toBeTruthy();
  });
});
