import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  AlertTriangle,
  Check,
  ChevronDown,
  ChevronRight,
  Eye,
  Hand,
  Maximize2,
  Mic,
  MicOff,
  Monitor,
  Pause,
  Play,
  RefreshCw,
  Shield,
  Square,
  X,
} from "lucide-react";
import { AnimatedContent } from "../components/alpha-motion";
import { AlphaVisionWordmark } from "../components/brand/AlphaMark";
import { AgentGate, LatticeLoader } from "../components/react-bits";
import { Button, StatusBadge } from "../components/ui";
import { useAppStore } from "../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import type {
  GatedCaptureReply,
  VisionDetectedElement,
  VisionExecutionMode,
  VisionModeResult,
  VisionMonitorInfo,
} from "../lib/types";
import { cn } from "../lib/utils";

interface EmbeddedPendingConfirmation {
  ticket_id: number;
  summary: string;
  reason: string;
  requested_by: string;
}

interface EmbeddedAuditEntry {
  seq: number;
  timestamp_ms: number;
  state: string;
  actor: string;
  event: string;
  detail: string;
}

interface EmbeddedStatusPayload {
  enabled?: boolean;
  permission_profile?: "read_only" | "approval_required" | "trusted";
  screen_capture_active?: boolean;
  hud_exclusion_active?: boolean;
  active_window?: { title?: string } | null;
  safety?: {
    state?: string;
    last_stop_reason?: string | null;
    pending_confirmation?: EmbeddedPendingConfirmation | null;
    audit_tail?: EmbeddedAuditEntry[];
  };
  capabilities?: {
    os?: string;
    display_server?: string;
    screen_capture?: boolean;
    mouse_control?: boolean;
    keyboard_control?: boolean;
    unsupported_reasons?: string[];
  };
}

const MODES: { id: VisionExecutionMode; label: string; summary: string }[] = [
  {
    id: "guide",
    label: "Guide",
    summary: "See the desktop, inspect text & UI controls, and draw annotations — zero mouse or keyboard actions.",
  },
  {
    id: "dry_run",
    label: "Dry Run",
    summary: "Build a step-by-step plan showing target apps, risk levels, and confirmations before anything runs.",
  },
  {
    id: "act",
    label: "Act",
    summary: "Operate the desktop through SafetyController with physical takeover pause and Esc emergency stop.",
  },
  {
    id: "background",
    label: "Background",
    summary: "Checks whether isolated non-foreground control is supported; never moves your cursor silently.",
  },
];

const PERMISSION_OPTIONS: { id: "read_only" | "approval_required" | "trusted"; label: string; desc: string }[] = [
  { id: "read_only", label: "Read only", desc: "Capture and explain only — blocks all desktop actions." },
  { id: "approval_required", label: "Approval required", desc: "Pauses before sensitive, outbound, or high-risk actions." },
  { id: "trusted", label: "Trusted actions", desc: "Allows routine navigation; still enforces physical confirmation on critical actions." },
];

export default function VisionPage() {
  const { toggleCommandBar, pushToast } = useAppStore();
  const [monitors, setMonitors] = useState<VisionMonitorInfo[]>([]);
  const [selectedMonitorId, setSelectedMonitorId] = useState("primary");
  const [capture, setCapture] = useState<GatedCaptureReply | null>(null);
  const [previewUrl, setPreviewUrl] = useState<string | null>(null);
  const [autoObserve, setAutoObserve] = useState(false);
  const [expanded, setExpanded] = useState(false);

  const [status, setStatus] = useState<EmbeddedStatusPayload | null>(null);
  const [mode, setMode] = useState<VisionExecutionMode>("guide");
  const [objective, setObjective] = useState("");
  const [running, setRunning] = useState(false);
  const [busyGate, setBusyGate] = useState(false);
  const [lastResult, setLastResult] = useState<VisionModeResult | null>(null);
  const [annotations, setAnnotations] = useState<VisionDetectedElement[]>([]);
  const [captureError, setCaptureError] = useState<string | null>(null);

  const [permsOpen, setPermsOpen] = useState(false);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [listening, setListening] = useState(false);

  const handleVoiceCommand = async () => {
    if (!isTauriRuntime()) {
      pushToast({ title: "Voice offline in browser preview", tone: "warning" });
      return;
    }
    if (listening) {
      setListening(false);
      try {
        const stopped = await alphaIpc.voiceStopRecording();
        if (stopped.transcript) {
          setObjective(stopped.transcript);
          const out = await alphaIpc.voiceProcessTranscript(stopped.transcript, mode, true);
          pushToast({ title: "Voice command processed", description: out.message, tone: "info" });
          await loadEmbeddedState();
        } else if (stopped.error) {
          pushToast({ title: "Transcription unavailable", description: stopped.error, tone: "warning" });
        }
      } catch (err) {
        pushToast({ title: "Voice error", description: String(err), tone: "error" });
      }
      return;
    }
    try {
      await alphaIpc.voiceStartRecording();
      setListening(true);
      pushToast({ title: "Listening for desktop voice command", description: "Click again to transcribe and run.", tone: "info" });
    } catch (err) {
      pushToast({ title: "Microphone unavailable", description: String(err), tone: "warning" });
    }
  };

  const loadEmbeddedState = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const [mons, st] = await Promise.all([
        alphaIpc.visionListMonitors(),
        alphaIpc.visionEmbeddedStatus(),
      ]);
      setMonitors(mons);
      if (st) setStatus(st as EmbeddedStatusPayload);
    } catch (err) {
      setCaptureError(String(err));
    }
  }, []);

  const refreshFrame = useCallback(
    async (force = false) => {
      if (!isTauriRuntime()) return;
      try {
        setCaptureError(null);
        const reply = await alphaIpc.visionCaptureGated(selectedMonitorId, force);
        setCapture(reply);
        if (reply.data_url) setPreviewUrl(reply.data_url);
        const st = await alphaIpc.visionEmbeddedStatus();
        if (st) setStatus(st as EmbeddedStatusPayload);
      } catch (err) {
        setCaptureError(String(err));
      }
    },
    [selectedMonitorId]
  );

  useEffect(() => {
    void loadEmbeddedState();
  }, [loadEmbeddedState]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | null = null;
    void listen("alpha://vision-event", () => {
      void loadEmbeddedState();
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [loadEmbeddedState]);

  useEffect(() => {
    if (!autoObserve || !isTauriRuntime()) return;
    void refreshFrame(true);
    const id = window.setInterval(() => {
      void refreshFrame(false);
    }, 1500);
    return () => window.clearInterval(id);
  }, [autoObserve, refreshFrame]);

  const safetyState = status?.safety?.state ?? (isTauriRuntime() ? "IDLE" : "OFFLINE");
  const pendingApproval = status?.safety?.pending_confirmation ?? null;
  const auditTail = (status?.safety?.audit_tail ?? []).slice().reverse();
  const permissionProfile = status?.permission_profile ?? "approval_required";
  const activeMonitor =
    monitors.find((m) => m.id === selectedMonitorId) ??
    monitors.find((m) => m.is_primary) ??
    monitors[0] ??
    null;

  const handleRunMode = async () => {
    const promptText = objective.trim() || "Describe what is currently visible on this display.";
    if (!isTauriRuntime()) {
      pushToast({
        title: "Desktop runtime offline",
        description: "Launch ALPHA CODE Desktop via Tauri to inspect or operate your screen.",
        tone: "warning",
      });
      return;
    }
    setRunning(true);
    try {
      const res = await alphaIpc.visionRunMode(mode, promptText, selectedMonitorId);
      setLastResult(res);
      if (res.observation?.ui_elements) {
        setAnnotations(res.observation.ui_elements.slice(0, 24));
      } else {
        setAnnotations([]);
      }
      await refreshFrame(true);
      pushToast({
        title:
          res.status === "plan_ready"
            ? "Dry-run plan ready for review"
            : res.status === "background_unavailable"
              ? "Background mode unavailable"
              : res.status === "needs_approval"
                ? "Confirmation required"
                : res.status === "completed"
                  ? "Desktop task finished"
                  : `Desktop status: ${res.status}`,
        description: res.summary,
        tone:
          res.status === "completed" || res.status === "plan_ready"
            ? "success"
            : res.status === "background_unavailable" || res.status === "needs_approval"
              ? "warning"
              : "error",
      });
    } catch (err) {
      pushToast({ title: "Desktop task failed", description: String(err), tone: "error" });
    } finally {
      setRunning(false);
    }
  };

  const handleApprovePlan = async () => {
    if (!lastResult?.task_id || !isTauriRuntime()) return;
    setRunning(true);
    try {
      const res = await alphaIpc.visionApprovePlan(lastResult.task_id, selectedMonitorId);
      setLastResult(res);
      await loadEmbeddedState();
      pushToast({ title: "Plan executed", description: res.summary, tone: res.status === "completed" ? "success" : "warning" });
    } catch (err) {
      pushToast({ title: "Could not execute plan", description: String(err), tone: "error" });
    } finally {
      setRunning(false);
    }
  };

  const handleSafetyAction = async (action: "pause" | "resume" | "stop" | "reset") => {
    if (!isTauriRuntime()) return;
    try {
      const next = await alphaIpc.visionEmbeddedAction(action);
      setStatus(next as EmbeddedStatusPayload);
      pushToast({
        title:
          action === "stop"
            ? "Emergency stop active"
            : action === "pause"
              ? "Automation paused"
              : action === "resume"
                ? "Automation resumed"
                : "Session reset to ready",
        tone: action === "stop" ? "warning" : "info",
      });
    } catch (err) {
      pushToast({ title: `Could not ${action}`, description: String(err), tone: "error" });
    }
  };

  const handleTakeControl = async () => {
    if (!isTauriRuntime()) return;
    try {
      const next = await alphaIpc.visionTakeControl("User clicked Take Control in Desktop view");
      setStatus(next as EmbeddedStatusPayload);
      setAutoObserve(false);
      pushToast({ title: "You have control", description: "Automation paused and held inputs released.", tone: "info" });
    } catch (err) {
      pushToast({ title: "Take Control failed", description: String(err), tone: "error" });
    }
  };

  const handleGateDecision = async (decision: "allow" | "deny" | null) => {
    if (!pendingApproval || !decision || busyGate) return;
    setBusyGate(true);
    try {
      const next = await alphaIpc.visionEmbeddedConfirm(pendingApproval.ticket_id, decision === "allow");
      setStatus(next as EmbeddedStatusPayload);
      pushToast({
        title: decision === "allow" ? "Action approved" : "Action denied — session paused",
        tone: decision === "allow" ? "success" : "info",
      });
    } catch (err) {
      pushToast({ title: "Confirmation rejected", description: String(err), tone: "error" });
    } finally {
      setBusyGate(false);
    }
  };

  const handleProfileChange = async (profile: "read_only" | "approval_required" | "trusted") => {
    if (!isTauriRuntime()) return;
    try {
      await alphaIpc.visionEmbeddedSetProfile(profile);
      await loadEmbeddedState();
      pushToast({ title: `Permission profile: ${profile.replace("_", " ")}`, tone: "info" });
    } catch (err) {
      pushToast({ title: "Could not change permissions", description: String(err), tone: "error" });
    }
  };

  const statusTone =
    safetyState === "STOPPED" || safetyState === "FAILED"
      ? "error"
      : safetyState === "PAUSED" || safetyState === "REVIEWING"
        ? "warning"
        : safetyState === "EXECUTING" || safetyState === "OBSERVING"
          ? "accent"
          : "neutral";

  return (
    <div className="mx-auto max-w-[1120px] px-6 py-8 md:px-10 md:py-9 space-y-6">
      {/* Header */}
      <AnimatedContent>
        <div className="flex flex-wrap items-start justify-between gap-4 border-b border-[var(--border-subtle)] pb-5">
          <div>
            <div className="mb-2 text-[var(--text-primary)]">
              <AlphaVisionWordmark />
            </div>
            <h1 className="type-page-title">Desktop</h1>
            <p className="mt-1.5 max-w-[60ch] text-[13.5px] text-[var(--text-secondary)]">
              Let ALPHA see your screen, explain what is happening, plan a dry run, or act with safety confirmations. Press <kbd className="font-mono text-[11px] rounded border border-[var(--border)] px-1">Esc</kbd> anytime to stop.
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <StatusBadge tone={statusTone} dot>
              {safetyState}
            </StatusBadge>
            <Button
              variant={listening ? "primary" : "secondary"}
              size="sm"
              disabled={!isTauriRuntime()}
              onClick={() => void handleVoiceCommand()}
            >
              {listening ? <MicOff className="h-3.5 w-3.5" aria-hidden="true" /> : <Mic className="h-3.5 w-3.5" aria-hidden="true" />}
              {listening ? "Stop listening" : "Voice command"}
            </Button>
            <Button variant="secondary" size="sm" onClick={toggleCommandBar}>
              <Monitor className="h-3.5 w-3.5" aria-hidden="true" />
              Command Bar (Ctrl+Shift+Space)
            </Button>
          </div>
        </div>
      </AnimatedContent>

      {/* Safety Control Strip — Always Visible */}
      <AnimatedContent delay={0.02}>
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] px-4 py-3">
          <div className="flex flex-wrap items-center gap-2 text-[12px] text-[var(--text-secondary)]">
            <Shield className="h-4 w-4 text-[var(--text-primary)]" aria-hidden="true" />
            <span>
              Active app:{" "}
              <strong className="font-medium text-[var(--text-primary)]">
                {capture?.active_window_title ?? status?.active_window?.title ?? "Not captured yet"}
              </strong>
            </span>
            {capture && (
              <span className="font-mono text-[11px] text-[var(--text-tertiary)]">
                · {capture.width}×{capture.height}
                {activeMonitor ? ` @ ${activeMonitor.scale_factor.toFixed(2)}x DPI` : ""}
                {capture.changed ? " · changed" : " · unchanged"}
              </span>
            )}
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            {safetyState === "PAUSED" ? (
              <Button variant="secondary" size="sm" disabled={!isTauriRuntime()} onClick={() => void handleSafetyAction("resume")}>
                <Play className="h-3 w-3" aria-hidden="true" />
                Resume
              </Button>
            ) : (
              <Button variant="secondary" size="sm" disabled={!isTauriRuntime()} onClick={() => void handleSafetyAction("pause")}>
                <Pause className="h-3 w-3" aria-hidden="true" />
                Pause
              </Button>
            )}
            <Button variant="secondary" size="sm" disabled={!isTauriRuntime()} onClick={() => void handleTakeControl()}>
              <Hand className="h-3 w-3" aria-hidden="true" />
              Take Control
            </Button>
            {safetyState === "STOPPED" ? (
              <Button variant="secondary" size="sm" disabled={!isTauriRuntime()} onClick={() => void handleSafetyAction("reset")}>
                Reset
              </Button>
            ) : (
              <Button variant="danger" size="sm" disabled={!isTauriRuntime()} onClick={() => void handleSafetyAction("stop")}>
                <Square className="h-2.5 w-2.5 fill-current" aria-hidden="true" />
                Stop (Esc)
              </Button>
            )}
          </div>
        </div>
      </AnimatedContent>

      {/* Pending Physical Confirmation Gate */}
      {pendingApproval && (
        <div className="flex justify-center">
          <AgentGate
            title="Approve desktop action?"
            description={`${pendingApproval.requested_by}: ${pendingApproval.summary}`}
            showScope={false}
            reversible={false}
            disabled={busyGate}
            decision={null}
            onDecision={(d) => void handleGateDecision(d)}
            width={460}
          />
        </div>
      )}

      {/* Main Grid: Live Preview + Mode Runner */}
      <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
        {/* Live Screenshot Preview */}
        <section className="space-y-3 lg:col-span-7" aria-label="Live desktop preview">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <label htmlFor="monitor-select" className="text-[12px] text-[var(--text-secondary)]">
                Display
              </label>
              <select
                id="monitor-select"
                value={selectedMonitorId}
                onChange={(e) => setSelectedMonitorId(e.target.value)}
                className="h-8 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 text-[12px] text-[var(--text-primary)]"
              >
                <option value="primary">Primary display</option>
                {monitors.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.name} ({m.rect.width}×{m.rect.height} @ {m.scale_factor.toFixed(2)}x)
                  </option>
                ))}
                <option value="virtual">All displays (virtual desktop)</option>
              </select>
            </div>
            <div className="flex items-center gap-1.5">
              <Button variant="secondary" size="sm" disabled={!isTauriRuntime()} onClick={() => void refreshFrame(true)}>
                <RefreshCw className="h-3 w-3" aria-hidden="true" />
                Capture
              </Button>
              <Button
                variant={autoObserve ? "primary" : "ghost"}
                size="sm"
                disabled={!isTauriRuntime()}
                onClick={() => setAutoObserve((v) => !v)}
              >
                <Eye className="h-3 w-3" aria-hidden="true" />
                {autoObserve ? "Observing" : "Auto"}
              </Button>
              {previewUrl && (
                <Button variant="ghost" size="sm" onClick={() => setExpanded(true)} aria-label="Expand preview">
                  <Maximize2 className="h-3 w-3" aria-hidden="true" />
                </Button>
              )}
            </div>
          </div>

          <div className="relative aspect-video w-full overflow-hidden rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)]">
            {previewUrl ? (
              <>
                <img
                  src={previewUrl}
                  alt="Live desktop capture preview"
                  className="h-full w-full object-contain bg-[#08090B]"
                />
                {annotations.length > 0 && capture && (
                  <div className="pointer-events-none absolute inset-0" aria-hidden="true">
                    {annotations.map((el) => {
                      const left = (el.bbox.x / Math.max(capture.orig_width, 1)) * 100;
                      const top = (el.bbox.y / Math.max(capture.orig_height, 1)) * 100;
                      const width = (el.bbox.width / Math.max(capture.orig_width, 1)) * 100;
                      const height = (el.bbox.height / Math.max(capture.orig_height, 1)) * 100;
                      return (
                        <div
                          key={el.id}
                          style={{
                            left: `${Math.max(0, Math.min(left, 98))}%`,
                            top: `${Math.max(0, Math.min(top, 98))}%`,
                            width: `${Math.max(1, Math.min(width, 100 - left))}%`,
                            height: `${Math.max(1, Math.min(height, 100 - top))}%`,
                          }}
                          className="absolute rounded-[2px] border border-[var(--accent)] bg-[var(--accent)]/10"
                        >
                          <span className="absolute -top-4 left-0 truncate bg-[var(--accent)] px-1 text-[9px] text-[var(--accent-ink)]">
                            {el.label.slice(0, 20)}
                          </span>
                        </div>
                      );
                    })}
                  </div>
                )}
              </>
            ) : (
              <div className="flex h-full flex-col items-center justify-center gap-2 p-6 text-center">
                <Monitor className="h-7 w-7 text-[var(--text-tertiary)]" aria-hidden="true" />
                <p className="text-[13px] text-[var(--text-primary)]">
                  {isTauriRuntime() ? "No screenshot captured yet" : "Desktop preview offline in browser"}
                </p>
                <p className="max-w-[40ch] text-[12px] text-[var(--text-secondary)]">
                  {isTauriRuntime()
                    ? "Click Capture or run Guide mode to take a real change-gated frame of your screen."
                    : "Launch ALPHA CODE Desktop via Tauri to capture your real local display. No placeholder images are shown."}
                </p>
              </div>
            )}
          </div>

          {captureError && (
            <p role="alert" className="text-[12px] text-[var(--error)]">
              {captureError}
            </p>
          )}
        </section>

        {/* 4-Mode Control Column */}
        <section className="space-y-4 lg:col-span-5" aria-label="Desktop modes and task runner">
          <div>
            <span className="type-eyebrow mb-2 block">Execution mode</span>
            <div className="grid grid-cols-2 gap-2" role="radiogroup" aria-label="ALPHA VISION mode">
              {MODES.map((m) => {
                const active = mode === m.id;
                return (
                  <button
                    key={m.id}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    onClick={() => setMode(m.id)}
                    className={cn(
                      "rounded-[var(--radius-sm)] border px-3 py-2.5 text-left transition-colors cursor-pointer",
                      active
                        ? "border-[var(--accent)] bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                        : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:border-[var(--border)] hover:text-[var(--text-primary)]"
                    )}
                  >
                    <span className="block text-[12.5px] font-medium text-[var(--text-primary)]">
                      {m.label}
                    </span>
                    <span className="mt-0.5 block text-[11px] leading-[1.35] text-[var(--text-secondary)]">
                      {m.id === "guide"
                        ? "Read & annotate"
                        : m.id === "dry_run"
                          ? "Plan without acting"
                          : m.id === "act"
                            ? "Operate safely"
                            : "Isolated check"}
                    </span>
                  </button>
                );
              })}
            </div>
            <p className="mt-2 text-[12px] leading-[1.45] text-[var(--text-secondary)]">
              {MODES.find((m) => m.id === mode)?.summary}
            </p>
          </div>

          <div className="space-y-2">
            <label htmlFor="vision-objective" className="type-eyebrow block">
              Instruction
            </label>
            <textarea
              id="vision-objective"
              rows={3}
              value={objective}
              onChange={(e) => setObjective(e.target.value)}
              placeholder="e.g. Inspect this window and point out the settings button…"
              className="w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] px-3 py-2 text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] focus:border-[var(--accent)] focus:outline-none"
            />
            <div className="flex items-center justify-between gap-2">
              {running ? (
                <LatticeLoader
                  status="working"
                  label={mode === "guide" ? "Inspecting display" : mode === "dry_run" ? "Preparing plan" : "Running safely"}
                  pattern="orbit"
                  cellSize={4}
                  gap={1.5}
                  fontSize={12}
                  color="var(--text-body)"
                  dotColor="var(--accent)"
                />
              ) : (
                <span className="text-[11px] text-[var(--text-tertiary)]">
                  HUD excluded from capture when supported
                </span>
              )}
              <Button variant="primary" size="sm" disabled={running || !isTauriRuntime()} onClick={() => void handleRunMode()}>
                Run {MODES.find((m) => m.id === mode)?.label}
              </Button>
            </div>
          </div>

          {/* Mode Result / Dry-Run Plan Review / Honest Background Disclosure */}
          {lastResult && (
            <div className="rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-4 space-y-3">
              <div className="flex items-center justify-between gap-2">
                <span className="text-[12.5px] font-medium text-[var(--text-primary)]">
                  {lastResult.status === "plan_ready"
                    ? "Dry-run plan ready"
                    : lastResult.status === "background_unavailable"
                      ? "Background automation unavailable"
                      : `Result · ${lastResult.status}`}
                </span>
                <span className="font-mono text-[10.5px] text-[var(--text-tertiary)]">
                  {lastResult.actions_executed} action(s)
                </span>
              </div>
              <p className="text-[12px] leading-[1.5] text-[var(--text-secondary)]">
                {lastResult.summary}
              </p>

              {lastResult.status === "background_unavailable" && (
                <div className="flex items-start gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-elevated)] p-2.5 text-[11.5px] text-[var(--text-secondary)]">
                  <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--warning)]" aria-hidden="true" />
                  <div className="space-y-2">
                    <p>ALPHA CODE will never pretend foreground mouse moves are background execution.</p>
                    <Button variant="secondary" size="sm" onClick={() => setMode("act")}>
                      Switch to Act mode
                    </Button>
                  </div>
                </div>
              )}

              {lastResult.status === "plan_ready" && lastResult.plan && (
                <div className="space-y-2 border-t border-[var(--border-subtle)] pt-2.5">
                  {lastResult.plan.steps.length === 0 ? (
                    <p className="text-[11.5px] text-[var(--text-tertiary)]">
                      Observation-only plan (no input steps queued).
                    </p>
                  ) : (
                    <ol className="space-y-1.5 text-[11.5px]">
                      {lastResult.plan.steps.map((s) => (
                        <li key={s.index} className="flex items-start justify-between gap-2">
                          <span className="text-[var(--text-primary)]">
                            {s.index}. {s.description}
                          </span>
                          <StatusBadge tone={s.requires_confirmation ? "warning" : "neutral"}>
                            {s.risk_level}
                          </StatusBadge>
                        </li>
                      ))}
                    </ol>
                  )}
                  <div className="flex justify-end gap-2 pt-1">
                    <Button variant="ghost" size="sm" onClick={() => setLastResult(null)}>
                      Cancel
                    </Button>
                    <Button variant="primary" size="sm" disabled={running} onClick={() => void handleApprovePlan()}>
                      <Check className="h-3 w-3" aria-hidden="true" />
                      Approve & Run
                    </Button>
                  </div>
                </div>
              )}
            </div>
          )}
        </section>
      </div>

      {/* Collapsible Permissions & Action History */}
      <div className="divide-y divide-[var(--border-subtle)] border-y border-[var(--border-subtle)]">
        <section>
          <button
            type="button"
            onClick={() => setPermsOpen((v) => !v)}
            aria-expanded={permsOpen}
            className="flex w-full items-center justify-between py-3 text-left text-[13px] font-medium text-[var(--text-primary)] cursor-pointer"
          >
            <span className="flex items-center gap-2">
              {permsOpen ? <ChevronDown className="h-3.5 w-3.5" /> : <ChevronRight className="h-3.5 w-3.5" />}
              Desktop permissions
            </span>
            <span className="font-mono text-[11px] text-[var(--text-tertiary)]">
              {permissionProfile.replace("_", " ")}
            </span>
          </button>
          {permsOpen && (
            <div className="grid grid-cols-1 gap-2 pb-4 sm:grid-cols-3">
              {PERMISSION_OPTIONS.map((opt) => {
                const active = permissionProfile === opt.id;
                return (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() => void handleProfileChange(opt.id)}
                    className={cn(
                      "rounded-[var(--radius-sm)] border p-3 text-left transition-colors cursor-pointer",
                      active
                        ? "border-[var(--accent)] bg-[var(--bg-elevated)]"
                        : "border-[var(--border-subtle)] hover:border-[var(--border)]"
                    )}
                  >
                    <p className="text-[12.5px] font-medium text-[var(--text-primary)]">{opt.label}</p>
                    <p className="mt-1 text-[11.5px] text-[var(--text-secondary)]">{opt.desc}</p>
                  </button>
                );
              })}
            </div>
          )}
        </section>

        <section>
          <button
            type="button"
            onClick={() => setHistoryOpen((v) => !v)}
            aria-expanded={historyOpen}
            className="flex w-full items-center justify-between py-3 text-left text-[13px] font-medium text-[var(--text-primary)] cursor-pointer"
          >
            <span className="flex items-center gap-2">
              {historyOpen ? <ChevronDown className="h-3.5 w-3.5" /> : <ChevronRight className="h-3.5 w-3.5" />}
              Desktop action history
            </span>
            <span className="font-mono text-[11px] text-[var(--text-tertiary)]">{auditTail.length}</span>
          </button>
          {historyOpen && (
            <div className="pb-4">
              {auditTail.length === 0 ? (
                <p className="text-[12px] text-[var(--text-tertiary)]">No desktop events recorded yet.</p>
              ) : (
                <ul className="max-h-56 divide-y divide-[var(--border-subtle)] overflow-y-auto text-[12px]">
                  {auditTail.map((ev) => (
                    <li key={ev.seq} className="flex items-baseline justify-between gap-3 py-2">
                      <span className="min-w-0">
                        <span className="font-medium text-[var(--text-primary)]">{ev.event.replaceAll("_", " ")}</span>
                        <span className="ml-2 text-[var(--text-secondary)]">{ev.detail}</span>
                      </span>
                      <span className="shrink-0 font-mono text-[10.5px] text-[var(--text-tertiary)]">
                        {new Date(ev.timestamp_ms).toLocaleTimeString()}
                      </span>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}
        </section>
      </div>

      {/* Expanded Preview Modal */}
      {expanded && previewUrl && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label="Expanded desktop preview"
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 p-6"
          onClick={() => setExpanded(false)}
        >
          <div className="relative max-h-full max-w-6xl w-full" onClick={(e) => e.stopPropagation()}>
            <button
              type="button"
              onClick={() => setExpanded(false)}
              aria-label="Close expanded preview"
              className="absolute right-3 top-3 z-10 flex h-8 w-8 items-center justify-center rounded-full bg-black/70 text-white hover:bg-black cursor-pointer"
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </button>
            <img src={previewUrl} alt="Expanded desktop screenshot" className="max-h-[86vh] w-full object-contain rounded-[var(--radius-md)]" />
          </div>
        </div>
      )}
    </div>
  );
}
