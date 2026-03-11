import { useState, useRef, useEffect, useCallback } from "react";
import type { SearchAddon } from "@xterm/addon-search";
import { ChevronUp, ChevronDown, X } from "lucide-react";

interface SearchBarProps {
  searchAddon: SearchAddon | null;
  onClose: () => void;
}

export default function SearchBar({ searchAddon, onClose }: SearchBarProps) {
  const [query, setQuery] = useState("");
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    inputRef.current?.focus();
  }, []);

  const handleFind = useCallback(
    (direction: "next" | "previous") => {
      if (!searchAddon || !query) return;
      if (direction === "next") {
        searchAddon.findNext(query);
      } else {
        searchAddon.findPrevious(query);
      }
    },
    [searchAddon, query]
  );

  const handleKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      if (e.key === "Enter") {
        e.preventDefault();
        handleFind(e.shiftKey ? "previous" : "next");
      } else if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    },
    [handleFind, onClose]
  );

  return (
    <div
      className="flex items-center gap-1.5 px-3 py-1.5 shrink-0"
      style={{
        backgroundColor: "var(--bg-secondary)",
        borderBottom: "1px solid var(--border)",
      }}
    >
      <input
        ref={inputRef}
        type="text"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        onKeyDown={handleKeyDown}
        placeholder="Search..."
        className="flex-1 min-w-0 text-xs px-2 py-1 rounded outline-none focus-visible:ring-2 focus-visible:ring-[var(--accent)] focus-visible:ring-offset-1 focus-visible:ring-offset-[var(--bg-primary)]"
        style={{
          backgroundColor: "var(--bg-surface)",
          color: "var(--text-primary)",
          border: "1px solid var(--border)",
        }}
      />
      <button
        onClick={() => handleFind("previous")}
        className="text-xs px-1.5 py-0.5 rounded transition-colors hover:bg-white/10 cursor-pointer"
        style={{ color: "var(--text-secondary)" }}
        title="Previous match (Shift+Enter)"
        aria-label="Previous match"
      >
        <ChevronUp size={14} />
      </button>
      <button
        onClick={() => handleFind("next")}
        className="text-xs px-1.5 py-0.5 rounded transition-colors hover:bg-white/10 cursor-pointer"
        style={{ color: "var(--text-secondary)" }}
        title="Next match (Enter)"
        aria-label="Next match"
      >
        <ChevronDown size={14} />
      </button>
      <button
        onClick={onClose}
        className="text-xs px-1.5 py-0.5 rounded transition-colors hover:bg-white/10 cursor-pointer"
        style={{ color: "var(--text-secondary)" }}
        title="Close search (Esc)"
        aria-label="Close search"
      >
        <X size={14} />
      </button>
    </div>
  );
}
