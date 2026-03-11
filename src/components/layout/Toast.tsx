import { useEffect, useCallback } from "react";
import { createPortal } from "react-dom";
import { X } from "lucide-react";
import { useTerminalStore } from "../../stores/terminalStore";

export type ToastType = "success" | "error" | "warning" | "info";

export interface Toast {
  id: string;
  type: ToastType;
  title: string;
  message?: string;
  timestamp: number;
}

function toastBorderColor(type: ToastType) {
  switch (type) {
    case "success":
      return "var(--success)";
    case "error":
      return "var(--error)";
    case "warning":
      return "var(--warning)";
    case "info":
      return "var(--accent)";
  }
}

function toastBackground(type: ToastType) {
  switch (type) {
    case "success":
      return "var(--surface-success)";
    case "error":
      return "var(--surface-error)";
    case "warning":
      return "var(--surface-warning)";
    case "info":
      return "var(--surface-info)";
  }
}

function ToastItem({ toast, onDismiss }: { toast: Toast; onDismiss: (id: string) => void }) {
  const autoDismissMs = toast.type === "error" ? 10000 : 5000;

  useEffect(() => {
    const timer = window.setTimeout(() => {
      onDismiss(toast.id);
    }, autoDismissMs);
    return () => window.clearTimeout(timer);
  }, [toast.id, autoDismissMs, onDismiss]);

  return (
    <div
      className="toast-enter rounded-md px-3 py-2 mb-2 min-w-[260px] max-w-[360px] shadow-lg"
      style={{
        backgroundColor: toastBackground(toast.type),
        borderLeft: `3px solid ${toastBorderColor(toast.type)}`,
      }}
    >
      <div className="flex items-start justify-between gap-2">
        <div>
          <div className="text-xs font-medium" style={{ color: "var(--text-primary)" }}>
            {toast.title}
          </div>
          {toast.message && (
            <div className="text-[11px] mt-0.5" style={{ color: "var(--text-secondary)" }}>
              {toast.message}
            </div>
          )}
        </div>
        <button
          onClick={() => onDismiss(toast.id)}
          className="shrink-0 rounded p-0.5 hover:bg-white/10 cursor-pointer"
          aria-label="Dismiss notification"
          style={{ color: "var(--text-secondary)" }}
        >
          <X size={12} />
        </button>
      </div>
    </div>
  );
}

export default function ToastContainer() {
  const toasts = useTerminalStore((s) => s.toasts);
  const dismissToast = useTerminalStore((s) => s.dismissToast);

  const handleDismiss = useCallback(
    (id: string) => {
      dismissToast(id);
    },
    [dismissToast],
  );

  if (toasts.length === 0) return null;

  return createPortal(
    <div className="fixed top-3 right-3 z-[9999]" aria-live="polite">
      {toasts.map((toast) => (
        <ToastItem key={toast.id} toast={toast} onDismiss={handleDismiss} />
      ))}
    </div>,
    document.body,
  );
}
