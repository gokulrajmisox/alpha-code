import { AlertTriangle, ShieldAlert, ShieldCheck, X } from "lucide-react";
import { CAPABILITY_META, usePermissions } from "../lib/permissions-store";
import { cn } from "../lib/utils";

/**
 * Antigravity-inspired Swiss Editorial approval banner + explicit Full Control
 * confirmation modal. Zero glassmorphism, stark hairline borders, WCAG AA contrast.
 */
export function PermissionApprovalBanner() {
  const {
    pendingApprovals,
    respondApproval,
    fullControlConfirmScope,
    confirmFullControl,
    dismissFullControlConfirm,
  } = usePermissions();

  const current = pendingApprovals[0] ?? null;
  const meta = current
    ? CAPABILITY_META.find((c) => c.id === current.capability)
    : null;

  return (
    <>
      {current && (
        <div
          role="alertdialog"
          aria-labelledby="perm-req-title"
          aria-describedby="perm-req-desc"
          className={cn(
            "border-b px-5 py-3",
            current.destructive || current.risk_level === "critical"
              ? "border-[var(--error)] bg-[var(--bg-surface)]"
              : "border-[var(--warning)] bg-[var(--bg-surface)]"
          )}
        >
          <div className="flex flex-wrap items-start justify-between gap-3">
            <div className="min-w-0 flex-1 space-y-1">
              <div className="flex flex-wrap items-center gap-2">
                {current.destructive || current.risk_level === "critical" ? (
                  <AlertTriangle className="h-4 w-4 shrink-0 text-[var(--error)]" />
                ) : (
                  <ShieldAlert className="h-4 w-4 shrink-0 text-[var(--warning)]" />
                )}
                <span
                  id="perm-req-title"
                  className="text-[12.5px] font-semibold text-[var(--text-primary)]"
                >
                  Approval required: {meta?.label || current.capability}
                </span>
                <span
                  className={cn(
                    "border px-1.5 py-0.5 font-mono text-[9.5px] font-semibold uppercase",
                    current.risk_level === "critical" || current.destructive
                      ? "border-[var(--error)] text-[var(--error)]"
                      : "border-[var(--warning)] text-[var(--warning)]"
                  )}
                >
                  {current.destructive ? "DESTRUCTIVE" : current.risk_level.toUpperCase()}
                </span>
                {pendingApprovals.length > 1 && (
                  <span className="font-mono text-[10px] text-[var(--text-secondary)]">
                    +{pendingApprovals.length - 1} queued
                  </span>
                )}
              </div>

              <div
                id="perm-req-desc"
                className="grid grid-cols-1 gap-x-4 gap-y-0.5 font-mono text-[11px] text-[var(--text-secondary)] sm:grid-cols-3"
              >
                <div className="truncate" title={current.action}>
                  <span className="text-[var(--text-primary)]">Action:</span> {current.action}
                </div>
                <div className="truncate sm:col-span-2" title={current.target}>
                  <span className="text-[var(--text-primary)]">Target:</span> {current.target}
                </div>
                <div className="truncate sm:col-span-2" title={current.reason}>
                  <span className="text-[var(--text-primary)]">Reason:</span> {current.reason}
                </div>
                <div className="truncate">
                  <span className="text-[var(--text-primary)]">Agent:</span> {current.agent_id}
                </div>
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-1.5">
              <button
                type="button"
                onClick={() => void respondApproval(current.request_id, true, null)}
                className="btn-primary btn-sm"
              >
                <ShieldCheck className="h-3.5 w-3.5" />
                Allow Once
              </button>
              {!current.destructive && (
                <button
                  type="button"
                  onClick={() => void respondApproval(current.request_id, true, "session")}
                  className="btn-secondary btn-sm"
                >
                  Allow Session
                </button>
              )}
              {!current.destructive && current.workspace_id && (
                <button
                  type="button"
                  onClick={() => void respondApproval(current.request_id, true, "workspace")}
                  className="btn-secondary btn-sm"
                >
                  Allow Workspace
                </button>
              )}
              <button
                type="button"
                onClick={() => void respondApproval(current.request_id, false, null)}
                className="btn-secondary btn-sm border-[var(--error)] text-[var(--error)]"
              >
                Deny
              </button>
            </div>
          </div>
        </div>
      )}

      {/* Explicit confirmation required before enabling Full Control */}
      {fullControlConfirmScope && (
        <div
          role="dialog"
          aria-modal="true"
          aria-labelledby="fc-confirm-title"
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/45 p-4"
        >
          <div className="swiss-popover w-full max-w-[460px] p-5 space-y-4">
            <div className="flex items-start justify-between gap-2 border-b border-[var(--border-subtle)] pb-3">
              <div className="flex items-center gap-2">
                <AlertTriangle className="h-4 w-4 shrink-0 text-[var(--error)]" />
                <h2
                  id="fc-confirm-title"
                  className="text-[14px] font-semibold text-[var(--text-primary)]"
                >
                  Enable Full Control?
                </h2>
              </div>
              <button
                type="button"
                onClick={dismissFullControlConfirm}
                aria-label="Cancel"
                className="btn-tertiary btn-icon"
              >
                <X className="h-4 w-4" />
              </button>
            </div>

            <div className="space-y-2 text-[12.5px] leading-[1.55] text-[var(--text-secondary)]">
              <p>
                Full Control allows agents to write files, delete workspace files, run shell
                commands, modify git state, access the network, and install dependencies{" "}
                <strong className="text-[var(--text-primary)]">without asking first</strong>.
              </p>
              <p className="border-l-2 border-[var(--accent)] bg-[var(--bg-canvas)] px-3 py-2 font-mono text-[11px] text-[var(--text-primary)]">
                Immutable baseline protections (<code>.env</code>, <code>.git/*</code>,{" "}
                <code>.aws/*</code>, <code>*.pem</code>, <code>*.key</code>,{" "}
                <code>protected-canary.txt</code>, destructive disk wipes, workspace traversal)
                remain hard-blocked.
              </p>
              <p className="text-[11.5px]">
                Scope:{" "}
                <strong className="font-mono uppercase text-[var(--text-primary)]">
                  {fullControlConfirmScope.scope}
                </strong>
                . You can revoke permissions immediately at any time from the Access tab.
              </p>
            </div>

            <div className="flex justify-end gap-2 border-t border-[var(--border-subtle)] pt-3">
              <button
                type="button"
                onClick={dismissFullControlConfirm}
                className="btn-secondary"
              >
                Cancel
              </button>
              <button
                type="button"
                onClick={() => void confirmFullControl()}
                className="btn-primary btn-danger"
              >
                Confirm Full Control
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}
