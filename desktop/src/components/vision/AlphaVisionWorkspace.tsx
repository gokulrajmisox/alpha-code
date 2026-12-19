import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  ArrowLeft,
  ArrowUp,
  ChevronDown,
  ChevronRight,
  Eye,
  Hand,
  MessageSquare,
  Mic,
  MicOff,
  Monitor,
  MousePointerClick,
  Pause,
  Play,
  Shield,
  Square,
  Workflow,
  X,
} from "lucide-react";
import { useAppStore } from "../../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type {
  FrameSnapshotEntry,
  GatedCaptureReply,
  GroundedCandidate,
  GroundingResult,
  ProviderRegistryEntry,
  VisionAnalysisReply,
  VisionDetectedElement,
  VisionExecutionMode,
  VisionModeResult,
  VisionMonitorInfo,
  VisionTimelineEntry,
  VisionWindowSnapshot,
} from "../../lib/types";
import { cn } from "../../lib/utils";
import { AlphaVisionMark } from "../brand/AlphaMark";
import { AgentGate } from "../react-bits";
import { Button, Select } from "../ui";
import { DesktopObservationSurface } from "../vision/DesktopObservationSurface";
import { ExecutionTimeline } from "../vision/ExecutionTimeline";

type StartFlow = "ask" | "watch" | "control" | "automate";

interface EmbeddedPendingConfirmation {
  ticket_id: number;
  summary: string;
  reason: string;
  requested_by: string;
}

interface EmbeddedStatusPayload {
  permission_profile?: "read_only" | "approval_required" | "trusted";
  hud_exclusion_active?: boolean;
  active_window?: { title?: string } | null;
  safety?: {
    state?: string;
    last_stop_reason?: string | null;
    pending_confirmation?: EmbeddedPendingConfirmation | null;
  };
  capabilities?: {
    os?: string;
    display_server?: string;
    screen_capture?: boolean;
    window_capture?: boolean;
    multi_monitor?: boolean;
    hud_exclusion?: boolean;
    mouse_control?: boolean;
    keyboard_control?: boolean;
    physical_input_detection?: boolean;
  };
}

interface TaskStep {
  id: string;
  label: string;
  status: "done" | "active" | "waiting" | "error";
  ts: string;
}

interface ChatTurn {
  id: string;
  role: "user" | "assistant";
  content: string;
  meta?: string;
}

const START_ACTIONS: {
  id: StartFlow;
  title: string;
  description: string;
  icon: React.ComponentType<{ className?: string }>;
  defaultMode: VisionExecutionMode;
}[] = [
  {
    id: "ask",
    title: "Ask Alpha",
    description: "Talk naturally by text or voice using your selected model.",
    icon: MessageSquare,
    defaultMode: "guide",
  },
  {
    id: "watch",
    title: "Watch My Screen",
    description: "Read-only capture that reads your active window, text, and controls.",
    icon: Eye,
    defaultMode: "guide",
  },
  {
    id: "control",
    title: "Control My Desktop",
    description: "Give an instruction, review permissions, and run approved actions.",
    icon: MousePointerClick,
    defaultMode: "act",
  },
  {
    id: "automate",
    title: "Automate a Task",
    description: "Plan a multi-step workflow first, then execute safely step by step.",
    icon: Workflow,
    defaultMode: "dry_run",
  },
];

const PERMISSION_OPTIONS: { id: "read_only" | "approval_required" | "trusted"; label: string; desc: string }[] = [
  { id: "read_only", label: "Read only", desc: "Capture and explain only — blocks all desktop actions." },
  { id: "approval_required", label: "Approval required", desc: "Pauses for confirmation before sensitive or high-risk steps." },
  { id: "trusted", label: "Trusted actions", desc: "Routine navigation allowed; critical actions still require confirmation." },
];

export function AlphaVisionWorkspace() {
  const { settings, setProviderModel, toggleCommandBar, pushToast, askConfirm } = useAppStore();
  const reduced = useReducedMotion();

  const [flow, setFlow] = useState<StartFlow | null>(null);
  const [mode, setMode] = useState<VisionExecutionMode>("guide");
  const [showScreen, setShowScreen] = useState(false);
  const [drawer, setDrawer] = useState<null | "permissions" | "history">(null);
  const [inspectorOpen, setInspectorOpen] = useState(false);

  const [monitors, setMonitors] = useState<VisionMonitorInfo[]>([]);
  const [windows, setWindows] = useState<VisionWindowSnapshot[]>([]);
  const [selectedTarget, setSelectedTarget] = useState("primary");
  const [capture, setCapture] = useState<GatedCaptureReply | null>(null);
  const [previewUrl, setPreviewUrl] = useState<string | null>(null);
  const [snapshots, setSnapshots] = useState<FrameSnapshotEntry[]>([]);
  const [selectedSnapshotId, setSelectedSnapshotId] = useState<number | null>(null);
  const [autoObserve, setAutoObserve] = useState(false);
  const [captureError, setCaptureError] = useState<string | null>(null);

  const [status, setStatus] = useState<EmbeddedStatusPayload | null>(null);
  const [registry, setRegistry] = useState<ProviderRegistryEntry[]>([]);
  const [providerId, setProviderId] = useState("");

  const [input, setInput] = useState("");
  const [taskTitle, setTaskTitle] = useState("");
  const [turns, setTurns] = useState<ChatTurn[]>([]);
  const [steps, setSteps] = useState<TaskStep[]>([]);
  const [running, setRunning] = useState(false);
  const [listening, setListening] = useState(false);
  const [busyGate, setBusyGate] = useState(false);

  const [lastResult, setLastResult] = useState<VisionModeResult | null>(null);
  const [lastAnalysis, setLastAnalysis] = useState<VisionAnalysisReply | null>(null);
  const [grounding, setGrounding] = useState<GroundingResult | null>(null);
  const [highlightedCandidateId, setHighlightedCandidateId] = useState<string | null>(null);
  const [annotations, setAnnotations] = useState<VisionDetectedElement[]>([]);

  const [timeline, setTimeline] = useState<VisionTimelineEntry[]>([]);
  const [tlQuery, setTlQuery] = useState("");
  const [tlMode, setTlMode] = useState("all");
  const [tlStatus, setTlStatus] = useState("all");

  const promptRef = useRef<HTMLTextAreaElement | null>(null);

  const pushStep = useCallback((label: string, st: TaskStep["status"]) => {
    const ts = new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
    setSteps((prev) => {
      const updated = prev.map((s) => (s.status === "active" && st !== "active" ? { ...s, status: "done" as const } : s));
      return [...updated.slice(-9), { id: `${Date.now()}-${Math.random().toString(36).slice(2, 6)}`, label, status: st, ts }];
    });
  }, []);

  const loadState = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const [mons, wins, st, snaps, reg] = await Promise.all([
        alphaIpc.visionListMonitors(),
        alphaIpc.visionListWindows(),
        alphaIpc.visionEmbeddedStatus(),
        alphaIpc.visionFrameHistory(),
        alphaIpc.listProvidersRegistry(),
      ]);
      setMonitors(mons);
      setWindows(wins);
      if (st) setStatus(st as EmbeddedStatusPayload);
      setSnapshots(snaps);
      if (snaps.length > 0) setPreviewUrl((prev) => prev ?? snaps[0].data_url);
      setRegistry(reg);
      setProviderId((curr) => {
        if (curr && reg.some((p) => p.id === curr)) return curr;
        const firstVision = reg.find((p) => (p.configured || p.local) && p.capabilities.vision);
        return firstVision?.id ?? settings?.default_provider ?? reg[0]?.id ?? "";
      });
    } catch (err) {
      setCaptureError(String(err));
    }
  }, [settings?.default_provider]);

  const loadTimeline = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const rows = await alphaIpc.visionGetTimeline({
        query: tlQuery || undefined,
        modeFilter: tlMode,
        statusFilter: tlStatus,
        limit: 80,
      });
      setTimeline(rows);
    } catch {
      // ignore
    }
  }, [tlQuery, tlMode, tlStatus]);

  const refreshFrame = useCallback(
    async (force = false) => {
      if (!isTauriRuntime()) return;
      try {
        setCaptureError(null);
        const reply = await alphaIpc.visionCaptureGated(selectedTarget, force);
        setCapture(reply);
        if (reply.data_url) {
          setPreviewUrl(reply.data_url);
          setSelectedSnapshotId(reply.frame_id);
        }
        const [st, snaps, wins] = await Promise.all([
          alphaIpc.visionEmbeddedStatus(),
          alphaIpc.visionFrameHistory(),
          alphaIpc.visionListWindows(),
        ]);
        if (st) setStatus(st as EmbeddedStatusPayload);
        setSnapshots(snaps);
        setWindows(wins);
      } catch (err) {
        setCaptureError(String(err));
      }
    },
    [selectedTarget]
  );

  useEffect(() => {
    void loadState();
  }, [loadState]);

  useEffect(() => {
    if (drawer === "history" || inspectorOpen) {
      void loadTimeline();
    }
  }, [drawer, inspectorOpen, loadTimeline]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    void listen<{ kind?: string; payload?: { stage?: string; reason?: string } }>(
      "alpha://vision-event",
      (ev) => {
        const kind = ev.payload?.kind ?? "";
        const detail = ev.payload?.payload?.stage ?? ev.payload?.payload?.reason;
        if (kind === "observing") pushStep(detail || "Observing desktop", "active");
        else if (kind === "grounding") pushStep(detail || "Identifying elements", "active");
        else if (kind === "thinking") pushStep(detail || "Analyzing screen", "active");
        else if (kind === "mode_started") pushStep("Understanding request", "active");
        else if (kind === "plan_approved") pushStep("Performing approved actions", "active");
        else if (kind === "emergency_stop") {
          setRunning(false);
          pushStep(detail || "Stopped by Escape", "error");
        } else if (kind === "error") {
          pushStep(detail || "Error", "error");
        } else if (kind === "completed" || kind === "mode_finished") {
          pushStep("Completed", "done");
          void loadTimeline();
        }
        void loadState();
      }
    ).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, [loadState, loadTimeline, pushStep]);

  useEffect(() => {
    if (!autoObserve || !isTauriRuntime()) return;
    void refreshFrame(true);
    const id = window.setInterval(() => void refreshFrame(false), 1500);
    return () => window.clearInterval(id);
  }, [autoObserve, refreshFrame]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (drawer) {
          setDrawer(null);
        } else if (running) {
          e.preventDefault();
          void handleSafety("stop");
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const safetyState = status?.safety?.state ?? (isTauriRuntime() ? "IDLE" : "OFFLINE");
  const pendingApproval = status?.safety?.pending_confirmation ?? null;
  const permissionProfile = status?.permission_profile ?? "approval_required";
  const activeProvider = useMemo(() => registry.find((p) => p.id === providerId) ?? null, [providerId, registry]);
  const activeModelId = activeProvider ? activeProvider.selected_model || activeProvider.default_model : settings?.default_model || "";
  const activeAppTitle = capture?.active_window_title ?? status?.active_window?.title ?? null;

  const handleStartFlow = async (nextFlow: StartFlow) => {
    const meta = START_ACTIONS.find((a) => a.id === nextFlow)!;
    setFlow(nextFlow);
    setMode(meta.defaultMode);
    setTurns([]);
    setSteps([]);
    setLastResult(null);
    setLastAnalysis(null);
    setGrounding(null);
    setTaskTitle("");
    setShowScreen(nextFlow === "watch" || nextFlow === "control");
    if (nextFlow === "watch" && isTauriRuntime()) {
      await refreshFrame(true);
    }
    window.setTimeout(() => promptRef.current?.focus(), 60);
  };

  const handleSubmit = async (overrideText?: string) => {
    const text = (overrideText ?? input).trim();
    if (!text || running) return;
    setTaskTitle((prev) => prev || text);
    setTurns((prev) => [...prev, { id: `u-${Date.now()}`, role: "user", content: text }]);
    setInput("");

    if (!isTauriRuntime()) {
      setTurns((prev) => [
        ...prev,
        { id: `a-${Date.now()}`, role: "assistant", content: "Desktop bridge is offline in browser preview. Launch the Tauri app to execute real tasks." },
      ]);
      return;
    }

    setRunning(true);
    pushStep("Understanding request", "active");
    try {
      // Ask Alpha -> conversational vision/text analysis (with honest capability check!)
      if (flow === "ask") {
        if (!providerId) {
          throw new Error("No AI provider configured. Open Settings -> Models & providers.");
        }
        if (showScreen || /screen|window|error|visible|image/i.test(text)) {
          const reply = await alphaIpc.visionAnalyzeScreen({
            provider_id: providerId,
            model_id: activeModelId || null,
            prompt: text,
            monitor_id: selectedTarget,
            frame_id: selectedSnapshotId,
          });
          setLastAnalysis(reply);
          setTurns((prev) => [
            ...prev,
            {
              id: `a-${Date.now()}`,
              role: "assistant",
              content: reply.ok ? reply.analysis || "No text returned." : reply.error || "Analysis failed.",
              meta: `${reply.model_id} · ${reply.duration_ms}ms`,
            },
          ]);
        } else {
          const res = await alphaIpc.startExecution({
            session_id: `vision-ask-${Date.now().toString(36)}`,
            prompt: text,
            provider_id: providerId,
            model: activeModelId || null,
            mode: "review",
          });
          setTurns((prev) => [
            ...prev,
            {
              id: `a-${Date.now()}`,
              role: "assistant",
              content: res.status === "FAILED" ? res.error_message || "Could not start." : `Task dispatched (${res.id}). Check Home/Activity for streamed output.`,
              meta: res.model_id ?? undefined,
            },
          ]);
        }
        pushStep("Completed", "done");
        return;
      }

      // Watch My Screen / Control My Desktop / Automate a Task
      const res = await alphaIpc.visionRunMode(mode, text, selectedTarget);
      setLastResult(res);
      if (res.observation?.ui_elements) {
        setAnnotations(res.observation.ui_elements.slice(0, 24));
      } else {
        setAnnotations([]);
      }
      setTurns((prev) => [
        ...prev,
        {
          id: `a-${Date.now()}`,
          role: "assistant",
          content: res.summary,
          meta: `${mode.replace("_", " ")} · ${res.actions_executed} action(s)`,
        },
      ]);
      if (showScreen || flow === "watch") {
        await refreshFrame(true);
      }
      await loadTimeline();
      pushStep(
        res.status === "plan_ready"
          ? "Plan ready — review before running"
          : res.status === "background_unavailable"
            ? "Background automation unavailable"
            : res.status === "needs_approval"
              ? "Waiting for approval"
              : "Verified & completed",
        res.status === "completed" || res.status === "plan_ready" ? "done" : "waiting"
      );
    } catch (err) {
      pushStep(String(err), "error");
      setTurns((prev) => [...prev, { id: `a-${Date.now()}`, role: "assistant", content: String(err) }]);
    } finally {
      setRunning(false);
    }
  };

  const handleAnalyzeWithModel = async () => {
    const promptText = input.trim() || taskTitle || "Describe what is visible on screen and note any errors or key controls.";
    if (!isTauriRuntime() || !providerId) return;
    setRunning(true);
    setShowScreen(true);
    pushStep(`Analyzing screen with ${activeModelId}`, "active");
    try {
      const reply = await alphaIpc.visionAnalyzeScreen({
        provider_id: providerId,
        model_id: activeModelId || null,
        prompt: promptText,
        monitor_id: selectedTarget,
        frame_id: selectedSnapshotId,
      });
      setLastAnalysis(reply);
      setTurns((prev) => [
        ...prev,
        {
          id: `u-${Date.now()}`,
          role: "user",
          content: promptText,
        },
        {
          id: `a-${Date.now() + 1}`,
          role: "assistant",
          content: reply.ok ? reply.analysis || "" : reply.error || "Analysis failed.",
          meta: `${reply.model_id} · ${reply.duration_ms}ms`,
        },
      ]);
      pushStep(reply.ok ? "Visual analysis completed" : "Model capability notice", reply.ok ? "done" : "waiting");
    } catch (err) {
      pushStep(String(err), "error");
    } finally {
      setRunning(false);
    }
  };

  const handleGround = async () => {
    const q = input.trim();
    if (!q || !isTauriRuntime()) return;
    setRunning(true);
    setShowScreen(true);
    pushStep(`Locating "${q}"`, "active");
    try {
      const res = await alphaIpc.visionGroundTarget(q, selectedTarget);
      setGrounding(res);
      setHighlightedCandidateId(res.candidates[0]?.id ?? null);
      setAnnotations([]);
      setTurns((prev) => [
        ...prev,
        { id: `a-${Date.now()}`, role: "assistant", content: res.recommendation, meta: `${res.candidates.length} match(es)` },
      ]);
      await refreshFrame(false);
      pushStep(res.candidates.length > 0 ? "Target grounded" : "No matching control found", "done");
    } catch (err) {
      pushStep(String(err), "error");
    } finally {
      setRunning(false);
    }
  };

  const handleApprovePlan = async () => {
    if (!lastResult?.task_id || !isTauriRuntime()) return;
    setRunning(true);
    pushStep("Performing approved plan", "active");
    try {
      const res = await alphaIpc.visionApprovePlan(lastResult.task_id, selectedTarget);
      setLastResult(res);
      setTurns((prev) => [...prev, { id: `a-${Date.now()}`, role: "assistant", content: res.summary, meta: "act" }]);
      await loadState();
      await loadTimeline();
      pushStep("Completed & verified", "done");
    } catch (err) {
      pushStep(String(err), "error");
      pushToast({ title: "Plan failed", description: String(err), tone: "error" });
    } finally {
      setRunning(false);
    }
  };

  const handleSafety = async (action: "pause" | "resume" | "stop" | "reset") => {
    if (!isTauriRuntime()) return;
    try {
      const next = await alphaIpc.visionEmbeddedAction(action);
      setStatus(next as EmbeddedStatusPayload);
      if (action === "stop") {
        setRunning(false);
        setAutoObserve(false);
        pushStep("Stopped immediately", "error");
      } else if (action === "pause") {
        pushStep("Paused", "waiting");
      } else if (action === "resume") {
        pushStep("Resumed", "active");
      } else if (action === "reset") {
        setSteps([]);
      }
    } catch (err) {
      pushToast({ title: `Could not ${action}`, description: String(err), tone: "error" });
    }
  };

  const handleTakeControl = async () => {
    if (!isTauriRuntime()) return;
    try {
      const next = await alphaIpc.visionTakeControl("User clicked Take Control");
      setStatus(next as EmbeddedStatusPayload);
      setAutoObserve(false);
      setRunning(false);
      pushStep("User took control", "waiting");
    } catch (err) {
      pushToast({ title: "Take Control failed", description: String(err), tone: "error" });
    }
  };

  const handleVoiceToggle = async () => {
    if (!isTauriRuntime()) {
      pushToast({ title: "Voice offline in browser preview", tone: "warning" });
      return;
    }
    if (listening) {
      setListening(false);
      try {
        const stopped = await alphaIpc.voiceStopRecording();
        if (stopped.transcript) {
          setInput(stopped.transcript);
          if (!flow) setFlow("ask");
          window.setTimeout(() => promptRef.current?.focus(), 40);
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
    } catch (err) {
      pushToast({ title: "Microphone unavailable", description: String(err), tone: "warning" });
    }
  };

  const handleGateDecision = async (decision: "allow" | "deny" | null) => {
    if (!pendingApproval || !decision || busyGate) return;
    setBusyGate(true);
    try {
      const next = await alphaIpc.visionEmbeddedConfirm(pendingApproval.ticket_id, decision === "allow");
      setStatus(next as EmbeddedStatusPayload);
      pushStep(decision === "allow" ? "Approved by user" : "Denied — paused", decision === "allow" ? "done" : "waiting");
    } catch (err) {
      pushToast({ title: "Confirmation rejected", description: String(err), tone: "error" });
    } finally {
      setBusyGate(false);
    }
  };

  const handleProfileChange = async (profile: "read_only" | "approval_required" | "trusted") => {
    if (!isTauriRuntime()) return;
    await alphaIpc.visionEmbeddedSetProfile(profile);
    await loadState();
    pushToast({ title: `Permissions: ${profile.replace("_", " ")}`, tone: "info" });
  };

  const handleClearTimeline = () => {
    askConfirm({
      title: "Clear history?",
      description: "Delete all persisted ALPHA VISION execution entries?",
      confirmLabel: "Clear",
      danger: true,
      onConfirm: async () => {
        await alphaIpc.visionClearTimeline();
        setTimeline([]);
      },
    });
  };

  return (
    <div className="relative flex h-full min-h-0 w-full flex-col overflow-hidden bg-[var(--bg-app)]">
      {/* Main Clean Centered Workspace (zero sidebars, zero orbs, zero dashboard chrome) */}
      <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-5 py-6 sm:px-8">
        {/* Pending Approval Gate */}
        {pendingApproval && (
          <div className="mx-auto mb-5 flex w-full max-w-[680px] justify-center">
            <AgentGate
              title="Approve desktop action?"
              description={`${pendingApproval.requested_by}: ${pendingApproval.summary}`}
              showScope={false}
              reversible={false}
              disabled={busyGate}
              decision={null}
              onDecision={(d) => void handleGateDecision(d)}
              width={520}
            />
          </div>
        )}

        {/* STATE 1: IDLE WELCOME — FOUR LARGE, OBVIOUS START ACTIONS */}
        {flow === null ? (
          <div className="mx-auto flex w-full max-w-[760px] flex-1 flex-col justify-center gap-10 py-6">
            <div className="space-y-3 text-center">
              <div className="inline-flex items-center gap-2.5 text-[var(--text-primary)]">
                <AlphaVisionMark size={22} />
                <span className="font-mono text-[11px] uppercase tracking-[0.18em] text-[var(--text-secondary)]">
                  ALPHA VISION
                </span>
              </div>
              <h1 className="type-display mx-auto max-w-[18ch]">
                How can I help on your desktop?
              </h1>
              <p className="mx-auto max-w-[46ch] text-[14.5px] text-[var(--text-secondary)]">
                Choose a starting point below, or press{" "}
                <kbd className="rounded border border-[var(--border)] px-1.5 py-0.5 font-mono text-[11px] text-[var(--text-primary)]">
                  Ctrl+Shift+Space
                </kbd>{" "}
                from anywhere to summon the floating pill.
              </p>
            </div>

            <div className="grid grid-cols-1 gap-4 sm:grid-cols-2" role="group" aria-label="ALPHA VISION start actions">
              {START_ACTIONS.map((act) => {
                const Icon = act.icon;
                return (
                  <motion.button
                    key={act.id}
                    type="button"
                    whileHover={reduced ? undefined : { y: -2 }}
                    whileTap={reduced ? undefined : { scale: 0.99 }}
                    onClick={() => void handleStartFlow(act.id)}
                    className="group flex min-h-[144px] flex-col items-start justify-between rounded-[18px] border border-[var(--border)] bg-[var(--bg-surface)] p-7 text-left transition-colors hover:border-[var(--border-strong)] hover:bg-[var(--bg-elevated)] cursor-pointer"
                  >
                    <div className="flex h-10 w-10 items-center justify-center rounded-[12px] border border-[var(--border)] bg-[var(--bg-composer)] text-[var(--text-primary)]">
                      <Icon className="h-5 w-5" aria-hidden="true" />
                    </div>
                    <div className="mt-5 space-y-1">
                      <h2 className="text-[18px] font-medium tracking-[-0.02em] text-[var(--text-primary)]">
                        {act.title}
                      </h2>
                      <p className="text-[13px] leading-[1.45] text-[var(--text-secondary)]">
                        {act.description}
                      </p>
                    </div>
                  </motion.button>
                );
              })}
            </div>

            <div className="flex flex-wrap items-center justify-center gap-6 text-[12.5px] text-[var(--text-secondary)]">
              <button
                type="button"
                onClick={toggleCommandBar}
                className="inline-flex items-center gap-1.5 hover:text-[var(--text-primary)] cursor-pointer transition-colors"
              >
                <Monitor className="h-3.5 w-3.5" aria-hidden="true" />
                Floating pill
              </button>
              <button
                type="button"
                onClick={() => void handleVoiceToggle()}
                disabled={!isTauriRuntime()}
                className="inline-flex items-center gap-1.5 hover:text-[var(--text-primary)] disabled:opacity-40 cursor-pointer transition-colors"
              >
                {listening ? <MicOff className="h-3.5 w-3.5" aria-hidden="true" /> : <Mic className="h-3.5 w-3.5" aria-hidden="true" />}
                {listening ? "Stop listening" : "Voice input"}
              </button>
              <button
                type="button"
                onClick={() => setDrawer("permissions")}
                className="hover:text-[var(--text-primary)] cursor-pointer transition-colors"
              >
                Permissions
              </button>
              <button
                type="button"
                onClick={() => setDrawer("history")}
                className="hover:text-[var(--text-primary)] cursor-pointer transition-colors"
              >
                History
              </button>
            </div>
          </div>
        ) : (
          /* STATE 2: COMPACT EXPANDED TASK PANEL + OPTIONAL FULL-WIDTH SCREEN VIEWER */
          <div className={cn("mx-auto flex w-full flex-1 flex-col gap-5", showScreen ? "max-w-[1140px]" : "max-w-[700px]")}>
            {/* Clean Task Header */}
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="flex min-w-0 items-center gap-3">
                <button
                  type="button"
                  onClick={() => {
                    setFlow(null);
                    setShowScreen(false);
                    setAutoObserve(false);
                  }}
                  aria-label="Back to start"
                  className="inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-full border border-[var(--border)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                >
                  <ArrowLeft className="h-4 w-4" aria-hidden="true" />
                </button>
                <div className="min-w-0">
                  <p className="text-[15px] font-medium text-[var(--text-primary)] truncate">
                    {taskTitle || START_ACTIONS.find((a) => a.id === flow)?.title}
                  </p>
                  <p className="text-[12px] text-[var(--text-tertiary)] truncate">
                    {safetyState}
                    {capture?.hud_excluded ? " · self-window excluded from capture" : ""}
                    {activeAppTitle ? ` · ${activeAppTitle}` : ""}
                  </p>
                </div>
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <Button variant="ghost" size="sm" onClick={() => setShowScreen((v) => !v)}>
                  <Eye className="h-3.5 w-3.5" aria-hidden="true" />
                  {showScreen ? "Hide screen" : "Show screen"}
                </Button>
                {safetyState === "PAUSED" ? (
                  <Button variant="secondary" size="sm" disabled={!isTauriRuntime()} onClick={() => void handleSafety("resume")}>
                    <Play className="h-3 w-3" aria-hidden="true" />
                    Resume
                  </Button>
                ) : running ? (
                  <Button variant="secondary" size="sm" disabled={!isTauriRuntime()} onClick={() => void handleSafety("pause")}>
                    <Pause className="h-3 w-3" aria-hidden="true" />
                    Pause
                  </Button>
                ) : null}
                {(running || safetyState === "EXECUTING") && (
                  <Button variant="secondary" size="sm" disabled={!isTauriRuntime()} onClick={() => void handleTakeControl()}>
                    <Hand className="h-3 w-3" aria-hidden="true" />
                    Take Control
                  </Button>
                )}
                {safetyState === "STOPPED" ? (
                  <Button variant="secondary" size="sm" disabled={!isTauriRuntime()} onClick={() => void handleSafety("reset")}>
                    Reset
                  </Button>
                ) : (
                  <Button variant="danger" size="sm" disabled={!isTauriRuntime()} onClick={() => void handleSafety("stop")}>
                    <Square className="h-2.5 w-2.5 fill-current" aria-hidden="true" />
                    Stop
                  </Button>
                )}
              </div>
            </div>

            {/* Large Screen Experience (when watching/controlling or toggled on) */}
            <AnimatePresence initial={false}>
              {showScreen && (
                <motion.div
                  initial={reduced ? false : { opacity: 0, y: 6 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={reduced ? undefined : { opacity: 0, y: -6 }}
                  transition={{ duration: 0.16 }}
                  className="overflow-hidden rounded-[16px] border border-[var(--border)] bg-[var(--bg-surface)]"
                >
                  <div className="min-h-[320px] flex flex-col">
                    <DesktopObservationSurface
                      monitors={monitors}
                      windows={windows}
                      selectedTarget={selectedTarget}
                      onTargetChange={(t) => {
                        setSelectedTarget(t);
                        setSelectedSnapshotId(null);
                      }}
                      capture={capture}
                      previewUrl={previewUrl}
                      snapshots={snapshots}
                      selectedSnapshotId={selectedSnapshotId}
                      onSelectSnapshot={(snap) => {
                        setSelectedSnapshotId(snap.frame_id);
                        setPreviewUrl(snap.data_url);
                      }}
                      onClearSnapshots={async () => {
                        await alphaIpc.visionClearFrameHistory();
                        setSnapshots([]);
                        setSelectedSnapshotId(null);
                        setPreviewUrl(null);
                      }}
                      annotations={annotations}
                      groundedCandidates={grounding?.candidates ?? []}
                      highlightedCandidateId={highlightedCandidateId}
                      onSelectCandidate={(c: GroundedCandidate) => setHighlightedCandidateId(c.id)}
                      autoObserve={autoObserve}
                      onToggleAutoObserve={() => setAutoObserve((v) => !v)}
                      onCapture={() => void refreshFrame(true)}
                      captureError={captureError}
                      activeAppTitle={activeAppTitle}
                    />
                  </div>
                </motion.div>
              )}
            </AnimatePresence>

            {/* Simple OpenSkydive-Style Execution Progress Steps */}
            {steps.length > 0 && (
              <ol className="space-y-2 rounded-[14px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-4 py-3">
                {steps.map((st) => (
                  <li key={st.id} className="flex items-center justify-between gap-3 text-[13px]">
                    <span className="flex items-center gap-2.5 min-w-0">
                      <span
                        aria-hidden="true"
                        className={cn(
                          "h-2 w-2 shrink-0 rounded-full",
                          st.status === "done"
                            ? "bg-[var(--success)]"
                            : st.status === "error"
                              ? "bg-[var(--error)]"
                              : st.status === "waiting"
                                ? "bg-[var(--warning)]"
                                : "bg-[var(--text-primary)] animate-pulse"
                        )}
                      />
                      <span className="truncate text-[var(--text-body)]">{st.label}</span>
                    </span>
                    <span className="shrink-0 font-mono text-[11px] text-[var(--text-tertiary)]">{st.ts}</span>
                  </li>
                ))}
              </ol>
            )}

            {/* Conversation & Assistant Responses */}
            {turns.length > 0 && (
              <div className="space-y-4 py-1">
                {turns.map((turn) => (
                  <div key={turn.id} className={cn("space-y-1", turn.role === "user" ? "pl-8 text-right" : "")}>
                    <div
                      className={cn(
                        "inline-block max-w-full rounded-[16px] px-4 py-2.5 text-left text-[13.5px] leading-[1.52] whitespace-pre-wrap",
                        turn.role === "user"
                          ? "bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                          : "border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-body)]"
                      )}
                    >
                      {turn.content}
                    </div>
                    {turn.meta && (
                      <p className="font-mono text-[10.5px] text-[var(--text-tertiary)]">{turn.meta}</p>
                    )}
                  </div>
                ))}
              </div>
            )}

            {/* Dry-Run Plan Approval */}
            {lastResult?.status === "plan_ready" && lastResult.plan && (
              <div className="space-y-3 rounded-[16px] border border-[var(--border)] bg-[var(--bg-surface)] p-5">
                <p className="text-[14px] font-medium text-[var(--text-primary)]">Review plan before running</p>
                <ol className="space-y-1.5 text-[13px] text-[var(--text-secondary)]">
                  {lastResult.plan.steps.map((s) => (
                    <li key={s.index}>
                      {s.index}. {s.description}
                    </li>
                  ))}
                </ol>
                <div className="flex justify-end gap-2">
                  <Button variant="ghost" size="sm" onClick={() => setLastResult(null)}>
                    Cancel
                  </Button>
                  <Button variant="primary" size="sm" disabled={running} onClick={() => void handleApprovePlan()}>
                    Approve & Run
                  </Button>
                </div>
              </div>
            )}

            {/* Honest Vision Capability Mismatch Notice */}
            {lastAnalysis && !lastAnalysis.ok && lastAnalysis.capability_mismatch && lastAnalysis.suggested_alternatives.length > 0 && (
              <div className="rounded-[14px] border border-[var(--warning-border)] bg-[var(--warning-soft)] p-4 text-[12.5px] text-[var(--text-secondary)]">
                <p className="font-medium text-[var(--text-primary)]">Vision-capable alternatives available:</p>
                <p className="mt-1 font-mono text-[11px]">{lastAnalysis.suggested_alternatives.join(" · ")}</p>
              </div>
            )}

            {/* Clean Follow-Up Composer */}
            <div className="mt-auto space-y-2 rounded-[18px] border border-[var(--border)] bg-[var(--bg-composer)] p-3 focus-within:border-[var(--border-strong)] transition-colors">
              <textarea
                ref={promptRef}
                rows={2}
                value={input}
                onChange={(e) => setInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && !e.shiftKey) {
                    e.preventDefault();
                    void handleSubmit();
                  }
                }}
                placeholder={
                  flow === "ask"
                    ? "Ask a question or follow up…"
                    : flow === "watch"
                      ? "What should I look for on your screen?"
                      : flow === "control"
                        ? "Describe the action to perform…"
                        : "Describe the workflow to plan and run…"
                }
                aria-label="ALPHA VISION instruction"
                className="alpha-composer-input w-full resize-none bg-transparent text-[14px] leading-[1.45] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)]"
              />
              <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2">
                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    onClick={() => void handleVoiceToggle()}
                    disabled={!isTauriRuntime()}
                    className={cn(
                      "inline-flex h-8 items-center gap-1.5 rounded-full border px-3 text-[12px] cursor-pointer disabled:opacity-40 transition-colors",
                      listening
                        ? "border-[var(--text-primary)] bg-[var(--accent)] text-[var(--accent-ink)]"
                        : "border-[var(--border-subtle)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                    )}
                  >
                    {listening ? <MicOff className="h-3.5 w-3.5" aria-hidden="true" /> : <Mic className="h-3.5 w-3.5" aria-hidden="true" />}
                    {listening ? "Listening" : "Voice"}
                  </button>
                  <Select
                    aria-label="Operating mode"
                    value={mode}
                    onChange={(e) => setMode(e.target.value as VisionExecutionMode)}
                    className="h-8 text-[12px]"
                  >
                    <option value="guide">Guide (read-only)</option>
                    <option value="dry_run">Dry run (plan first)</option>
                    <option value="act">Act (with safety)</option>
                    <option value="background">Background check</option>
                  </Select>
                  <Select
                    aria-label="Model provider"
                    value={providerId}
                    onChange={(e) => {
                      const nextPid = e.target.value;
                      setProviderId(nextPid);
                      const entry = registry.find((p) => p.id === nextPid);
                      if (entry) {
                        const mid = entry.selected_model || entry.default_model;
                        if (mid) void setProviderModel(nextPid, mid).catch(() => {});
                      }
                    }}
                    className="h-8 max-w-[180px] text-[12px]"
                  >
                    {registry.length === 0 && <option value="">No providers</option>}
                    {registry.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.name}
                      </option>
                    ))}
                  </Select>
                </div>

                <div className="flex items-center gap-2">
                  {flow === "watch" && (
                    <>
                      <Button variant="ghost" size="sm" disabled={running || !input.trim() || !isTauriRuntime()} onClick={() => void handleGround()}>
                        Locate
                      </Button>
                      <Button variant="secondary" size="sm" disabled={running || !isTauriRuntime()} onClick={() => void handleAnalyzeWithModel()}>
                        Explain screen
                      </Button>
                    </>
                  )}
                  <button
                    type="button"
                    disabled={running || !input.trim()}
                    onClick={() => void handleSubmit()}
                    aria-label="Send"
                    className="inline-flex h-8 items-center gap-1.5 rounded-full bg-[var(--accent)] px-4 text-[12.5px] font-medium text-[var(--accent-ink)] disabled:opacity-40 cursor-pointer"
                  >
                    <ArrowUp className="h-3.5 w-3.5" aria-hidden="true" />
                    Send
                  </button>
                </div>
              </div>
            </div>

            {/* Progressive-Disclosure Run Inspector (closed by default) */}
            <div className="pt-1">
              <button
                type="button"
                onClick={() => setInspectorOpen((v) => !v)}
                aria-expanded={inspectorOpen}
                className="inline-flex items-center gap-1.5 text-[12px] text-[var(--text-tertiary)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                {inspectorOpen ? <ChevronDown className="h-3.5 w-3.5" /> : <ChevronRight className="h-3.5 w-3.5" />}
                Run inspector
              </button>
              {inspectorOpen && (
                <div className="mt-3 rounded-[14px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 space-y-3 text-[12px]">
                  <dl className="grid grid-cols-2 gap-2 font-mono text-[11px] text-[var(--text-secondary)]">
                    <div>
                      <dt className="text-[var(--text-tertiary)]">Frame</dt>
                      <dd className="text-[var(--text-primary)]">{capture ? `#${capture.frame_id} (${capture.width}×${capture.height})` : "none"}</dd>
                    </div>
                    <div>
                      <dt className="text-[var(--text-tertiary)]">Self-window excluded</dt>
                      <dd className="text-[var(--text-primary)]">{capture?.hud_excluded ? "yes (WDA)" : "check OS"}</dd>
                    </div>
                    <div>
                      <dt className="text-[var(--text-tertiary)]">Model</dt>
                      <dd className="text-[var(--text-primary)] truncate">{activeModelId || "unset"}</dd>
                    </div>
                    <div>
                      <dt className="text-[var(--text-tertiary)]">Permissions</dt>
                      <dd className="text-[var(--text-primary)]">{permissionProfile.replace("_", " ")}</dd>
                    </div>
                  </dl>
                  <button
                    type="button"
                    onClick={() => setDrawer("history")}
                    className="text-[11.5px] text-[var(--text-primary)] underline underline-offset-4 cursor-pointer"
                  >
                    Open full history & export
                  </button>
                </div>
              )}
            </div>
          </div>
        )}
      </div>

      {/* On-Demand Slide-Over Drawer for Permissions / History */}
      <AnimatePresence>
        {drawer && (
          <motion.div
            initial={reduced ? false : { opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={reduced ? undefined : { opacity: 0 }}
            className="fixed inset-0 z-50 flex justify-end bg-black/55"
            onClick={() => setDrawer(null)}
          >
            <motion.div
              role="dialog"
              aria-modal="true"
              aria-label={drawer === "permissions" ? "Desktop permissions" : "Vision execution history"}
              initial={reduced ? false : { x: 40, opacity: 0 }}
              animate={{ x: 0, opacity: 1 }}
              exit={reduced ? undefined : { x: 40, opacity: 0 }}
              transition={{ duration: 0.16 }}
              onClick={(e) => e.stopPropagation()}
              className="flex h-full w-full max-w-[400px] flex-col border-l border-[var(--border)] bg-[var(--bg-sidebar)] p-5"
            >
              <div className="mb-4 flex items-center justify-between border-b border-[var(--border-subtle)] pb-3">
                <span className="flex items-center gap-2 text-[14px] font-medium text-[var(--text-primary)]">
                  {drawer === "permissions" && <Shield className="h-4 w-4" aria-hidden="true" />}
                  {drawer === "permissions" ? "Desktop permissions" : "Execution history"}
                </span>
                <button
                  type="button"
                  onClick={() => setDrawer(null)}
                  aria-label="Close panel"
                  className="rounded-full p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                >
                  <X className="h-4 w-4" aria-hidden="true" />
                </button>
              </div>

              {drawer === "permissions" ? (
                <div className="space-y-3 overflow-y-auto">
                  {PERMISSION_OPTIONS.map((opt) => {
                    const active = permissionProfile === opt.id;
                    return (
                      <button
                        key={opt.id}
                        type="button"
                        onClick={() => void handleProfileChange(opt.id)}
                        className={cn(
                          "w-full rounded-[12px] border p-3.5 text-left transition-colors cursor-pointer",
                          active
                            ? "border-[var(--text-primary)] bg-[var(--bg-elevated)]"
                            : "border-[var(--border-subtle)] hover:border-[var(--border)]"
                        )}
                      >
                        <p className="text-[13px] font-medium text-[var(--text-primary)]">{opt.label}</p>
                        <p className="mt-1 text-[12px] text-[var(--text-secondary)]">{opt.desc}</p>
                      </button>
                    );
                  })}
                  <p className="pt-2 text-[11.5px] text-[var(--text-tertiary)]">
                    ALPHA CODE automatically applies OS display affinity (`WDA_EXCLUDEFROMCAPTURE` on Windows) so full-screen captures omit ALPHA CODE itself rather than creating a recursive mirror preview.
                  </p>
                </div>
              ) : (
                <ExecutionTimeline
                  entries={timeline}
                  query={tlQuery}
                  modeFilter={tlMode}
                  statusFilter={tlStatus}
                  onQueryChange={setTlQuery}
                  onModeFilterChange={setTlMode}
                  onStatusFilterChange={setTlStatus}
                  onClear={handleClearTimeline}
                  onRetryInstruction={(entry) => {
                    setDrawer(null);
                    setFlow("watch");
                    setInput(entry.instruction);
                    window.setTimeout(() => promptRef.current?.focus(), 60);
                  }}
                />
              )}
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
