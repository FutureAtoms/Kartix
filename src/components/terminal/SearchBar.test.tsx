import { describe, expect, it, vi, beforeEach } from "vitest";
import { render, screen, fireEvent } from "@testing-library/react";
import SearchBar from "./SearchBar";

describe("SearchBar", () => {
  const mockSearchAddon = {
    findNext: vi.fn(),
    findPrevious: vi.fn(),
    dispose: vi.fn(),
  };
  const onClose = vi.fn();

  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("renders an input field with placeholder", () => {
    render(<SearchBar searchAddon={null} onClose={onClose} />);
    expect(screen.getByPlaceholderText("Search...")).toBeInTheDocument();
  });

  it("renders navigation and close buttons", () => {
    render(<SearchBar searchAddon={null} onClose={onClose} />);
    expect(screen.getByLabelText("Previous match")).toBeInTheDocument();
    expect(screen.getByLabelText("Next match")).toBeInTheDocument();
    expect(screen.getByLabelText("Close search")).toBeInTheDocument();
  });

  it("calls findNext on Enter key when searchAddon and query exist", () => {
    render(<SearchBar searchAddon={mockSearchAddon as never} onClose={onClose} />);
    const input = screen.getByPlaceholderText("Search...");

    fireEvent.change(input, { target: { value: "hello" } });
    fireEvent.keyDown(input, { key: "Enter" });

    expect(mockSearchAddon.findNext).toHaveBeenCalledWith("hello");
    expect(mockSearchAddon.findPrevious).not.toHaveBeenCalled();
  });

  it("calls findPrevious on Shift+Enter", () => {
    render(<SearchBar searchAddon={mockSearchAddon as never} onClose={onClose} />);
    const input = screen.getByPlaceholderText("Search...");

    fireEvent.change(input, { target: { value: "world" } });
    fireEvent.keyDown(input, { key: "Enter", shiftKey: true });

    expect(mockSearchAddon.findPrevious).toHaveBeenCalledWith("world");
    expect(mockSearchAddon.findNext).not.toHaveBeenCalled();
  });

  it("calls onClose on Escape key", () => {
    render(<SearchBar searchAddon={mockSearchAddon as never} onClose={onClose} />);
    const input = screen.getByPlaceholderText("Search...");

    fireEvent.keyDown(input, { key: "Escape" });

    expect(onClose).toHaveBeenCalledOnce();
  });

  it("calls onClose when close button is clicked", () => {
    render(<SearchBar searchAddon={mockSearchAddon as never} onClose={onClose} />);

    fireEvent.click(screen.getByLabelText("Close search"));

    expect(onClose).toHaveBeenCalledOnce();
  });

  it("calls findPrevious when previous button is clicked", () => {
    render(<SearchBar searchAddon={mockSearchAddon as never} onClose={onClose} />);
    const input = screen.getByPlaceholderText("Search...");

    fireEvent.change(input, { target: { value: "test" } });
    fireEvent.click(screen.getByLabelText("Previous match"));

    expect(mockSearchAddon.findPrevious).toHaveBeenCalledWith("test");
  });

  it("calls findNext when next button is clicked", () => {
    render(<SearchBar searchAddon={mockSearchAddon as never} onClose={onClose} />);
    const input = screen.getByPlaceholderText("Search...");

    fireEvent.change(input, { target: { value: "test" } });
    fireEvent.click(screen.getByLabelText("Next match"));

    expect(mockSearchAddon.findNext).toHaveBeenCalledWith("test");
  });

  it("does not call find when query is empty", () => {
    render(<SearchBar searchAddon={mockSearchAddon as never} onClose={onClose} />);
    const input = screen.getByPlaceholderText("Search...");

    fireEvent.keyDown(input, { key: "Enter" });

    expect(mockSearchAddon.findNext).not.toHaveBeenCalled();
    expect(mockSearchAddon.findPrevious).not.toHaveBeenCalled();
  });

  it("does not call find when searchAddon is null", () => {
    render(<SearchBar searchAddon={null} onClose={onClose} />);
    const input = screen.getByPlaceholderText("Search...");

    fireEvent.change(input, { target: { value: "test" } });
    fireEvent.keyDown(input, { key: "Enter" });

    // No crash — graceful no-op
    expect(onClose).not.toHaveBeenCalled();
  });
});
