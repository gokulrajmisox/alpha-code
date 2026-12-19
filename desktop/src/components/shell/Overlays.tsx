import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { AlertCircle, CheckCircle2, Info, X } from "lucide-react";
import { useAppStore } from "../../lib/app-store";
import { cn } from "../../lib/utils";
import { Button } from "../ui";

export function ToastViewport() {
  const { toasts, dismissToast } = useAppStore();
  const reduced = useReducedMotion();

  return (
    <div
      aria-live="polite"
      aria-atomic="false"
      className="pointer-events-none fixed bottom-4 right-4 z-50 flex w-full max-w-sm flex-col gap-2"
    >
      <AnimatePresence initial={false}>
        {toasts.map((t) => (
          <motion.div
            key={t.id}
            initial={reduced ? false : { opacity: 0, y: 12, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={reduced ? undefined : { opacity: 0, y: 6, scale: 0.98 }}
            transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
            className="pointer-events-auto flex items-start gap-2.5 rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-surface)] px-3.5 py-2.5"
            style={{ boxShadow: "var(--shadow-md)" }}
          >
            {t.tone === "success" && (
              <CheckCircle2 className="mt-0.5 h-4 w-4 shrink-0 text-[var(--success)]" aria-hidden="true" />
            )}
            {t.tone === "error" && (
              <AlertCircle className="mt-0.5 h-4 w-4 shrink-0 text-[var(--error)]" aria-hidden="true" />
            )}
            {(t.tone === "info" || t.tone === "warning") && (
              <Info
                className={cn(
                  "mt-0.5 h-4 w-4 shrink-0",
                  t.tone === "warning" ? "text-[var(--warning)]" : "text-[var(--accent)]"
                )}
                aria-hidden="true"
              />
            )}
            <div className="min-w-0 flex-1">
              <p className="text-[13px] font-medium text-[var(--text-primary)]">{t.title}</p>
              {t.description && (
                <p className="mt-0.5 text-[12px] text-[var(--text-secondary)]">{t.description}</p>
              )}
              {t.onUndo && (
                <button
                  type="button"
                  onClick={() => {
                    t.onUndo?.();
                    dismissToast(t.id);
                  }}
                  className="mt-1 text-[12px] font-medium text-[var(--text-primary)] underline decoration-[var(--accent)] underline-offset-4 cursor-pointer"
                >
                  {t.undoLabel ?? "Undo"}
                </button>
              )}
            </div>
            <button
              type="button"
              onClick={() => dismissToast(t.id)}
              aria-label="Dismiss notification"
              className="text-[var(--text-tertiary)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <X className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          </motion.div>
        ))}
      </AnimatePresence>
    </div>
  );
}

export function ConfirmDialog() {
  const { confirmRequest, closeConfirm } = useAppStore();
  const reduced = useReducedMotion();

  return (
    <AnimatePresence>
      {confirmRequest && (
        <div
          role="alertdialog"
          aria-modal="true"
          aria-labelledby="confirm-title"
          aria-describedby="confirm-desc"
          className="fixed inset-0 z-50 flex items-center justify-center p-4"
        >
          <motion.div
            initial={reduced ? false : { opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={reduced ? undefined : { opacity: 0 }}
            className="fixed inset-0 bg-[var(--bg-overlay)]"
            onClick={closeConfirm}
          />
          <motion.div
            initial={reduced ? false : { opacity: 0, scale: 0.97, y: 6 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={reduced ? undefined : { opacity: 0, scale: 0.98 }}
            transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
            className="relative z-10 w-full max-w-md rounded-[var(--radius-lg)] border border-[var(--border-strong)] bg-[var(--bg-surface)] p-5"
            style={{ boxShadow: "var(--shadow-lg)" }}
          >
            <h2 id="confirm-title" className="text-[16px] font-medium text-[var(--text-primary)]">
              {confirmRequest.title}
            </h2>
            <p id="confirm-desc" className="mt-1.5 text-[13px] text-[var(--text-secondary)]">
              {confirmRequest.description}
            </p>
            <div className="mt-5 flex justify-end gap-2">
              <Button variant="secondary" onClick={closeConfirm}>
                Cancel
              </Button>
              <Button
                variant={confirmRequest.danger ? "danger" : "primary"}
                onClick={async () => {
                  await confirmRequest.onConfirm();
                  closeConfirm();
                }}
              >
                {confirmRequest.confirmLabel ?? "Confirm"}
              </Button>
            </div>
          </motion.div>
        </div>
      )}
    </AnimatePresence>
  );
}
