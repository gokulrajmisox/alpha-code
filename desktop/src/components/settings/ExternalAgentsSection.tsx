import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  Check,
  Copy,
  KeyRound,
  Plug,
  RefreshCw,
  ShieldAlert,
  Square,
  Terminal,
  Unplug,
} from "lucide-react";
import { useAppStore } from "../../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type { OpenCodeStatusSnapshot, OpenCodeStreamEvent } from "../../lib/types";
import { Button, Select, StatusBadge, ToggleSwitch } from "../ui";

/**
 * Settings → Agents → External Agents → OpenCode (official ACP adapter).
 * Strictly monochrome Geist UI. Does not create a separate chatbot UI and never
 * reads, displays, or stores OpenCode credentials.
 */
export function ExternalAgentsSection() {
  const { activeProjectId, projects, pushToast } = useAppStore();
  const [status, setStatus] = useState<OpenCodeStatusSnapshot | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<{ tone: "info" | "error"; message: string } | null>(null);
  const [copiedCmd, setCopiedCmd] = useState<string | null>(null);

  const activeProject = projects.find((p) => p.id === activeProjectId && !p.archived) ?? null;

  const refresh = useCallback(async (refreshCli = true) => {
    if (!isTauriRuntime()) return;
    try {
      const s = await alphaIpc.opencodeGetStatus(refreshCli);
      if (s) setStatus(s);
    } catch (err) {
      setFeedback({ tone: "error", message: String(err) });
    }
  }, []);

  useEffect(() => {
    void refresh(true);
    if (!isTauriRuntime()) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    void listen<OpenCodeStreamEvent>("alpha://opencode-event", (ev) => {
      if (!active || !ev.payload) return;
      if (ev.payload.kind === "status" && ev.payload.payload) {
        setStatus(ev.payload.payload as OpenCodeStatusSnapshot);
      } else if (
        ev.payload.kind === "permission_requested" ||
        ev.payload.kind === "permission_resolved" ||
        ev.payload.kind === "tool_activity" ||
        ev.payload.kind === "turn_finished"
      ) {
        void refresh(false);
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, [refresh]);

  const runAction = async (label: string, fn: () => Promise<OpenCodeStatusSnapshot | string>) => {
    setBusy(label);
    setFeedback(null);
    try {
      const res = await fn();
      if (typeof res === "string") {
        setFeedback({ tone: "info", message: res });
      } else {
        setStatus(res);
      }
    } catch (err) {
      const msg = String(err);
      setFeedback({ tone: "error", message: msg });
      pushToast({ title: `OpenCode ACP: ${label} failed`, description: msg, tone: "error" });
    } finally {
      setBusy(null);
    }
  };

  const copyLine = async (line: string) => {
    try {
      await navigator.clipboard.writeText(line);
      setCopiedCmd(line);
      window.setTimeout(() => setCopiedCmd(null), 1300);
    } catch {
      // ignore
    }
  };

  if (!isTauriRuntime()) {
    return (
      <section className="space-y-3 border-t border-[var(--border-subtle)] pt-6">
        <h3 className="type-section">External Agents</h3>
        <p className="text-[12.5px] text-[var(--text-tertiary)]">
          Launch ALPHA CODE Desktop via Tauri to detect and manage the official OpenCode ACP subprocess.
        </p>
      </section>
    );
  }

  const installed = status?.install.installed ?? false;
  const conn = status?.connection_state ?? "disconnected";
  const isConnected = conn === "connected" || conn === "running";

  return (
    <section className="space-y-5 border-t border-[var(--border-subtle)] pt-6" aria-label="External Agents">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div>
          <h3 className="type-section">External Agents · OpenCode (ACP)</h3>
          <p className="mt-1 text-[12.5px] text-[var(--text-secondary)]">
            Optional external coding agent connected strictly through the official{" "}
            <code className="font-mono text-[var(--text-primary)]">opencode acp</code> JSON-RPC 2.0 protocol.
          </p>
        </div>
        <StatusBadge tone={isConnected ? "success" : "neutral"}>
          {conn === "running"
            ? "Running"
            : conn === "connected"
              ? "Connected"
              : conn === "connecting"
                ? "Connecting…"
                : conn === "error"
                  ? "Error"
                  : "Disconnected"}
        </StatusBadge>
      </div>

      {/* Clear separation notice: OpenCode-managed inference vs direct ALPHA API providers */}
      <div className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-[12px] leading-[1.48] text-[var(--text-secondary)]">
        <span className="font-medium text-[var(--text-primary)]">OpenCode-managed inference:</span>{" "}
        Tasks routed to <code className="font-mono text-[var(--text-primary)]">opencode-acp</code> run inside the official OpenCode client runtime, separate from ALPHA direct API providers. Any OpenCode free-tier models are executed strictly via OpenCode—never through direct ALPHA HTTP requests. ALPHA never reads, extracts, or stores OpenCode credentials.
      </div>

      <ToggleSwitch
        checked={status?.enabled ?? false}
        onChange={(next) => void runAction("toggle", () => alphaIpc.opencodeSetEnabled(next))}
        label="Enable OpenCode ACP external agent"
        description="Opt-in. Keeps native ALPHA providers untouched and default."
        disabled={busy === "toggle"}
      />

      {/* Installation / Detection */}
      <dl className="divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)] text-[12px]">
        <div className="flex flex-wrap items-center justify-between gap-2 py-2.5">
          <dt className="text-[var(--text-secondary)]">Installation</dt>
          <dd className="flex items-center gap-2 font-mono text-[11.5px] text-[var(--text-primary)]">
            <span>
              {installed
                ? `Installed${status?.install.version ? ` (${status.install.version})` : ""}`
                : "Not found on PATH"}
            </span>
            <Button
              size="sm"
              variant="ghost"
              disabled={busy === "refresh"}
              onClick={() => void runAction("refresh", async () => {
                const s = await alphaIpc.opencodeGetStatus(true);
                if (!s) throw new Error("Status unavailable");
                return s;
              })}
            >
              <RefreshCw className="h-3 w-3" aria-hidden="true" />
              Re-check
            </Button>
          </dd>
        </div>
        {installed && status?.install.binary_path && (
          <div className="flex flex-wrap justify-between gap-2 py-2.5">
            <dt className="text-[var(--text-secondary)]">Binary</dt>
            <dd className="truncate font-mono text-[11px] text-[var(--text-tertiary)] max-w-[420px]">
              {status.install.binary_path}
            </dd>
          </div>
        )}
        <div className="flex flex-wrap justify-between gap-2 py-2.5">
          <dt className="text-[var(--text-secondary)]">Authentication</dt>
          <dd className="font-mono text-[11.5px] text-[var(--text-primary)]">
            {status?.auth_status ?? "unknown"}
          </dd>
        </div>
        <div className="flex flex-wrap justify-between gap-2 py-2.5">
          <dt className="text-[var(--text-secondary)]">Active session</dt>
          <dd className="font-mono text-[11px] text-[var(--text-tertiary)]">
            {status?.active_session_id ?? "none"}
          </dd>
        </div>
        <div className="flex flex-wrap justify-between gap-2 py-2.5">
          <dt className="text-[var(--text-secondary)]">Current task</dt>
          <dd className="truncate font-mono text-[11px] text-[var(--text-primary)] max-w-[420px]">
            {status?.current_task ?? "idle"}
          </dd>
        </div>
        <div className="flex flex-wrap justify-between gap-2 py-2.5">
          <dt className="text-[var(--text-secondary)]">Inference owner</dt>
          <dd className="font-mono text-[11px] text-[var(--text-secondary)]">
            {status?.inference_owner ?? "OpenCode ACP (OpenCode-managed inference)"}
          </dd>
        </div>
      </dl>

      {/* Install Guidance when unavailable */}
      {!installed && (
        <div className="space-y-2 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3.5">
          <p className="text-[12px] font-medium text-[var(--text-primary)]">
            Install OpenCode CLI officially
          </p>
          <ul className="space-y-1.5">
            {(status?.install.install_guidance ?? [
              "npm install -g opencode-ai",
              "winget install SST.opencode",
              "choco install opencode",
            ]).map((line) => (
              <li key={line} className="flex items-center justify-between gap-2 rounded-[var(--radius-xs)] border border-[var(--border-subtle)] bg-[var(--bg-app)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--text-primary)]">
                <span className="truncate">{line}</span>
                <button
                  type="button"
                  onClick={() => void copyLine(line)}
                  aria-label={`Copy ${line}`}
                  className="shrink-0 text-[var(--text-tertiary)] hover:text-[var(--text-primary)] cursor-pointer"
                >
                  {copiedCmd === line ? <Check className="h-3 w-3" aria-hidden="true" /> : <Copy className="h-3 w-3" aria-hidden="true" />}
                </button>
              </li>
            ))}
          </ul>
          <p className="text-[11px] text-[var(--text-tertiary)]">
            Official ACP docs: <code className="font-mono">https://opencode.ai/docs/acp/</code>
          </p>
        </div>
      )}

      {/* Controls */}
      <div className="flex flex-wrap items-center gap-2">
        {!isConnected ? (
          <Button
            size="sm"
            variant="primary"
            disabled={!installed || busy === "connect"}
            onClick={() => void runAction("connect", () => alphaIpc.opencodeConnect(activeProject?.path ?? null))}
          >
            <Plug className="h-3.5 w-3.5" aria-hidden="true" />
            {busy === "connect" ? "Connecting…" : "Connect"}
          </Button>
        ) : (
          <>
            <Button
              size="sm"
              variant="secondary"
              disabled={busy === "session"}
              onClick={() => void runAction("session", () => alphaIpc.opencodeNewSession(activeProject?.path ?? null))}
            >
              New session
            </Button>
            <Button
              size="sm"
              variant="secondary"
              disabled={conn !== "running" || busy === "stop"}
              onClick={() => void runAction("stop", () => alphaIpc.opencodeCancelTask())}
            >
              <Square className="h-3 w-3" aria-hidden="true" />
              Stop task
            </Button>
            <Button
              size="sm"
              variant="ghost"
              disabled={busy === "disconnect"}
              onClick={() => void runAction("disconnect", () => alphaIpc.opencodeDisconnect())}
            >
              <Unplug className="h-3.5 w-3.5" aria-hidden="true" />
              Disconnect
            </Button>
          </>
        )}

        <Button
          size="sm"
          variant="secondary"
          disabled={!installed || busy === "login"}
          onClick={() => void runAction("login", () => alphaIpc.opencodeLaunchAuthLogin())}
        >
          <Terminal className="h-3.5 w-3.5" aria-hidden="true" />
          Official auth login
        </Button>

        {isConnected &&
          (status?.auth_methods ?? []).map((m) => (
            <Button
              key={m.id}
              size="sm"
              variant="ghost"
              disabled={busy === `auth-${m.id}`}
              onClick={() => void runAction(`auth-${m.id}`, () => alphaIpc.opencodeAuthenticate(m.id))}
            >
              <KeyRound className="h-3 w-3" aria-hidden="true" />
              Authenticate: {m.name}
            </Button>
          ))}
      </div>

      {/* Model selection (retrieved strictly from ACP session/new) */}
      {(status?.available_models ?? []).length > 0 && (
        <div className="space-y-1.5">
          <label className="block text-[12px] text-[var(--text-secondary)]" htmlFor="opencode-model-select">
            Available OpenCode models (reported by ACP)
          </label>
          <Select
            id="opencode-model-select"
            value={status?.selected_model ?? status?.available_models[0]?.id ?? ""}
            onChange={(e) => void runAction("model", () => alphaIpc.opencodeSelectModel(e.target.value))}
            className="w-full max-w-md"
          >
            {status?.available_models.map((m) => (
              <option key={m.id} value={m.id}>
                {m.name} ({m.id})
              </option>
            ))}
          </Select>
        </div>
      )}

      {/* Pending permission approvals (reverse RPC `session/request_permission`) */}
      {(status?.pending_permissions ?? []).length > 0 && (
        <div className="space-y-2">
          {status!.pending_permissions.map((perm) => (
            <div
              key={perm.request_id}
              className="rounded-[var(--radius-sm)] border border-[var(--border-strong)] bg-[var(--bg-surface)] p-3.5 space-y-2"
            >
              <div className="flex items-start gap-2">
                <ShieldAlert className="mt-0.5 h-4 w-4 shrink-0 text-[var(--text-primary)]" aria-hidden="true" />
                <div className="min-w-0">
                  <p className="text-[12.5px] font-medium text-[var(--text-primary)]">
                    Approval requested: {perm.title}
                  </p>
                  <p className="font-mono text-[10.5px] text-[var(--text-tertiary)] break-all">
                    {perm.summary}
                  </p>
                </div>
              </div>
              <div className="flex flex-wrap gap-2">
                {perm.options.map((opt) => (
                  <Button
                    key={opt.option_id}
                    size="sm"
                    variant={opt.kind.includes("allow") ? "primary" : "secondary"}
                    onClick={() => {
                      void alphaIpc
                        .opencodeRespondPermission(perm.request_id, opt.option_id)
                        .then(() => void refresh(false));
                    }}
                  >
                    {opt.name}
                  </Button>
                ))}
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => {
                    void alphaIpc
                      .opencodeRespondPermission(perm.request_id, null)
                      .then(() => void refresh(false));
                  }}
                >
                  Cancel
                </Button>
              </div>
            </div>
          ))}
        </div>
      )}

      {/* Feedback & Errors (persistent inline, never toast-only) */}
      {(feedback || status?.last_error) && (
        <p
          role={feedback?.tone === "error" || status?.last_error ? "alert" : "status"}
          className={
            feedback?.tone === "error" || status?.last_error
              ? "text-[12px] text-[var(--danger)]"
              : "text-[12px] text-[var(--text-secondary)]"
          }
        >
          {feedback?.message ?? status?.last_error}
        </p>
      )}

      {/* Recent redacted tool activity */}
      {(status?.recent_tools ?? []).length > 0 && (
        <div className="space-y-1.5">
          <p className="font-mono text-[10px] uppercase tracking-[0.08em] text-[var(--text-tertiary)]">
            Recent OpenCode tool activity
          </p>
          <ul className="divide-y divide-[var(--border-subtle)] rounded-[var(--radius-sm)] border border-[var(--border-subtle)] px-3">
            {status!.recent_tools.slice(0, 6).map((t) => (
              <li key={t.id} className="flex items-center justify-between gap-2 py-1.5 text-[11.5px]">
                <span className="truncate text-[var(--text-primary)]">{t.title}</span>
                <span className="shrink-0 font-mono text-[10px] text-[var(--text-tertiary)]">
                  {t.status}
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}
    </section>
  );
}
