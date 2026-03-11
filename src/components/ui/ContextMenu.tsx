import { useEffect, useRef, useState, useCallback } from "react";
import { createPortal } from "react-dom";

export interface ContextMenuItem {
  id: string;
  label: string;
  disabled?: boolean;
  separator?: boolean;
  action: () => void;
}

interface ContextMenuProps {
  items: ContextMenuItem[];
  x: number;
  y: number;
  onClose: () => void;
}

export default function ContextMenu({ items, x, y, onClose }: ContextMenuProps) {
  const menuRef = useRef<HTMLDivElement>(null);
  const [activeIndex, setActiveIndex] = useState(-1);

  const actionableItems = items.filter((item) => !item.separator && !item.disabled);

  const handleKeyDown = useCallback(
    (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
        return;
      }
      if (e.key === "ArrowDown") {
        e.preventDefault();
        setActiveIndex((prev) => {
          const next = prev + 1;
          return next >= actionableItems.length ? 0 : next;
        });
        return;
      }
      if (e.key === "ArrowUp") {
        e.preventDefault();
        setActiveIndex((prev) => {
          const next = prev - 1;
          return next < 0 ? actionableItems.length - 1 : next;
        });
        return;
      }
      if (e.key === "Enter") {
        e.preventDefault();
        if (activeIndex >= 0 && activeIndex < actionableItems.length) {
          actionableItems[activeIndex].action();
          onClose();
        }
      }
    },
    [actionableItems, activeIndex, onClose],
  );

  useEffect(() => {
    const handleClickOutside = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        onClose();
      }
    };

    document.addEventListener("mousedown", handleClickOutside);
    document.addEventListener("keydown", handleKeyDown);

    return () => {
      document.removeEventListener("mousedown", handleClickOutside);
      document.removeEventListener("keydown", handleKeyDown);
    };
  }, [handleKeyDown, onClose]);

  useEffect(() => {
    menuRef.current?.focus();
  }, []);

  return createPortal(
    <div
      ref={menuRef}
      tabIndex={-1}
      className="fixed z-50 min-w-[180px] rounded-md py-1 shadow-lg outline-none"
      style={{
        left: x,
        top: y,
        backgroundColor: "var(--bg-secondary)",
        border: "1px solid var(--border)",
      }}
      role="menu"
    >
      {items.map((item) => {
        if (item.separator) {
          return (
            <div
              key={item.id}
              className="my-1 mx-2"
              style={{ borderTop: "1px solid var(--border)" }}
            />
          );
        }

        const actionableIndex = actionableItems.findIndex((ai) => ai.id === item.id);
        const isHighlighted = actionableIndex === activeIndex;

        return (
          <button
            key={item.id}
            role="menuitem"
            disabled={item.disabled}
            className="w-full text-left px-3 py-1.5 text-xs cursor-pointer disabled:opacity-40 disabled:cursor-default"
            style={{
              color: "var(--text-primary)",
              backgroundColor: isHighlighted ? "var(--bg-hover)" : "transparent",
            }}
            onMouseEnter={() => setActiveIndex(actionableIndex)}
            onClick={() => {
              if (!item.disabled) {
                item.action();
                onClose();
              }
            }}
          >
            {item.label}
          </button>
        );
      })}
    </div>,
    document.body,
  );
}
