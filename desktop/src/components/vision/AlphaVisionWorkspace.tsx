import { useCallback, useEffect, useRef, useState } from "react";
import { open as openNativeDialog } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  Activity,
  History,
  Plus,
  RefreshCw,
  X,
} from "lucide-react";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import { useLayout } from "../../lib/layout-store";
import type {
  ConversationMessageRecord,
  GatedCaptureReply,
  JarvisSnapshot,
  OllamaRuntimeStatus,
  VisionCaptureStats,
  VoiceEventPayload,
} from "../../lib/types";
import { cn } from "../../lib/utils";
import { KipCharacter, type CompanionMood } from "../companion/KipCharacter";
import { LiveCaptionStream } from "./LiveCaptionStream";
import { UnifiedPromptBar, type PromptAttachment } from "./UnifiedPromptBar";

interface Vision2Event {
  session_id: string;
  task_id: string;
  timestamp_ms: number;
  event_type: string;
  payload?: {
    state?: string;
    text?: string;
    delta?: string;
    error?: string | null;
    tool?: string;
  };
}

function jarvisToMood(state: string): CompanionMood {
  const s = state.toUpperCase();
  if (s === "LISTENING" || s === "TRANSCRIBING") return "listening";
  if (s === "THINKING" || s === "UNDERSTANDING" || s === "PLANNING" || s === "OBSERVING")
    return "thinking";
  if (s === "SPEAKING") return "speaking";
  if (s === "EXECUTING" || s === "VERIFYING") return "executing";
  if (s === "COMPLETED") return "completed";
  if (s === "ERROR" || s === "FAILED") return "error";
  return "idle";
}

/**
 * Alpha Vision 2.0 — Minimal Full-Screen Desktop Intelligence (`VisionShell`).
 *
 * Keeps only:
 * 1. Small floating animated Kip pet + synchronized live captions.
 * 2. One unified prompt bar with inline CLI/API ProviderSelector.
 * 3. Minimal session indicator (status dot, overlay toggle, New session, History).
 * 4. Expandable activity/history panel and expandable ResourceMonitor (closed by default).
 */
export function AlphaVisionWorkspace() {
  const { openSettings } = useLayout();
  const reduced = useReducedMotion();

  const [snap, setSnap] = useState<JarvisSnapshot | null>(null);
  const [messages, setMessages] = useState<ConversationMessageRecord[]>([]);
  const [draft, setDraft] = useState("");
  const [attachments, setAttachments] = useState<PromptAttachment[]>([]);
  const [caption, setCaption] = useState("");
  const [streamingText, setStreamingText] = useState("");
  const [mood, setMood] = useState<CompanionMood>("idle");
  const [micLevel, setMicLevel] = useState(0);
  const [listening, setListening] = useState(false);
  const [micDenied, setMicDenied] = useState(false);
  const [overlayActive, setOverlayActive] = useState(false);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [diagOpen, setDiagOpen] = useState(false);
  const [captureStats, setCaptureStats] = useState<VisionCaptureStats | null>(null);
  const [resourceProfile, setResourceProfile] = useState<
    "low_resource" | "balanced" | "high_performance"
  >("balanced");
  const [ollamaStatus, setOllamaStatus] = useState<OllamaRuntimeStatus | null>(null);
  const [previewCap, setPreviewCap] = useState<GatedCaptureReply | null>(null);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [diagBusy, setDiagBusy] = useState(false);

  const moodRef = useRef<CompanionMood>(mood);
  moodRef.current = mood;

  const loadMessages = useCallback(async (sid?: string | null) => {
    if (!isTauriRuntime()) return;
    const rows = await alphaIpc.vision2GetMessages(sid ?? null).catch(() => []);
    setMessages(rows);
  }, []);

  const refresh = useCallback(async () => {
    if (!isTauriRuntime()) return;
    const [j, stats, prof, o] = await Promise.all([
      alphaIpc.jarvisGetState().catch(() => null),
      alphaIpc.vision2GetCaptureStats().catch(() => null),
      alphaIpc.vision2GetResourceProfile().catch(() => "balanced"),
      alphaIpc.ollamaGetStatus().catch(() => null),
    ]);
    if (j) {
      setSnap(j);
      setMood(jarvisToMood(j.state));
      void loadMessages(j.conversation_id);
    }
    if (stats) {
      setCaptureStats(stats);
      setOverlayActive(stats.running);
    }
    if (prof === "low_resource" || prof === "balanced" || prof === "high_performance") {
      setResourceProfile(prof);
    }
    if (o) setOllamaStatus(o);
  }, [loadMessages]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let active = true;
    const unlisteners: (() => void)[] = [];

    void listen<JarvisSnapshot>("alpha://jarvis-event", (ev) => {
      if (!active || !ev.payload) return;
      setSnap(ev.payload);
      setMood(jarvisToMood(ev.payload.state));
      if (ev.payload.assistant_subtitle) {
        setCaption(ev.payload.assistant_subtitle);
      }
      if (ev.payload.last_error) {
        setErrorText(ev.payload.last_error);
      }
      if (ev.payload.state === "COMPLETED" || ev.payload.state === "IDLE") {
        void loadMessages(ev.payload.conversation_id);
      }
    }).then((fn) => unlisteners.push(fn));

    void listen<Vision2Event>("alpha://vision2-event", (ev) => {
      if (!active || !ev.payload) return;
      const p = ev.payload.payload;
      if (ev.payload.event_type === "vision.response.delta" && p?.delta) {
        setStreamingText((prev) => prev + p.delta!);
        setCaption((prev) => (prev + p.delta!).slice(-240));
      } else if (ev.payload.event_type === "vision.action.started" && p?.tool) {
        setMood("executing");
        setCaption(`Working on ${p.tool.replace(/_/g, " ")}`);
      } else if (ev.payload.event_type === "vision.response.completed") {
        setStreamingText("");
        setMood("completed");
        if (p?.text) setCaption(p.text);
        setErrorText(null);
        void loadMessages(ev.payload.session_id);
      } else if (ev.payload.event_type === "vision.error" && p?.error) {
        setStreamingText("");
        setMood("error");
        setErrorText(p.error);
        setCaption(p.error);
      }
    }).then((fn) => unlisteners.push(fn));

    void listen<VoiceEventPayload>("alpha://voice-event", (ev) => {
      if (!active || !ev.payload) return;
      if (typeof ev.payload.level === "number") setMicLevel(ev.payload.level);
      if (ev.payload.speech_ended && moodRef.current === "listening") {
        void stopVoiceAndSend();
      }
    }).then((fn) => unlisteners.push(fn));

    return () => {
      active = false;
      for (const fn of unlisteners) fn();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [loadMessages]);

  // Clean shutdown of continuous capture, active CLI subprocesses & overlay when leaving Alpha Vision view.
  useEffect(() => {
    return () => {
      if (isTauriRuntime()) {
        void alphaIpc.vision2StopAll().catch(() => {});
      }
    };
  }, []);

  const handleToggleOverlay = async () => {
    if (!isTauriRuntime()) {
      setOverlayActive((v) => !v);
      return;
    }
    if (overlayActive) {
      await alphaIpc.vision2StopAll().catch(() => {});
      setOverlayActive(false);
      setCaption("Overlay paused.");
    } else {
      await alphaIpc.vision2StartPerception().catch(() => {});
      setOverlayActive(true);
      setCaption("Watching your desktop.");
    }
    const st = await alphaIpc.vision2GetCaptureStats().catch(() => null);
    if (st) setCaptureStats(st);
  };

  const handleSelectProvider = async (providerId: string | null, modelId: string | null) => {
    if (!isTauriRuntime()) return;
    try {
      const next = await alphaIpc.jarvisSetVisionModel(providerId, modelId);
      setSnap(next);
      setErrorText(null);
      if (providerId && modelId) {
        setCaption(`Ready with ${providerId.replace(/^cli:/, "")}.`);
      }
    } catch (err) {
      setErrorText(String(err));
      setCaption(String(err));
    }
  };

  const handleSubmit = async (overrideText?: string, modality: "text" | "voice" = "text") => {
    const prompt = (overrideText ?? draft).trim();
    if (!prompt && attachments.length === 0) return;
    setErrorText(null);
    setStreamingText("");
    setMood("thinking");
    setCaption(prompt.length > 60 ? "Thinking…" : `Working on "${prompt}"`);
    const attachedPaths = attachments.map((a) => a.path);
    setDraft("");
    setAttachments([]);

    if (!isTauriRuntime()) {
      setMood("error");
      setCaption("Launch the desktop app to execute Vision tasks.");
      return;
    }

    try {
      if (!overlayActive) {
        await alphaIpc.vision2SetHudVisible(true).catch(() => {});
        setOverlayActive(true);
      }
      const res = await alphaIpc.jarvisSubmitInput({
        text: prompt || "Analyze the attached file.",
        input_modality: modality,
        conversation_id: snap?.conversation_id ?? null,
        provider_id: snap?.vision_provider_id ?? null,
        model_id: snap?.vision_model_id ?? null,
        attachments: attachedPaths,
      });
      setSnap(res.snapshot);
      if (!res.ok) {
        setMood("error");
        setErrorText(res.speech_error || "Request failed");
        setCaption(res.speech_error || "Something went wrong.");
      } else if (res.handled_locally && res.assistant_text) {
        setMood("completed");
        setCaption(res.assistant_text);
        void loadMessages(res.conversation_id);
      }
    } catch (err) {
      setMood("error");
      setErrorText(String(err));
      setCaption(String(err));
    }
  };

  const stopVoiceAndSend = async () => {
    setListening(false);
    setMicLevel(0);
    setMood("thinking");
    setCaption("Transcribing…");
    try {
      const res = await alphaIpc.voiceStopRecording();
      const text = (res.transcript || "").trim();
      if (!text) {
        setMood("idle");
        setCaption("Didn't catch that.");
        return;
      }
      await handleSubmit(text, "voice");
    } catch {
      setMood("error");
      setCaption("Could not transcribe voice.");
    }
  };

  const handleToggleMic = async () => {
    if (listening) {
      await stopVoiceAndSend();
      return;
    }
    if (!isTauriRuntime()) {
      setCaption("Microphone requires the desktop app.");
      return;
    }
    setMicDenied(false);
    try {
      await alphaIpc.voiceStartRecording();
      setListening(true);
      setMood("listening");
      setCaption("Listening…");
    } catch (err) {
      const msg = String(err);
      if (/permission|denied|no microphone/i.test(msg)) setMicDenied(true);
      setMood("error");
      setCaption("Microphone unavailable.");
    }
  };

  const handleStop = async () => {
    setListening(false);
    setMicLevel(0);
    setStreamingText("");
    if (isTauriRuntime()) {
      await alphaIpc.voiceCancelRecording().catch(() => {});
      await alphaIpc.vision2StopAll().catch(() => {});
      await alphaIpc.jarvisInterrupt("Stopped by user").catch(() => {});
    }
    setOverlayActive(false);
    setMood("idle");
    setCaption("Stopped.");
  };

  const handleAttachFile = async () => {
    if (!isTauriRuntime()) return;
    const picked = await openNativeDialog({ multiple: true }).catch(() => null);
    const list = Array.isArray(picked) ? picked : typeof picked === "string" ? [picked] : [];
    if (list.length === 0) return;
    setAttachments((prev) => {
      const seen = new Set(prev.map((x) => x.path));
      const next = [...prev];
      for (const p of list) {
        if (!seen.has(p)) {
          next.push({ path: p, name: p.split(/[/\\]/).pop() || p });
        }
      }
      return next;
    });
  };

  const handleAttachScreenshot = async () => {
    if (!isTauriRuntime()) return;
    try {
      const cap = await alphaIpc.captureScreenshotAttachment();
      setAttachments((prev) => [...prev, { path: cap.path, name: cap.name }]);
      setCaption("Screenshot attached.");
    } catch (err) {
      setErrorText(String(err));
    }
  };

  const handleNewSession = async () => {
    if (!isTauriRuntime()) return;
    const next = await alphaIpc.jarvisNewConversation().catch(() => null);
    if (next) {
      setSnap(next);
      setMessages([]);
      setCaption("");
      setErrorText(null);
      setMood("idle");
    }
  };

  const handleInspectScreen = async () => {
    if (!isTauriRuntime() || diagBusy) return;
    setDiagBusy(true);
    try {
      const [cap, st] = await Promise.all([
        alphaIpc.visionCaptureGated("primary", true),
        alphaIpc.vision2GetCaptureStats().catch(() => null),
      ]);
      setPreviewCap(cap);
      if (st) setCaptureStats(st);
    } finally {
      setDiagBusy(false);
    }
  };

  const busy =
    mood === "thinking" ||
    mood === "executing" ||
    mood === "moving" ||
    Boolean(streamingText);

  const stateDot =
    mood === "error"
      ? "#DC2626"
      : mood === "completed"
        ? "#157A3D"
        : busy || listening || overlayActive
          ? "#2563EB"
          : "#A1A1AA";

  const statusText =
    mood === "listening"
      ? "Listening"
      : mood === "thinking"
        ? "Thinking"
        : mood === "executing"
          ? "Working"
          : mood === "speaking"
            ? "Speaking"
            : mood === "error"
              ? "Attention"
              : overlayActive
                ? "Overlay live"
                : "Ready";

  return (
    <div className="relative flex h-full w-full flex-col overflow-hidden bg-[var(--bg-canvas)]">
      {/* Subtle full-bleed blue ambient frame while live perception overlay is running */}
      {overlayActive && (
        <div
          aria-hidden="true"
          className="pointer-events-none fixed inset-0 z-0"
          style={{
            background:
              "radial-gradient(circle at 50% 45%, rgba(37,99,235,0.03) 0%, rgba(37,99,235,0.08) 100%)",
          }}
        />
      )}

      {/* Minimal top session indicator */}
      <header className="relative z-10 flex shrink-0 items-center justify-between px-5 py-3">
        <div className="inline-flex items-center gap-2 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-1 text-[11.5px] font-medium text-[var(--text-primary)]">
          <span className="h-2 w-2 rounded-full" style={{ backgroundColor: stateDot }} />
          <span>{statusText}</span>
        </div>

        <div className="flex items-center gap-1">
          <button
            type="button"
            onClick={() => void handleNewSession()}
            title="New session"
            aria-label="New session"
            className="flex h-8 w-8 items-center justify-center rounded-full text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            <Plus className="h-4 w-4" />
          </button>
          <button
            type="button"
            onClick={() => {
              setDiagOpen(false);
              setHistoryOpen((v) => !v);
            }}
            title="Activity & history"
            aria-label="Activity & history"
            aria-pressed={historyOpen}
            className={cn(
              "flex h-8 w-8 items-center justify-center rounded-full cursor-pointer transition-colors",
              historyOpen
                ? "bg-[var(--bg-surface)] text-[var(--text-primary)] border border-[var(--border)]"
                : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            )}
          >
            <History className="h-4 w-4" />
          </button>
          <button
            type="button"
            onClick={() => {
              setHistoryOpen(false);
              setDiagOpen((v) => !v);
              if (!diagOpen && isTauriRuntime()) {
                void alphaIpc.vision2GetCaptureStats().then(setCaptureStats).catch(() => {});
              }
            }}
            title="Resource monitor"
            aria-label="Resource monitor"
            aria-pressed={diagOpen}
            className={cn(
              "flex h-8 w-8 items-center justify-center rounded-full cursor-pointer transition-colors",
              diagOpen
                ? "bg-[var(--bg-surface)] text-[var(--text-primary)] border border-[var(--border)]"
                : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            )}
          >
            <Activity className="h-4 w-4" />
          </button>
        </div>
      </header>

      {/* Calm center stage: Alpha Pet + synchronized Live Caption */}
      <main className="relative z-10 flex min-h-0 flex-1 flex-col items-center justify-center gap-4 px-6 pb-28">
        <KipCharacter
          mood={mood}
          micLevel={micLevel}
          size={92}
          onClick={() => void handleToggleMic()}
          title={listening ? "Click to finish speaking" : "Click to speak"}
        />

        <LiveCaptionStream
          text={streamingText || caption || (errorText ?? "")}
          speaking={mood === "speaking"}
          active={busy || listening}
          isError={mood === "error"}
          onToggleHistory={() => setHistoryOpen(true)}
        />
      </main>

      {/* Floating Unified Prompt Bar */}
      <div className="pointer-events-none absolute inset-x-0 bottom-6 z-20 flex justify-center px-5">
        <div className="pointer-events-auto w-full max-w-[680px]">
          <UnifiedPromptBar
            value={draft}
            onChange={setDraft}
            onSubmit={() => void handleSubmit()}
            onStop={() => void handleStop()}
            busy={busy}
            listening={listening}
            micDenied={micDenied}
            onToggleMic={() => void handleToggleMic()}
            overlayActive={overlayActive}
            onToggleOverlay={() => void handleToggleOverlay()}
            attachments={attachments}
            onAttachFile={() => void handleAttachFile()}
            onAttachScreenshot={() => void handleAttachScreenshot()}
            onRemoveAttachment={(path) =>
              setAttachments((prev) => prev.filter((a) => a.path !== path))
            }
            selectedProviderId={snap?.vision_provider_id ?? null}
            selectedModel={snap?.vision_model_id ?? null}
            onSelectProvider={(pid, mid) => void handleSelectProvider(pid, mid)}
            onOpenSettings={() => openSettings("models")}
          />
        </div>
      </div>

      {/* Expandable Activity / History Drawer (hidden by default) */}
      <AnimatePresence>
        {historyOpen && (
          <motion.aside
            initial={reduced ? false : { x: 24, opacity: 0 }}
            animate={{ x: 0, opacity: 1 }}
            exit={reduced ? undefined : { x: 24, opacity: 0 }}
            transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
            className="absolute right-4 top-14 bottom-24 z-30 flex w-[340px] max-w-[calc(100vw-32px)] flex-col rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] shadow-xl"
          >
            <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-4 py-2.5">
              <span className="text-[12px] font-medium text-[var(--text-primary)]">Activity</span>
              <button
                type="button"
                aria-label="Close activity"
                onClick={() => setHistoryOpen(false)}
                className="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
            <div className="flex-1 space-y-2.5 overflow-y-auto p-3.5">
              {messages.length === 0 ? (
                <p className="py-8 text-center text-[12px] text-[var(--text-tertiary)]">
                  No activity yet in this session.
                </p>
              ) : (
                messages.map((m) => (
                  <div
                    key={m.id}
                    className={cn(
                      "rounded-lg px-3 py-2 text-[12px] leading-[1.45]",
                      m.role === "user"
                        ? "ml-6 bg-[var(--bg-canvas)] text-[var(--text-primary)]"
                        : "mr-4 border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-primary)]"
                    )}
                  >
                    <p className="whitespace-pre-wrap break-words">{m.content}</p>
                  </div>
                ))
              )}
            </div>
          </motion.aside>
        )}
      </AnimatePresence>

      {/* Expandable Compact Resource Monitor (hidden by default) */}
      <AnimatePresence>
        {diagOpen && (
          <motion.aside
            initial={reduced ? false : { x: 24, opacity: 0 }}
            animate={{ x: 0, opacity: 1 }}
            exit={reduced ? undefined : { x: 24, opacity: 0 }}
            transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
            className="absolute right-4 top-14 z-30 w-[330px] max-w-[calc(100vw-32px)] space-y-3 rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] p-4 shadow-xl"
          >
            <div className="flex items-center justify-between">
              <span className="text-[12px] font-medium text-[var(--text-primary)]">
                Resource monitor
              </span>
              <button
                type="button"
                aria-label="Close resource monitor"
                onClick={() => setDiagOpen(false)}
                className="rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>

            <div className="flex items-center justify-between gap-2">
              <span className="text-[11px] text-[var(--text-secondary)]">Capture profile</span>
              <div className="flex items-center gap-1">
                {(
                  [
                    { id: "low_resource", label: "Low" },
                    { id: "balanced", label: "Balanced" },
                    { id: "high_performance", label: "High" },
                  ] as const
                ).map((opt) => (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() => {
                      setResourceProfile(opt.id);
                      if (isTauriRuntime()) {
                        void alphaIpc
                          .vision2SetResourceProfile(opt.id)
                          .then((st) => st && setCaptureStats(st))
                          .catch(() => {});
                      }
                    }}
                    className={cn(
                      "rounded border px-2 py-0.5 text-[10.5px] cursor-pointer",
                      resourceProfile === opt.id
                        ? "border-[#2563EB] bg-[#2563EB] text-white"
                        : "border-[var(--border)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                    )}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>
            </div>

            {captureStats && (
              <div className="grid grid-cols-2 gap-1.5 rounded-lg bg-[var(--bg-canvas)] p-2.5 font-mono text-[10.5px] text-[var(--text-secondary)]">
                <span>Backend: {captureStats.backend}</span>
                <span>Rate: {captureStats.current_fps.toFixed(1)} FPS</span>
                <span>Reuses: {captureStats.buffer_reuses}</span>
                <span>Skipped: {captureStats.frames_skipped_unchanged}</span>
                <span className="col-span-2">Disk writes: {captureStats.disk_writes_bytes} B</span>
              </div>
            )}

            {ollamaStatus && (
              <p className="font-mono text-[10px] text-[var(--text-tertiary)]">
                RAM: {ollamaStatus.resources.available_ram_mb}/{ollamaStatus.resources.total_ram_mb} MB
                {ollamaStatus.resources.gpu
                  ? ` · ${ollamaStatus.resources.gpu.name} (${ollamaStatus.resources.gpu.free_mb} MB free)`
                  : ""}
              </p>
            )}

            <button
              type="button"
              disabled={diagBusy}
              onClick={() => void handleInspectScreen()}
              className="inline-flex h-8 w-full items-center justify-center gap-1.5 rounded-md border border-[var(--border)] text-[11.5px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-45 cursor-pointer"
            >
              <RefreshCw className={cn("h-3.5 w-3.5", diagBusy && "animate-spin")} />
              Inspect current screen
            </button>

            {previewCap?.data_url && (
              <img
                src={previewCap.data_url}
                alt="Latest captured desktop frame"
                className="max-h-36 w-full rounded border border-[var(--border)] object-contain bg-[var(--bg-canvas)]"
              />
            )}
          </motion.aside>
        )}
      </AnimatePresence>
    </div>
  );
}
