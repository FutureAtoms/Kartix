import { describe, expect, it, vi, beforeEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import Sidebar from "./Sidebar";

// Mock AgentStatus to avoid pulling in store dependencies
vi.mock("../agents/AgentStatus", () => ({
  default: () => <div data-testid="agent-status">AgentStatus</div>,
}));

describe("Sidebar", () => {
  const onSelectView = vi.fn();

  beforeEach(() => {
    onSelectView.mockClear();
  });

  it("renders nothing when isOpen is false", () => {
    const { container } = render(
      <Sidebar isOpen={false} activeView="sessions" onSelectView={onSelectView} />
    );
    expect(container.innerHTML).toBe("");
  });

  it("renders navigation buttons when open", () => {
    render(<Sidebar isOpen={true} activeView="sessions" onSelectView={onSelectView} />);

    expect(screen.getByText("Sessions")).toBeInTheDocument();
    expect(screen.getByText("Settings")).toBeInTheDocument();
    expect(screen.getByText("History")).toBeInTheDocument();
    expect(screen.getByText("Navigation")).toBeInTheDocument();
  });

  it("calls onSelectView with 'sessions' when Sessions button is clicked", () => {
    render(<Sidebar isOpen={true} activeView="settings" onSelectView={onSelectView} />);

    fireEvent.click(screen.getByText("Sessions"));
    expect(onSelectView).toHaveBeenCalledWith("sessions");
  });

  it("calls onSelectView with 'settings' when Settings button is clicked", () => {
    render(<Sidebar isOpen={true} activeView="sessions" onSelectView={onSelectView} />);

    fireEvent.click(screen.getByText("Settings"));
    expect(onSelectView).toHaveBeenCalledWith("settings");
  });

  it("calls onSelectView with 'history' when History button is clicked", () => {
    render(<Sidebar isOpen={true} activeView="sessions" onSelectView={onSelectView} />);

    fireEvent.click(screen.getByText("History"));
    expect(onSelectView).toHaveBeenCalledWith("history");
  });

  it("marks Sessions button as pressed when activeView is sessions", () => {
    render(<Sidebar isOpen={true} activeView="sessions" onSelectView={onSelectView} />);

    const sessionsBtn = screen.getByText("Sessions").closest("button")!;
    const settingsBtn = screen.getByText("Settings").closest("button")!;
    expect(sessionsBtn.getAttribute("aria-pressed")).toBe("true");
    expect(settingsBtn.getAttribute("aria-pressed")).toBe("false");
  });

  it("marks Settings button as pressed when activeView is settings", () => {
    render(<Sidebar isOpen={true} activeView="settings" onSelectView={onSelectView} />);

    const sessionsBtn = screen.getByText("Sessions").closest("button")!;
    const settingsBtn = screen.getByText("Settings").closest("button")!;
    expect(sessionsBtn.getAttribute("aria-pressed")).toBe("false");
    expect(settingsBtn.getAttribute("aria-pressed")).toBe("true");
  });

  it("marks History button as pressed when activeView is history", () => {
    render(<Sidebar isOpen={true} activeView="history" onSelectView={onSelectView} />);

    const sessionsBtn = screen.getByText("Sessions").closest("button")!;
    const historyBtn = screen.getByText("History").closest("button")!;
    expect(sessionsBtn.getAttribute("aria-pressed")).toBe("false");
    expect(historyBtn.getAttribute("aria-pressed")).toBe("true");
  });

  it("renders the AgentStatus component", () => {
    render(<Sidebar isOpen={true} activeView="sessions" onSelectView={onSelectView} />);

    expect(screen.getByTestId("agent-status")).toBeInTheDocument();
  });

  it("exposes stable accessibility labels for native sidebar navigation", () => {
    render(<Sidebar isOpen={true} activeView="sessions" onSelectView={onSelectView} />);

    expect(screen.getByRole("button", { name: "Sessions" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Settings" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "History" })).toBeInTheDocument();
  });
});
