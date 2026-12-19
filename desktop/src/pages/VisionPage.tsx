import { useEffect, useState } from "react";
import {
  Camera,
  Check,
  Mic,
  MicOff,
  Monitor,
  OctagonX,
  Pause,
  Play,
  RotateCcw,
  ShieldAlert,
  X,
} from "lucide-react";
import { AnimatedContent } from "../components/alpha-motion";
import { Button, EmptyState, PageHeader, Panel, StatusBadge } from "../components/ui";
import { useAppStore } from "../lib/app-store";
import { alphaIpc } from "../lib/ipc";
import { cn, friendlyVisionState } from "../lib/utils";

export default function VisionPage() {
  const { vision, refreshVision, pushToast } = useAppStore();
  const [busy, setBusy] = useState(false);

  // Limit screenshot refresh frequency (every 3.5s only while reachable & tab visible).
  useEffect(() => {
    const id = window.setInterval(() => {
      if (document.hidden || !vision?.reachable) return;
      void refreshVision();
    }, 3500);
    return () => window.clearInterval(id);
  }, [vision?.reachable, refreshVision]);

  const st = friendlyVisionState(vision?.state ?? "OFFLINE");
  const isCapturing =
    Boolean(vision?.reachable) &&
    ["OBSERVING", "EXECUTING", "VERIFYING"].includes((vision?.state ?? "").toUpperCase());

  const runAction = async (
    action: "start" | "observe" | "pause" | "resume" | "stop" | "reset"
  ) => {
    setBusy(true);
    try {
      await alphaIpc.visionAction(action);
      await refreshVision();
      pushToast({
        title: action === "stop" ? "Emergency stop engaged" : `Vision updated: ${action}`,
        tone: action === "stop" ? "warning" : "info",
      });
    } catch (e) {
      pushToast({ title: "Vision action failed", description: String(e), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  const handleConfirm = async (approve: boolean) => {
    if (!vision?.pending_approval) return;
    setBusy(true);
    try {
      await alphaIpc.visionConfirm(vision.pending_approval.ticket_id, approve);
      await refreshVision();
      pushToast({
        title: approve ? "Action approved" : "Action denied — paused",
        tone: approve ? "success" : "warning",
      });
    } catch (e) {
      pushToast({ title: "Approval update failed", description: String(e), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  const toggleMic = async () => {
    if (!vision) return;
    setBusy(true);
    try {
      await alphaIpc.visionSetMic(!vision.mic_streaming);
      await refreshVision();
    } catch (e) {
      pushToast({ title: "Could not change microphone state", description: String(e), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="mx-auto max-w-6xl px-6 py-8">
      <PageHeader
        eyebrow="Desktop Automation"
        title="ALPHA VISION"
        description="Observe and verify live desktop software with physical human approval and instant emergency stop."
        actions={
          <div className="flex flex-wrap items-center gap-2">
            {isCapturing && (
              <StatusBadge tone="accent">Screen capture active</StatusBadge>
            )}
            {vision?.mic_streaming && (
              <StatusBadge tone="error">Microphone live</StatusBadge>
            )}
            <StatusBadge tone={st.tone}>{st.label}</StatusBadge>
          </div>
        }
      />

      {/* Always-visible safety control strip */}
      <Panel className="mb-5 flex flex-wrap items-center justify-between gap-3 px-4 py-3">
        <div className="flex flex-wrap items-center gap-2">
          {!vision?.reachable ? (
            <Button variant="primary" size="sm" disabled={busy} onClick={() => void runAction("start")}>
              <Play className="h-3.5 w-3.5" aria-hidden="true" />
              Start session
            </Button>
          ) : (
            <>
              <Button variant="secondary" size="sm" disabled={busy} onClick={() => void runAction("observe")}>
                <Camera className="h-3.5 w-3.5" aria-hidden="true" />
                Capture frame
              </Button>
              {vision.state.toUpperCase() === "PAUSED" ? (
                <Button variant="primary" size="sm" disabled={busy} onClick={() => void runAction("resume")}>
                  <Play className="h-3.5 w-3.5" aria-hidden="true" />
                  Resume
                </Button>
              ) : vision.state.toUpperCase() === "STOPPED" ? (
                <Button variant="secondary" size="sm" disabled={busy} onClick={() => void runAction("reset")}>
                  <RotateCcw className="h-3.5 w-3.5" aria-hidden="true" />
                  Reset stop
                </Button>
              ) : (
                <Button variant="secondary" size="sm" disabled={busy} onClick={() => void runAction("pause")}>
                  <Pause className="h-3.5 w-3.5" aria-hidden="true" />
                  Pause
                </Button>
              )}
              <Button variant="secondary" size="sm" disabled={busy} onClick={() => void toggleMic()}>
                {vision.mic_streaming ? (
                  <MicOff className="h-3.5 w-3.5 text-[var(--error)]" aria-hidden="true" />
                ) : (
                  <Mic className="h-3.5 w-3.5" aria-hidden="true" />
                )}
                {vision.mic_streaming ? "Mute mic" : "Enable mic"}
              </Button>
            </>
          )}
        </div>

        <Button
          variant="danger"
          size="sm"
          disabled={busy || !vision?.reachable}
          onClick={() => void runAction("stop")}
        >
          <OctagonX className="h-4 w-4" aria-hidden="true" />
          Emergency stop
        </Button>
      </Panel>

      {/* Human approval prompt banner */}
      {vision?.pending_approval && (
        <Panel className="mb-5 border-[var(--warning-border)] bg-[var(--warning-soft)] p-4">
          <div className="flex flex-wrap items-start justify-between gap-4">
            <div className="flex items-start gap-3">
              <ShieldAlert className="mt-0.5 h-5 w-5 shrink-0 text-[var(--warning)]" aria-hidden="true" />
              <div>
                <h2 className="text-[14px] font-semibold text-[var(--text-primary)]">
                  Approval required before continuing
                </h2>
                <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
                  {vision.pending_approval.action_summary}
                </p>
                <p className="mt-0.5 text-[12px] text-[var(--text-tertiary)]">
                  {vision.pending_approval.reason} (risk: {vision.pending_approval.risk_level})
                </p>
              </div>
            </div>
            <div className="flex gap-2">
              <Button variant="secondary" size="sm" disabled={busy} onClick={() => void handleConfirm(false)}>
                <X className="h-3.5 w-3.5" aria-hidden="true" />
                Deny
              </Button>
              <Button variant="primary" size="sm" disabled={busy} onClick={() => void handleConfirm(true)}>
                <Check className="h-3.5 w-3.5" aria-hidden="true" />
                Approve action
              </Button>
            </div>
          </div>
        </Panel>
      )}

      <AnimatedContent className="grid grid-cols-1 gap-5 lg:grid-cols-3">
        {/* Real Desktop Preview Canvas */}
        <Panel className="overflow-hidden lg:col-span-2">
          <div className="flex items-center justify-between border-b border-[var(--border)] bg-[var(--bg-elevated)] px-4 py-2.5 text-[12px]">
            <span className="flex items-center gap-2 font-medium text-[var(--text-primary)]">
              <Monitor className="h-3.5 w-3.5 text-[var(--text-tertiary)]" aria-hidden="true" />
              {vision?.connected_display ?? "Desktop preview"}
            </span>
            <span className="font-mono text-[11px] text-[var(--text-tertiary)]">
              {vision?.display_server ?? "unavailable"}
            </span>
          </div>

          <div className="flex min-h-[360px] items-center justify-center bg-[var(--bg-app)] p-4">
            {vision?.preview_data_url ? (
              <img
                src={vision.preview_data_url}
                alt="Live captured desktop frame from ALPHA VISION"
                className="max-h-[460px] w-auto rounded-[var(--radius-xs)] border border-[var(--border)] object-contain"
              />
            ) : (
              <EmptyState
                className="w-full border-none bg-transparent"
                icon={<Camera className="h-5 w-5" aria-hidden="true" />}
                title={vision?.reachable ? "No frame captured yet" : "ALPHA VISION is not connected"}
                description={
                  vision?.reachable
                    ? "Click Capture frame to take a real on-demand screenshot. No placeholder images are shown."
                    : vision?.error ?? "Start a session to launch `alpha vision ui` locally and view real captured frames."
                }
              />
            )}
          </div>
        </Panel>

        {/* Details & Observation History */}
        <div className="space-y-4">
          <Panel className="p-4 space-y-2.5 text-[12.5px]">
            <h2 className="text-[13.5px] font-semibold text-[var(--text-primary)]">Session details</h2>
            <div className="flex justify-between gap-2">
              <span className="text-[var(--text-tertiary)]">Active app</span>
              <span className="truncate font-medium text-[var(--text-primary)]">
                {vision?.active_window ?? "None"}
              </span>
            </div>
            <div className="flex justify-between gap-2">
              <span className="text-[var(--text-tertiary)]">Current agent</span>
              <span className="truncate text-[var(--text-primary)]">{vision?.active_agent ?? "None"}</span>
            </div>
            <div className="flex justify-between gap-2">
              <span className="text-[var(--text-tertiary)]">Current action</span>
              <span className="truncate text-[var(--text-primary)]">{vision?.active_action ?? "Idle"}</span>
            </div>
            <div className="flex justify-between gap-2">
              <span className="text-[var(--text-tertiary)]">Vision model</span>
              <span className="truncate font-mono text-[11.5px] text-[var(--text-primary)]">
                {vision?.provider ?? "—"} {vision?.local_only ? "(local)" : ""}
              </span>
            </div>
            {(vision?.unsupported_reasons ?? []).length > 0 && (
              <div className="mt-2 rounded-[var(--radius-xs)] border border-[var(--warning-border)] bg-[var(--warning-soft)] p-2.5 text-[11.5px] text-[var(--text-secondary)]">
                {vision?.unsupported_reasons.join(" · ")}
              </div>
            )}
          </Panel>

          <Panel className="p-4">
            <h2 className="mb-2.5 text-[13.5px] font-semibold text-[var(--text-primary)]">
              Observation history
            </h2>
            {(vision?.audit_log ?? []).length === 0 ? (
              <p className="text-[12.5px] text-[var(--text-tertiary)]">No actions recorded yet.</p>
            ) : (
              <ul className="max-h-60 space-y-2 overflow-y-auto">
                {vision?.audit_log.slice(0, 20).map((entry, idx) => (
                  <li
                    key={`${entry.timestamp_ms}-${idx}`}
                    className={cn(
                      "rounded-[var(--radius-xs)] border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-2 text-[11.5px]"
                    )}
                  >
                    <p className="font-medium text-[var(--text-primary)]">{entry.event}</p>
                    <p className="mt-0.5 text-[var(--text-secondary)]">{entry.detail}</p>
                  </li>
                ))}
              </ul>
            )}
          </Panel>
        </div>
      </AnimatedContent>
    </div>
  );
}
