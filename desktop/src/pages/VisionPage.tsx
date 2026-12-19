import { useEffect, useState } from "react";
import {
  Camera,
  Mic,
  MicOff,
  Monitor,
  OctagonX,
  Pause,
  Play,
  RotateCcw,
} from "lucide-react";
import { AnimatedContent } from "../components/alpha-motion";
import { AgentGate, LatticeLoader } from "../components/react-bits";
import { Button, EmptyState, Input, PageHeader, StatusBadge } from "../components/ui";
import { useAppStore } from "../lib/app-store";
import { alphaIpc } from "../lib/ipc";
import { friendlyVisionState } from "../lib/utils";

export default function VisionPage() {
  const { vision, refreshVision, pushToast } = useAppStore();
  const [busy, setBusy] = useState(false);
  const [commandDraft, setCommandDraft] = useState("");
  const [captureTarget, setCaptureTarget] = useState("primary_monitor");
  const [permissionProfile, setPermissionProfile] = useState("approval_required");
  const [perception, setPerception] = useState<import("../lib/types").VisionObservation | null>(null);
  const [frameHistory, setFrameHistory] = useState<import("../lib/types").VisionFrameHistoryEntry[]>([]);

  const handleLoadPerception = async () => {
    if (!vision?.reachable) return;
    setBusy(true);
    try {
      const [obs, frames] = await Promise.all([
        alphaIpc.visionGetPerception(),
        alphaIpc.visionGetFrames(),
      ]);
      setPerception(obs);
      setFrameHistory(frames.frames ?? []);
      await refreshVision();
      pushToast({ title: "Perception updated", description: obs.summary, tone: "info" });
    } catch (err) {
      pushToast({ title: "Perception inspection failed", description: String(err), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  const handlePolicyChange = async (next: string) => {
    setPermissionProfile(next);
    if (!vision?.reachable) return;
    try {
      await alphaIpc.visionSetPolicy(next, vision.local_only);
      pushToast({ title: `Vision policy set to ${next}`, tone: "success" });
    } catch (err) {
      pushToast({ title: "Could not update policy", description: String(err), tone: "error" });
    }
  };

  const handleCaptureTarget = async () => {
    if (!vision?.reachable) return;
    setBusy(true);
    try {
      await alphaIpc.visionObserveTarget(captureTarget);
      await refreshVision();
      pushToast({ title: `Captured target: ${captureTarget}`, tone: "info" });
    } catch (err) {
      pushToast({ title: "Targeted capture failed", description: String(err), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  const handleDelegateCommand = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!commandDraft.trim() || !vision?.reachable) return;
    setBusy(true);
    try {
      await alphaIpc.visionDelegateCommand(commandDraft.trim(), false);
      setCommandDraft("");
      await refreshVision();
      pushToast({
        title: "Command submitted to SafetyController",
        description: "Review Vision state or approval queue for verification.",
        tone: "info",
      });
    } catch (err) {
      pushToast({ title: "Vision command rejected", description: String(err), tone: "warning" });
      await refreshVision();
    } finally {
      setBusy(false);
    }
  };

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
      const msg = String(e);
      const lower = msg.toLowerCase();
      const title = lower.includes("409") || lower.includes("mismatch")
        ? "Approval rejected — ticket invalid or expired"
        : approve
          ? "Approval failed"
          : "Denial failed";
      pushToast({ title, description: msg, tone: "error" });
      await refreshVision();
    } finally {
      setBusy(false);
    }
  };

  const micBlockedByMode = Boolean(vision?.reachable) && vision?.voice_mode === "text_only";

  const toggleMic = async () => {
    if (!vision) return;
    if (!vision.mic_streaming && micBlockedByMode) {
      pushToast({
        title: "Microphone unavailable in text-only mode",
        description: "Configure ALPHA VISION with a voice backend (e.g. local_whisper) to enable streaming.",
        tone: "warning",
      });
      return;
    }
    setBusy(true);
    try {
      await alphaIpc.visionSetMic(!vision.mic_streaming);
      await refreshVision();
    } catch (e) {
      pushToast({ title: "Could not change microphone state", description: String(e), tone: "error" });
      await refreshVision();
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="mx-auto max-w-[1140px] px-6 py-9 md:px-10">
      <PageHeader
        eyebrow="Desktop Automation"
        title="Vision"
        description="Live desktop observation and human-approved control with instant emergency stop."
        actions={
          <div className="flex flex-wrap items-center gap-3">
            {isCapturing && (
              <LatticeLoader
                status="working"
                label="Capturing screen"
                pattern="orbit"
                cellSize={4}
                gap={1.5}
                fontSize={11.5}
                color="var(--text-body)"
                dotColor="var(--accent)"
                showTimer
              />
            )}
            {vision?.mic_streaming && <StatusBadge tone="error">Microphone live</StatusBadge>}
            <StatusBadge tone={st.tone}>{st.label}</StatusBadge>
          </div>
        }
      />

      {/* Minimal hairline safety control strip */}
      <div className="mb-6 flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border-subtle)] pb-4">
        <div className="flex flex-wrap items-center gap-2">
          {!vision?.reachable ? (
            <Button variant="primary" size="sm" disabled={busy} onClick={() => void runAction("start")}>
              <Play className="h-3 w-3" aria-hidden="true" />
              Start session
            </Button>
          ) : (
            <>
              <Button variant="secondary" size="sm" disabled={busy} onClick={() => void runAction("observe")}>
                <Camera className="h-3 w-3" aria-hidden="true" />
                Capture frame
              </Button>
              {vision.state.toUpperCase() === "PAUSED" ? (
                <Button variant="primary" size="sm" disabled={busy} onClick={() => void runAction("resume")}>
                  <Play className="h-3 w-3" aria-hidden="true" />
                  Resume
                </Button>
              ) : vision.state.toUpperCase() === "STOPPED" ? (
                <Button variant="secondary" size="sm" disabled={busy} onClick={() => void runAction("reset")}>
                  <RotateCcw className="h-3 w-3" aria-hidden="true" />
                  Reset stop
                </Button>
              ) : (
                <Button variant="secondary" size="sm" disabled={busy} onClick={() => void runAction("pause")}>
                  <Pause className="h-3 w-3" aria-hidden="true" />
                  Pause
                </Button>
              )}
              <Button
                variant="secondary"
                size="sm"
                disabled={busy}
                title={micBlockedByMode ? "Voice mode is text_only — microphone streaming disabled" : undefined}
                onClick={() => void toggleMic()}
              >
                {vision.mic_streaming ? (
                  <MicOff className="h-3 w-3 text-[var(--error)]" aria-hidden="true" />
                ) : (
                  <Mic className="h-3 w-3" aria-hidden="true" />
                )}
                {vision.mic_streaming ? "Mute mic" : micBlockedByMode ? "Mic (text-only)" : "Enable mic"}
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
          <OctagonX className="h-3.5 w-3.5" aria-hidden="true" />
          Emergency stop
        </Button>
      </div>

      {/* Physical approval checkpoint */}
      {vision?.pending_approval && (
        <div className="mb-6 max-w-2xl">
          <AgentGate
            key={vision.pending_approval.ticket_id}
            title="Approve desktop action?"
            description={`${vision.pending_approval.action_summary} — ${vision.pending_approval.reason} (risk: ${vision.pending_approval.risk_level})`}
            decision={null}
            disabled={busy}
            showScope={false}
            reversible={false}
            width="100%"
            radius={10}
            onDecision={(decision) => {
              if (busy) return;
              if (decision === "allow") void handleConfirm(true);
              else if (decision === "deny") void handleConfirm(false);
            }}
          />
        </div>
      )}

      <AnimatedContent className="grid grid-cols-1 gap-8 lg:grid-cols-[minmax(0,1fr)_300px]">
        {/* Real Desktop Frame Surface */}
        <div className="overflow-hidden rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)]">
          <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-4 py-2 text-[11.5px]">
            <span className="flex items-center gap-2 text-[var(--text-primary)]">
              <Monitor className="h-3.5 w-3.5 text-[var(--text-tertiary)]" aria-hidden="true" />
              {vision?.connected_display ?? "Desktop preview"}
            </span>
            <span className="font-mono text-[11px] text-[var(--text-tertiary)]">
              {vision?.display_server ?? "unavailable"}
            </span>
          </div>

          <div className="flex min-h-[380px] items-center justify-center bg-[var(--bg-app)] p-6">
            {vision?.preview_data_url ? (
              <img
                src={vision.preview_data_url}
                alt="Live captured desktop frame from ALPHA VISION"
                className="max-h-[460px] w-auto rounded-[var(--radius-xs)] border border-[var(--border)] object-contain"
              />
            ) : (
              <EmptyState
                className="w-full border-y-0"
                icon={<Camera className="h-4 w-4" aria-hidden="true" />}
                title={vision?.reachable ? "No frame captured yet" : "ALPHA VISION is not connected"}
                description={
                  vision?.reachable
                    ? "Select Capture frame to record a real on-demand screenshot. No placeholder imagery is shown."
                    : vision?.error ?? "Start a session to launch `alpha vision ui` locally and stream real frames."
                }
              />
            )}
          </div>
        </div>

        {/* Hairline Metadata & Observation Timeline */}
        <aside className="space-y-6 lg:border-l lg:border-[var(--border-subtle)] lg:pl-7">
          <div>
            <h2 className="type-eyebrow mb-3">Session details</h2>
            <dl className="space-y-2.5 text-[12.5px]">
              <div className="flex justify-between gap-3">
                <dt className="text-[var(--text-secondary)]">Active app</dt>
                <dd className="truncate font-medium text-[var(--text-primary)]">
                  {vision?.active_window ?? "None"}
                </dd>
              </div>
              <div className="flex justify-between gap-3">
                <dt className="text-[var(--text-secondary)]">Agent</dt>
                <dd className="truncate text-[var(--text-primary)]">{vision?.active_agent ?? "None"}</dd>
              </div>
              <div className="flex justify-between gap-3">
                <dt className="text-[var(--text-secondary)]">Action</dt>
                <dd className="truncate text-[var(--text-primary)]">{vision?.active_action ?? "Idle"}</dd>
              </div>
              <div className="flex justify-between gap-3">
                <dt className="text-[var(--text-secondary)]">Model</dt>
                <dd className="truncate font-mono text-[11px] text-[var(--text-primary)]">
                  {vision?.provider ?? "—"} {vision?.local_only ? "(local)" : "(remote allowed)"}
                </dd>
              </div>
              <div className="flex justify-between gap-3">
                <dt className="text-[var(--text-secondary)]">Voice mode</dt>
                <dd className="truncate font-mono text-[11px] text-[var(--text-primary)]">
                  {vision?.voice_mode ?? "text_only"}
                </dd>
              </div>
            </dl>
            {(vision?.unsupported_reasons ?? []).length > 0 && (
              <p className="mt-3 border-l-2 border-[var(--warning)] pl-2.5 text-[11.5px] text-[var(--text-secondary)]">
                {vision?.unsupported_reasons.join(" · ")}
              </p>
            )}
          </div>

          <div className="border-t border-[var(--border-subtle)] pt-5">
            <h2 className="type-eyebrow mb-2.5">Delegate command</h2>
            <form onSubmit={handleDelegateCommand} className="space-y-2">
              <Input
                value={commandDraft}
                onChange={(e) => setCommandDraft(e.target.value)}
                placeholder={vision?.reachable ? "Gated by SafetyController…" : "Start session first…"}
                disabled={!vision?.reachable || busy}
                className="text-[12px]"
              />
              <Button type="submit" size="sm" variant="secondary" disabled={!vision?.reachable || busy || !commandDraft.trim()}>
                Submit to Vision
              </Button>
            </form>
          </div>

          <div className="border-t border-[var(--border-subtle)] pt-5 space-y-2.5">
            <h2 className="type-eyebrow">Perception & policy (v2)</h2>
            <select
              aria-label="Capture target"
              value={captureTarget}
              onChange={(e) => setCaptureTarget(e.target.value)}
              className="h-8 w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-app)] px-2 text-[12px] text-[var(--text-primary)]"
            >
              <option value="primary_monitor">Primary monitor</option>
              <option value="active_window">Active window</option>
              <option value="virtual_desktop">Full virtual desktop</option>
            </select>
            <select
              aria-label="Permission profile"
              value={permissionProfile}
              onChange={(e) => void handlePolicyChange(e.target.value)}
              className="h-8 w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-app)] px-2 text-[12px] text-[var(--text-primary)]"
            >
              <option value="read_only">Policy: Read-only</option>
              <option value="approval_required">Policy: Approval required</option>
              <option value="trusted">Policy: Trusted (still gates Critical)</option>
            </select>
            <div className="flex flex-wrap gap-2">
              <Button size="sm" variant="secondary" disabled={!vision?.reachable || busy} onClick={() => void handleCaptureTarget()}>
                Capture target
              </Button>
              <Button size="sm" variant="secondary" disabled={!vision?.reachable || busy} onClick={() => void handleLoadPerception()}>
                Inspect OCR / UIA
              </Button>
            </div>
            {perception && (
              <div className="space-y-1.5 rounded-[var(--radius-xs)] border border-[var(--border-subtle)] bg-[var(--bg-app)] p-2.5 text-[11px] text-[var(--text-secondary)]">
                <p>OCR: <strong>{perception.ocr.available ? `${perception.ocr.blocks.length} blocks` : "unavailable"}</strong></p>
                <p>A11y: <strong>{perception.accessibility.available ? `${perception.accessibility.flat_count} nodes` : "unavailable"}</strong></p>
                <p>UI elements: <strong>{perception.ui_elements.length}</strong> · Frames: <strong>{frameHistory.length}</strong></p>
              </div>
            )}
          </div>

          <div className="border-t border-[var(--border-subtle)] pt-5">
            <h2 className="type-eyebrow mb-3">Observation log</h2>
            {(vision?.audit_log ?? []).length === 0 ? (
              <p className="text-[12.5px] text-[var(--text-tertiary)]">No actions recorded yet.</p>
            ) : (
              <ul className="max-h-72 divide-y divide-[var(--border-subtle)] overflow-y-auto">
                {vision?.audit_log.slice(0, 20).map((entry, idx) => (
                  <li key={`${entry.timestamp_ms}-${idx}`} className="py-2.5 text-[12px]">
                    <p className="font-medium text-[var(--text-primary)]">{entry.event}</p>
                    <p className="mt-0.5 text-[var(--text-secondary)]">{entry.detail}</p>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </aside>
      </AnimatedContent>
    </div>
  );
}
