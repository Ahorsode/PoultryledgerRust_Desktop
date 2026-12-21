// Minimal stand-in for the web's `sonner` toasts: one message at a time,
// bottom right, gone after a few seconds.

import { createContext, useCallback, useContext, useRef, useState, type ReactNode } from "react";
import { cn } from "../lib/format";

type Toast = { kind: "success" | "error"; message: string; key: number };

const ToastContext = createContext<{ success: (m: string) => void; error: (m: string) => void } | null>(null);

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toast, setToast] = useState<Toast | null>(null);
  const timer = useRef<number | undefined>(undefined);

  const show = useCallback((kind: Toast["kind"], message: string) => {
    window.clearTimeout(timer.current);
    setToast({ kind, message, key: Date.now() });
    timer.current = window.setTimeout(() => setToast(null), 4000);
  }, []);

  const api = useRef({
    success: (m: string) => show("success", m),
    error: (m: string) => show("error", m),
  });

  return (
    <ToastContext.Provider value={api.current}>
      {children}
      <div aria-live="polite" className="pointer-events-none fixed bottom-5 right-5 z-[200]">
        {toast ? (
          <div
            key={toast.key}
            role="status"
            className={cn(
              "animate-rise-in rounded-lg border bg-card px-4 py-3 text-sm font-medium shadow-lg",
              toast.kind === "success" ? "border-accent/30 text-fg" : "border-neg-solid/40 text-neg",
            )}
          >
            {toast.message}
          </div>
        ) : null}
      </div>
    </ToastContext.Provider>
  );
}

export function useToast() {
  const ctx = useContext(ToastContext);
  if (!ctx) throw new Error("useToast outside ToastProvider");
  return ctx;
}
