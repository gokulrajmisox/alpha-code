import { useState } from "react";
import { AlertTriangle, RefreshCw, Shield, Trash2 } from "lucide-react";
import { useAppStore } from "../lib/app-store";
import { useDaemonStore } from "../lib/daemon-store";
import { isTauriRuntime } from "../lib/ipc";
import { CAPABILITY_META, PRESET_META, usePermissions } from "../lib/permissions-store";
import type { CapabilityRule, PermissionScope } from "../lib/types";
import { cn } from "../lib/utils";

/**
 * Granular Agent Access Control panel inside the Right Inspector's Access tab.
 * All switches govern actual Rust backend tool execution — zero decorative controls.
 */
export function GranularAccessPanel() {
  const { activeProjectId, activeConversation } = useAppStore();
  const daemon = useDaemonStore();
  const perms = usePermissions();

  const [scope, setScope] = useState<PermissionScope>("session");
  const [showAudit, setShowAudit] = useState(false);

  const sessionId = daemon.activeDaemonSessionId || activeConversation?.id || "default";
  const scopeId = scope === "workspace" ? activeProjectId : scope === "session" ? sessionId : null;
  const scopeDisabled = scope === "workspace" && !activeProjectId;

  const activePolicy =
    scope === "workspace"
      ? perms.snapshot?.workspace ?? perms.effectivePolicy
      : scope === "session"
        ? perms.snapshot?.session ?? perms.effectivePolicy
        : perms.snapshot?.global ?? perms.effectivePolicy;

  const standardCaps = CAPABILITY_META.filter((c) => c.group === "standard");
  const sensitiveCaps = CAPABILITY_META.filter((c) => c.group === "sensitive");

  const renderCapRow = (cap: (typeof CAPABILITY_META)[number]) => {
    const rule: CapabilityRule = activePolicy.rules[cap.id] ?? "ask";
    const grantedSession = perms.snapshot?.session_grants.includes(cap.id);
    const grantedWs = perms.snapshot?.workspace_grants.includes(cap.id);

    return (
      <div
        key={cap.id}
        className="space-y-1.5 border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-2"
      >
        <div className="flex items-start justify-between gap-2">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-1.5">
              <span className="text-[11.5px] font-semibold text-[var(--text-primary)]">
                {cap.label}
              </span>
              {cap.destructive && (
                <span className="border border-[var(--error)] px-1 font-mono text-[8.5px] font-semibold uppercase text-[var(--error)]">
                  Destructive
                </span>
              )}
              {(grantedSession || grantedWs) && (
                <button
                  type="button"
                  onClick={() =>
                    void perms.revokeCapability(
                      grantedSession ? "session" : "workspace",
                      grantedSession ? sessionId : activeProjectId,
                      cap.id
                    )
                  }
                  title="Revoke remembered grant immediately"
                  className="border border-[var(--warning)] px-1 font-mono text-[8.5px] font-semibold uppercase text-[var(--warning)] hover:bg-[var(--warning)] hover:text-white cursor-pointer"
                >
                  Revoke {grantedSession ? "Session" : "WS"} Grant
                </button>
              )}
            </div>
            <div className="mt-0.5 text-[10.5px] leading-snug text-[var(--text-secondary)]">
              {cap.description}
            </div>
          </div>
        </div>

        <div className="flex items-center gap-1">
          {(["allow", "ask", "deny"] as const).map((r) => {
            const active = rule === r;
            return (
              <button
                key={r}
                type="button"
                disabled={scopeDisabled}
                onClick={() => void perms.setCapabilityRule(scope, scopeId, cap.id, r)}
                className={cn(
                  "flex-1 border py-1 font-mono text-[10px] font-semibold uppercase transition-colors cursor-pointer disabled:opacity-40",
                  active && r === "allow" && "border-[var(--success)] bg-[var(--success)] text-white",
                  active && r === "ask" && "border-[var(--accent)] bg-[var(--accent)] text-[var(--accent-ink)]",
                  active && r === "deny" && "border-[var(--error)] bg-[var(--error)] text-white",
                  !active && "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                )}
              >
                {r}
              </button>
            );
          })}
        </div>
      </div>
    );
  };

  return (
    <div className="space-y-3 border-t border-[var(--border-subtle)] pt-3">
      <div className="flex items-center justify-between">
        <span className="flex items-center gap-1.5 text-[12px] font-semibold text-[var(--text-primary)]">
          <Shield className="h-3.5 w-3.5 text-[var(--accent)]" />
          Granular Access Control
        </span>
        <button
          type="button"
          onClick={() => void perms.revokeAll(scope, scopeId)}
          disabled={scopeDisabled}
          className="btn-secondary btn-sm border-[var(--error)] text-[var(--error)] text-[10px] px-2 h-6"
        >
          Revoke All
        </button>
      </div>

      {/* Scope Switcher */}
      <div className="grid grid-cols-3 border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
        {(["session", "workspace", "global"] as const).map((s) => (
          <button
            key={s}
            type="button"
            disabled={s === "workspace" && !activeProjectId}
            onClick={() => setScope(s)}
            className={cn(
              "py-1.5 font-mono text-[10px] font-semibold uppercase cursor-pointer disabled:opacity-40",
              scope === s
                ? "bg-[var(--accent)] text-[var(--accent-ink)]"
                : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
            )}
          >
            {s}
          </button>
        ))}
      </div>

      {/* 4 Permission Presets */}
      <div className="grid grid-cols-2 gap-1.5">
        {PRESET_META.map((p) => {
          const active = activePolicy.preset === p.id;
          return (
            <button
              key={p.id}
              type="button"
              disabled={scopeDisabled}
              onClick={() => void perms.applyPreset(scope, scopeId, p.id, false)}
              className={cn(
                "border px-2 py-1.5 text-left transition-colors cursor-pointer disabled:opacity-40",
                active
                  ? p.id === "full_control"
                    ? "border-[var(--error)] bg-[var(--bg-surface)] text-[var(--error)]"
                    : "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]"
                  : "border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-primary)] hover:border-[var(--border-strong)]"
              )}
            >
              <div className="text-[11px] font-semibold">{p.label}</div>
              <div className="font-mono text-[9px] uppercase text-[var(--text-secondary)]">
                {p.short}
              </div>
            </button>
          );
        })}
      </div>

      {/* Standard Capabilities */}
      <div className="space-y-1.5">
        <div className="type-eyebrow">Workspace & Git</div>
        {standardCaps.map(renderCapRow)}
      </div>

      {/* Sensitive & Destructive Capabilities */}
      <div className="space-y-1.5">
        <div className="flex items-center gap-1.5 type-eyebrow text-[var(--warning)]">
          <AlertTriangle className="h-3 w-3" />
          Sensitive & Destructive
        </div>
        {sensitiveCaps.map(renderCapRow)}
      </div>

      {/* Auditable Decision Log */}
      <div className="border-t border-[var(--border-subtle)] pt-2.5">
        <div className="mb-1.5 flex items-center justify-between">
          <button
            type="button"
            onClick={() => {
              const next = !showAudit;
              setShowAudit(next);
              if (next) void perms.refreshAuditLog();
            }}
            className="type-eyebrow hover:text-[var(--accent)] cursor-pointer"
          >
            {showAudit ? "Hide" : "Show"} Decision Log ({perms.auditLog.length})
          </button>
          {showAudit && isTauriRuntime() && (
            <div className="flex items-center gap-1">
              <button
                type="button"
                onClick={() => void perms.refreshAuditLog()}
                title="Refresh audit log"
                className="p-1 text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <RefreshCw className="h-3 w-3" />
              </button>
              <button
                type="button"
                onClick={() => void perms.clearAuditLog()}
                title="Clear audit log"
                className="p-1 text-[var(--text-secondary)] hover:text-[var(--error)] cursor-pointer"
              >
                <Trash2 className="h-3 w-3" />
              </button>
            </div>
          )}
        </div>

        {showAudit && (
          <div className="max-h-56 space-y-1 overflow-y-auto">
            {perms.auditLog.length === 0 ? (
              <div className="border border-dashed border-[var(--border-subtle)] p-2.5 text-center font-mono text-[10px] text-[var(--text-secondary)]">
                No permission decisions recorded yet.
              </div>
            ) : (
              perms.auditLog.map((e) => (
                <div
                  key={e.id}
                  className="border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2 py-1.5 font-mono text-[9.5px]"
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="truncate font-semibold text-[var(--text-primary)]">
                      {e.action} · {e.capability}
                    </span>
                    <span
                      className={cn(
                        "uppercase font-semibold",
                        e.decision === "allow"
                          ? "text-[var(--success)]"
                          : "text-[var(--error)]"
                      )}
                    >
                      {e.decision}
                    </span>
                  </div>
                  <div className="truncate text-[var(--text-secondary)]" title={e.target}>
                    {e.target}
                  </div>
                  <div className="text-[var(--text-secondary)]">
                    {e.agent_id} · {e.decided_by}
                  </div>
                </div>
              ))
            )}
          </div>
        )}
      </div>
    </div>
  );
}
