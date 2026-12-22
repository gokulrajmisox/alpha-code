import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open as openNativeDialog } from "@tauri-apps/plugin-dialog";
import {
  ArrowUp,
  Camera,
  Check,
  ExternalLink,
  Eye,
  Mic,
  MicOff,
  Minus,
  Paperclip,
  Plus,
  Radio,
  RotateCcw,
  ShieldAlert,
  SlidersHorizontal,
  Square,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type {
  ConversationMessageRecord,
  JarvisSnapshot,
  ResponseModality,
  VoiceStatus,
} from "../../lib/types";
import { cn, formatBytes } from "../../lib/utils";
import { AlphaVisionMark } from "../brand/AlphaMark";
import { ModelSelector } from "../model-selector";
import { jarvisStateLabel } from "./JarvisCircle";
import { JarvisMarkdown } from "./JarvisMarkdown";

interface AttachmentItem {
  path: string;
  name: string;
  size: number;
  previewUrl?: string;
  isImage?: boolean;
}

type SpeechRecCtor = new () => {
  lang: string;
  interimResults: boolean;
  continuous: boolean;
  maxAlternatives: number;
  onresult: ((ev: {
    resultIndex?: number;
    results: ArrayLike<{ isFinal?: boolean; 0: { transcript: string } }>;
  }) => void) | null;
  onerror: ((ev: { error?: string }) => void) | null;
  onend: (() => void) | null;
  start: () => void;
  stop: () => void;
};

function getSpeechCtor(): SpeechRecCtor | null {
  if (typeof window === "undefined") return null;
  const w = window as unknown as {
    SpeechRecognition?: SpeechRecCtor;
    webkitSpeechRecognition?: SpeechRecCtor;
  };
  return w.SpeechRecognition ?? w.webkitSpeechRecognition ?? null;
}

const MODALITY_ORDER: { id: ResponseModality; label: string; title: string }[] = [
  { id: "auto", label: "Auto", title: "Speak replies to voice; text replies to typed messages" },
  { id: "voice_subtitles", label: "Voice", title: "Always speak replies with synchronized subtitles" },
  { id: "text_only", label: "Text", title: "Text-only replies (no automatic voice playback)" },
];

export interface JarvisPanelProps {
  standalone?: boolean;
  defaultProviderId?: string | null;
  defaultModel?: string | null;
  onMinimize?: () => void;
  onOpenApp?: () => void;
  className?: string;
}

/**
 * Compact unified Voice + Text interaction surface anchored to the floating ALPHA circle.
 * One assistant (`ALPHA`), one SQLite v4 `conversation_id` across both voice and text,
 * real streaming execution deltas, live partial STT subtitles, and sentence-synced SAPI TTS subtitles.
 */
export function JarvisPanel({
  standalone = false,
  defaultProviderId = null,
  defaultModel = null,
  onMinimize,
  onOpenApp,
  className,
}: JarvisPanelProps) {
  const [snap, setSnap] = useState<JarvisSnapshot | null>(null);
  const [voiceStatus, setVoiceStatus] = useState<VoiceStatus | null>(null);
  const [messages, setMessages] = useState<ConversationMessageRecord[]>([]);
  const [streamingText, setStreamingText] = useState("");
  const [draft, setDraft] = useState("");
  const [attachments, setAttachments] = useState<AttachmentItem[]>([]);
  const [micLevel, setMicLevel] = useState(0);
  const [recording, setRecording] = useState(false);
  const [sessionActive, setSessionActive] = useState(false);
  const [errorText, setErrorText] = useState<string | null>(null);
  const [submitting, setSubmitting] = useState(false);
  const [showDiag, setShowDiag] = useState(false);
  const [visionPickerOpen, setVisionPickerOpen] = useState(false);
  const [reasoningPickerOpen, setReasoningPickerOpen] = useState(false);
  const [capturing, setCapturing] = useState(false);
  const [permProfile, setPermProfile] = useState<"read_only" | "approval_required" | "trusted">("approval_required");

  const visionModelBtnRef = useRef<HTMLButtonElement | null>(null);
  const reasoningModelBtnRef = useRef<HTMLButtonElement | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLTextAreaElement | null>(null);
  const speechRef = useRef<InstanceType<SpeechRecCtor> | null>(null);
  const sessionActiveRef = useRef(false);
  const convIdRef = useRef<string>("");
  sessionActiveRef.current = sessionActive;

  const loadMessages = useCallback(async (cid: string) => {
    if (!isTauriRuntime() || !cid) return;
    try {
      // Independent Alpha Vision memory (never reads Alpha Code chat SQLite)
      const list = await alphaIpc.vision2GetMessages(cid);
      setMessages(list);
    } catch {
      // ignore offline
    }
  }, []);

  const refreshState = useCallback(async () => {
    if (!isTauriRuntime()) return;
    const [j, v] = await Promise.all([
      alphaIpc.jarvisGetState().catch(() => null),
      alphaIpc.voiceGetStatus().catch(() => null),
    ]);
    if (j) {
      setSnap(j);
      setSessionActive(j.session_mode === "conversation");
      if (j.conversation_id !== convIdRef.current) {
        convIdRef.current = j.conversation_id;
        await loadMessages(j.conversation_id);
      }
    }
    if (v) setVoiceStatus(v);
  }, [loadMessages]);

  useEffect(() => {
    void refreshState();
  }, [refreshState]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let active = true;
    const unlisteners: (() => void)[] = [];

    void listen<JarvisSnapshot>("alpha://jarvis-event", (ev) => {
      if (!active || !ev.payload) return;
      const next = ev.payload;
      setSnap(next);
      setSessionActive(next.session_mode === "conversation");
      if (next.conversation_id !== convIdRef.current) {
        convIdRef.current = next.conversation_id;
        setStreamingText("");
      }
      if (
        next.state === "COMPLETED" ||
        next.state === "IDLE" ||
        next.state === "INTERRUPTED" ||
        next.state === "ERROR" ||
        next.state === "WAITING_FOR_APPROVAL"
      ) {
        setStreamingText("");
        void loadMessages(next.conversation_id);
      }
    }).then((fn) => unlisteners.push(fn));

    void listen<{
      state?: string;
      level?: number;
      subtitle_text?: string;
      subtitle_index?: number;
      total_sentences?: number;
      speaking?: boolean;
      completed?: boolean;
      error?: string;
    }>("alpha://voice-event", (ev) => {
      if (!active || !ev.payload) return;
      const p = ev.payload;
      if (typeof p.level === "number") setMicLevel(p.level);
      if (typeof p.subtitle_text === "string" && p.speaking) {
        setSnap((prev) =>
          prev
            ? {
                ...prev,
                state: "SPEAKING",
                assistant_subtitle: p.subtitle_text ?? "",
                subtitle_index: p.subtitle_index ?? 0,
                subtitle_total: p.total_sentences ?? 1,
              }
            : prev
        );
      }
      if (p.completed) {
        setSnap((prev) =>
          prev && prev.state === "SPEAKING" ? { ...prev, state: "IDLE" } : prev
        );
        void refreshState();
      }
      if (p.error) {
        setRecording(false);
        setErrorText(p.error);
      }
    }).then((fn) => unlisteners.push(fn));

    void listen<{
      session_id: string;
      event_type: string;
      payload?: { delta?: string; state?: string };
    }>("alpha://vision2-event", (ev) => {
      if (!active || !ev.payload) return;
      const e = ev.payload;
      if (convIdRef.current && e.session_id && e.session_id !== convIdRef.current) return;
      if (e.event_type === "vision.response.delta") {
        const delta = String(e.payload?.delta ?? "");
        if (delta) setStreamingText((prev) => prev + delta);
      } else if (
        e.event_type === "vision.response.completed" ||
        e.event_type === "vision.error" ||
        e.event_type === "vision.task.cancelled" ||
        e.event_type === "vision.memory.updated"
      ) {
        if (e.event_type !== "vision.memory.updated") {
          setStreamingText("");
        }
        if (convIdRef.current) void loadMessages(convIdRef.current);
      }
    }).then((fn) => unlisteners.push(fn));

    return () => {
      active = false;
      for (const fn of unlisteners) fn();
    };
  }, [loadMessages, refreshState]);

  useEffect(() => {
    const el = listRef.current;
    if (!el) return;
    el.scrollTop = el.scrollHeight;
  }, [messages.length, streamingText, snap?.assistant_subtitle, snap?.user_subtitle]);

  useEffect(() => {
    const el = inputRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(110, Math.max(36, el.scrollHeight))}px`;
  }, [draft]);

  const submitUnified = useCallback(
    async (text: string, modality: "voice" | "text") => {
      const clean = text.trim();
      if (!clean || submitting) return;
      setErrorText(null);
      setSubmitting(true);
      if (modality === "text") setDraft("");
      try {
        const res = await alphaIpc.jarvisSubmitInput({
          text: clean,
          input_modality: modality,
          conversation_id: convIdRef.current || null,
          provider_id: defaultProviderId,
          model_id: defaultModel,
          attachments: attachments.map((a) => a.path),
        });
        setAttachments([]);
        setSnap(res.snapshot);
        if (res.speech_error) setErrorText(res.speech_error);
        if (res.conversation_id) {
          convIdRef.current = res.conversation_id;
          await loadMessages(res.conversation_id);
        }
      } catch (err) {
        setErrorText(String(err));
      } finally {
        setSubmitting(false);
      }
    },
    [attachments, defaultModel, defaultProviderId, loadMessages, submitting]
  );

  const stopListening = useCallback(
    async (transcribeNative: boolean) => {
      if (speechRef.current) {
        try {
          speechRef.current.stop();
        } catch {
          // ignore
        }
        speechRef.current = null;
      }
      setRecording(false);
      setMicLevel(0);
      if (!isTauriRuntime()) return;
      if (transcribeNative) {
        try {
          const stopped = await alphaIpc.voiceStopRecording();
          if (stopped.transcript) {
            await alphaIpc.jarvisSetPartialSubtitle(stopped.transcript, true);
            await submitUnified(stopped.transcript, "voice");
          } else if (stopped.error) {
            setErrorText(stopped.error);
            await alphaIpc.jarvisSetSessionMode("idle");
          }
        } catch (err) {
          setErrorText(String(err));
        }
      } else {
        await alphaIpc.voiceCancelRecording().catch(() => {});
      }
    },
    [submitUnified]
  );

  const startListening = useCallback(
    async (continuous: boolean) => {
      setErrorText(null);
      if (!isTauriRuntime()) {
        setErrorText("Desktop bridge offline.");
        return;
      }
      // Barge-in: immediately interrupt active speech before listening.
      await alphaIpc.voiceStopSpeaking().catch(() => {});
      const vs = await alphaIpc.voiceGetStatus().catch(() => null);
      if (vs) setVoiceStatus(vs);

      // Prefer real-time partial transcription via Web Speech when configured OR when local whisper binary is absent.
      const useWebSpeech =
        !vs || vs.settings.stt_engine === "web_speech" || (!vs.local_whisper_available && vs.settings.stt_engine === "local_whisper");
      if (useWebSpeech) {
        const Ctor = getSpeechCtor();
        if (Ctor) {
          try {
            const rec = new Ctor();
            rec.lang = vs?.settings.input_language && vs.settings.input_language !== "auto"
              ? vs.settings.input_language
              : navigator.language || "en-US";
            rec.interimResults = true;
            rec.continuous = continuous;
            rec.maxAlternatives = 1;
            rec.onresult = (ev) => {
              let partial = "";
              let finalChunk = "";
              for (let i = ev.resultIndex ?? 0; i < ev.results.length; i += 1) {
                const res = ev.results[i];
                const txt = res[0]?.transcript ?? "";
                if (res.isFinal) finalChunk += txt;
                else partial += txt;
              }
              if (partial.trim()) {
                void alphaIpc.jarvisSetPartialSubtitle(partial.trim(), false);
              }
              if (finalChunk.trim()) {
                void alphaIpc.jarvisSetPartialSubtitle(finalChunk.trim(), true);
                if (!continuous) {
                  setRecording(false);
                  void submitUnified(finalChunk.trim(), "voice");
                } else {
                  void submitUnified(finalChunk.trim(), "voice");
                }
              }
            };
            rec.onerror = (ev) => {
              setRecording(false);
              setErrorText(ev.error ? `Speech recognition: ${ev.error}` : "Microphone unavailable.");
            };
            rec.onend = () => {
              setRecording(false);
              if (continuous && sessionActiveRef.current) {
                // Keep explicit conversation session active until user clicks End session.
                setTimeout(() => {
                  if (sessionActiveRef.current) void startListening(true);
                }, 250);
              }
            };
            speechRef.current = rec;
            setRecording(true);
            await alphaIpc.jarvisSetSessionMode(continuous ? "conversation" : "push_to_talk");
            rec.start();
            return;
          } catch (err) {
            setErrorText(String(err));
            return;
          }
        }
      }

      // Native cpal capture + whisper-cli or local_http STT.
      try {
        await alphaIpc.voiceStartRecording();
        setRecording(true);
        await alphaIpc.jarvisSetSessionMode(continuous ? "conversation" : "push_to_talk");
      } catch (err) {
        setRecording(false);
        setErrorText(String(err));
      }
    },
    [submitUnified]
  );

  const handleToggleMic = async () => {
    if (recording) {
      const nativeActive = voiceStatus?.settings.stt_engine !== "web_speech" && !speechRef.current;
      await stopListening(nativeActive);
    } else {
      await startListening(false);
    }
  };

  const handleToggleSession = async () => {
    if (sessionActive) {
      setSessionActive(false);
      await stopListening(false);
      await alphaIpc.jarvisSetSessionMode("idle").catch(() => {});
    } else {
      setSessionActive(true);
      await startListening(true);
    }
  };

  const handleInterrupt = async () => {
    setSessionActive(false);
    setRecording(false);
    setMicLevel(0);
    if (speechRef.current) {
      try {
        speechRef.current.stop();
      } catch {
        // ignore
      }
      speechRef.current = null;
    }
    if (isTauriRuntime()) {
      const next = await alphaIpc.jarvisInterrupt("Stopped by user").catch(() => null);
      if (next) setSnap(next);
    }
  };

  const handleCycleModality = async () => {
    const cur = snap?.response_modality ?? "auto";
    const idx = MODALITY_ORDER.findIndex((m) => m.id === cur);
    const next = MODALITY_ORDER[(idx + 1) % MODALITY_ORDER.length];
    if (!isTauriRuntime()) return;
    const updated = await alphaIpc.jarvisSetModality(next.id).catch(() => null);
    if (updated) setSnap(updated);
  };

  const handleNewChat = async () => {
    if (!isTauriRuntime()) return;
    setStreamingText("");
    setErrorText(null);
    const next = await alphaIpc.jarvisNewConversation().catch(() => null);
    if (next) {
      setSnap(next);
      convIdRef.current = next.conversation_id;
      setMessages([]);
    }
  };

  const handlePickFiles = async () => {
    if (!isTauriRuntime()) return;
    try {
      const picked = await openNativeDialog({ multiple: true, directory: false, title: "Attach files" });
      if (!picked) return;
      const paths = Array.isArray(picked) ? picked : [picked];
      const stats = await alphaIpc.statAttachmentFiles(paths);
      setAttachments((prev) => [
        ...prev,
        ...stats.map((s) => ({ path: s.path, name: s.name, size: s.size })),
      ]);
    } catch (err) {
      setErrorText(String(err));
    }
  };

  const handleScreenshot = async () => {
    if (!isTauriRuntime() || capturing) return;
    setCapturing(true);
    try {
      const shot = await alphaIpc.captureScreenshotAttachment();
      setAttachments((prev) => [
        ...prev,
        {
          path: shot.path,
          name: shot.name,
          size: shot.size,
          previewUrl: shot.preview_url,
          isImage: true,
        },
      ]);
      inputRef.current?.focus();
    } catch (err) {
      setErrorText(String(err));
    } finally {
      setCapturing(false);
    }
  };

  const handleApproval = async (approved: boolean) => {
    const id = snap?.pending_approval?.id;
    if (!id || !isTauriRuntime()) return;
    try {
      const next = await alphaIpc.jarvisRespondApproval(id, approved);
      setSnap(next);
      await loadMessages(next.conversation_id);
    } catch (err) {
      setErrorText(String(err));
    }
  };

  const state = snap?.state ?? "IDLE";
  const modalityMeta = MODALITY_ORDER.find((m) => m.id === (snap?.response_modality ?? "auto")) ?? MODALITY_ORDER[0];
  const isActive =
    submitting ||
    recording ||
    state === "SPEAKING" ||
    state === "EXECUTING" ||
    state === "THINKING" ||
    state === "OBSERVING" ||
    state === "VERIFYING" ||
    state === "UNDERSTANDING" ||
    state === "PLANNING";

  const lastUserMsg = [...messages].reverse().find((m) => m.role === "user");

  return (
    <div
      className={cn(
        "flex h-full min-h-0 flex-col overflow-hidden rounded-[var(--radius-xl)] border border-[var(--border-strong)] bg-[var(--bg-composer)] text-[var(--text-body)]",
        standalone && "shadow-2xl",
        className
      )}
    >
      {/* Compact Unified Header (single Vision model trigger, zero duplicate bar) */}
      <header className="flex shrink-0 items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-3.5 py-2.5">
        <div className="flex min-w-0 items-center gap-2">
          <AlphaVisionMark size={16} className="shrink-0 text-[var(--text-primary)]" />
          <span
            className="text-[11.5px] font-semibold tracking-[0.14em] text-[var(--text-primary)]"
            style={{ fontFamily: "var(--font-display)" }}
          >
            ALPHA
          </span>
          <span className="hidden sm:inline truncate font-mono text-[10px] text-[var(--text-tertiary)]">
            · {jarvisStateLabel(state)}
          </span>
        </div>

        <div className="flex shrink-0 items-center gap-1">
          <button
            ref={visionModelBtnRef}
            type="button"
            onClick={() => {
              setReasoningPickerOpen(false);
              setVisionPickerOpen((v) => !v);
            }}
            aria-label="Select ALPHA VISION perception model"
            aria-expanded={visionPickerOpen}
            aria-haspopup="dialog"
            title="Vision perception model (isolated from chat)"
            className="inline-flex h-6 max-w-[144px] items-center gap-1 rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-surface)] px-2 font-mono text-[10px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer transition-colors"
          >
            <Eye className="h-2.5 w-2.5 shrink-0 text-[var(--text-secondary)]" aria-hidden="true" />
            <span className="truncate">{snap?.vision_model_id || "Vision model"}</span>
          </button>
          <button
            ref={reasoningModelBtnRef}
            type="button"
            onClick={() => {
              setVisionPickerOpen(false);
              setReasoningPickerOpen((v) => !v);
            }}
            aria-label="Select ALPHA VISION reasoning model"
            aria-expanded={reasoningPickerOpen}
            aria-haspopup="dialog"
            title="Vision reasoning model (isolated from chat)"
            className="hidden sm:inline-flex h-6 max-w-[144px] items-center gap-1 rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-surface)] px-2 font-mono text-[10px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer transition-colors"
          >
            <span className="truncate">{snap?.reasoning_model_id || "Reasoning"}</span>
          </button>
          <button
            type="button"
            onClick={() => void handleNewChat()}
            title="New conversation"
            aria-label="New conversation"
            className="flex h-6 w-6 items-center justify-center rounded-[var(--radius-xs)] text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            <Plus className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
          <button
            type="button"
            onClick={() => setShowDiag((v) => !v)}
            title="Voice mode, permissions & diagnostics"
            aria-label="Toggle diagnostics"
            aria-expanded={showDiag}
            className={cn(
              "flex h-6 w-6 items-center justify-center rounded-[var(--radius-xs)] text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer",
              showDiag && "bg-[var(--bg-hover)] text-[var(--text-primary)]"
            )}
          >
            <SlidersHorizontal className="h-3 w-3" aria-hidden="true" />
          </button>
          {onOpenApp && (
            <button
              type="button"
              onClick={onOpenApp}
              title="Open main window"
              aria-label="Open main window"
              className="flex h-6 w-6 items-center justify-center rounded-[var(--radius-xs)] text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <ExternalLink className="h-3 w-3" aria-hidden="true" />
            </button>
          )}
          {onMinimize && (
            <button
              type="button"
              onClick={onMinimize}
              title="Minimize to circle"
              aria-label="Minimize to circle"
              className="flex h-6 w-6 items-center justify-center rounded-[var(--radius-xs)] text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <Minus className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          )}
        </div>
      </header>

      <ModelSelector
        open={visionPickerOpen}
        anchorRef={visionModelBtnRef}
        selectedProviderId={snap?.vision_provider_id ?? null}
        selectedModel={snap?.vision_model_id ?? ""}
        title="ALPHA VISION model"
        visionOnly={true}
        persistGlobalHistory={false}
        placement="auto"
        align="right"
        width={standalone ? 360 : 620}
        maxHeight={460}
        onSelect={(sel) => {
          if (!isTauriRuntime()) return;
          if (!sel) {
            void alphaIpc
              .jarvisSetVisionModel(null, null)
              .then((next) => setSnap(next))
              .catch((err) => setErrorText(String(err)));
            return;
          }
          // Strictly validate image/vision capability before persisting the vision model.
          void alphaIpc
            .vision2ValidateModel(sel.model, sel.supportsVision === true)
            .then(() => alphaIpc.jarvisSetVisionModel(sel.providerId, sel.model))
            .then((next) => {
              setErrorText(null);
              setSnap(next);
            })
            .catch((err) => setErrorText(String(err)));
        }}
        onClose={() => setVisionPickerOpen(false)}
        onOpenSettings={() => {
          setVisionPickerOpen(false);
          onOpenApp?.();
        }}
      />

      <ModelSelector
        open={reasoningPickerOpen}
        anchorRef={reasoningModelBtnRef}
        selectedProviderId={snap?.reasoning_provider_id ?? null}
        selectedModel={snap?.reasoning_model_id ?? ""}
        title="Vision reasoning model"
        visionOnly={false}
        persistGlobalHistory={false}
        placement="auto"
        align="right"
        width={standalone ? 360 : 620}
        maxHeight={460}
        onSelect={(sel) => {
          if (!isTauriRuntime()) return;
          void alphaIpc
            .jarvisSetReasoningModel(sel?.providerId ?? null, sel?.model ?? null)
            .then((next) => {
              setErrorText(null);
              setSnap(next);
            })
            .catch((err) => setErrorText(String(err)));
        }}
        onClose={() => setReasoningPickerOpen(false)}
        onOpenSettings={() => {
          setReasoningPickerOpen(false);
          onOpenApp?.();
        }}
      />

      {/* Optional Progressive-Disclosure Controls & Diagnostics */}
      {showDiag && (
        <div className="shrink-0 space-y-2 border-b border-[var(--border-subtle)] bg-[var(--bg-sidebar)] px-3.5 py-2.5 text-[11px] text-[var(--text-secondary)]">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-mono text-[10px] text-[var(--text-tertiary)]">Response mode</span>
            <button
              type="button"
              onClick={() => void handleCycleModality()}
              title={modalityMeta.title}
              aria-label={`Response mode: ${modalityMeta.label}. Click to switch`}
              className="inline-flex h-6 items-center gap-1 rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-surface)] px-2 font-mono text-[10px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
            >
              {modalityMeta.id === "text_only" ? (
                <VolumeX className="h-2.5 w-2.5" aria-hidden="true" />
              ) : (
                <Volume2 className="h-2.5 w-2.5" aria-hidden="true" />
              )}
              {modalityMeta.label}
            </button>
          </div>
          <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[10px]">
            <span>Conv: {(snap?.conversation_id ?? "—").slice(0, 14)}</span>
            <span>STT: {voiceStatus?.local_whisper_available ? "whisper-cli" : voiceStatus?.settings.stt_engine ?? "web_speech"}</span>
            <span>TTS: {voiceStatus?.windows_sapi_available ? "SAPI" : voiceStatus?.local_piper_available ? "Piper" : "web"}</span>
          </div>
          {snap?.active_window_title && (
            <p className="truncate font-mono text-[10px] text-[var(--text-tertiary)]">
              Window: {snap.active_window_title}
            </p>
          )}
          <div className="flex items-center gap-1.5">
            {(["read_only", "approval_required", "trusted"] as const).map((prof) => (
              <button
                key={prof}
                type="button"
                onClick={() => {
                  setPermProfile(prof);
                  void alphaIpc.visionEmbeddedSetProfile(prof).catch(() => {});
                }}
                className={cn(
                  "rounded-[var(--radius-xs)] border px-2 py-0.5 font-mono text-[9.5px] cursor-pointer",
                  permProfile === prof
                    ? "border-[var(--text-primary)] bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                    : "border-[var(--border)] text-[var(--text-tertiary)] hover:text-[var(--text-primary)]"
                )}
              >
                {prof === "read_only" ? "Read-only" : prof === "approval_required" ? "Ask first" : "Trusted"}
              </button>
            ))}
          </div>
        </div>
      )}

      {/* Live Speech Subtitles (user partial/final & sentence-synced assistant TTS) */}
      {(recording || state === "SPEAKING" || (snap?.user_subtitle && !snap.user_subtitle_final)) && (
        <div
          role="status"
          aria-live="polite"
          className="shrink-0 space-y-1 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-2"
        >
          {(recording || (snap?.user_subtitle && !snap.user_subtitle_final)) && (
            <div className="flex items-center gap-2 text-[11.5px] text-[var(--text-primary)]">
              <span className="shrink-0 font-mono text-[9.5px] uppercase tracking-[0.08em] text-[var(--text-tertiary)]">
                You
              </span>
              <span className="truncate">
                {snap?.user_subtitle || "Listening…"}
              </span>
              <span className="ml-auto flex items-center gap-[2px]" aria-hidden="true">
                {[0.4, 0.85, 1, 0.65].map((s, i) => (
                  <span
                    key={i}
                    style={{ height: `${Math.max(3, Math.round((0.25 + micLevel * 0.75) * 12 * s))}px` }}
                    className="w-[2px] rounded-full bg-[var(--text-primary)]"
                  />
                ))}
              </span>
            </div>
          )}
          {state === "SPEAKING" && snap?.assistant_subtitle && (
            <div className="flex items-start gap-2 text-[12px] text-[var(--text-primary)]">
              <span className="mt-0.5 shrink-0 font-mono text-[9.5px] uppercase tracking-[0.08em] text-[var(--text-tertiary)]">
                ALPHA
                {snap.subtitle_total > 1 ? ` ${snap.subtitle_index + 1}/${snap.subtitle_total}` : ""}
              </span>
              <span className="leading-[1.45]">{snap.assistant_subtitle}</span>
            </div>
          )}
        </div>
      )}

      {/* Pending Safety Approval Card */}
      {snap?.pending_approval && (
        <div className="shrink-0 border-b border-[var(--border-strong)] bg-[var(--bg-surface)] px-3.5 py-3 space-y-2">
          <div className="flex items-start gap-2">
            <ShieldAlert className="mt-0.5 h-4 w-4 shrink-0 text-[var(--text-primary)]" aria-hidden="true" />
            <div className="min-w-0">
              <p className="text-[12.5px] font-medium text-[var(--text-primary)]">
                {snap.pending_approval.title}
              </p>
              <p className="text-[11.5px] text-[var(--text-secondary)]">
                {snap.pending_approval.reason}
              </p>
            </div>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => void handleApproval(true)}
              className="inline-flex h-7 items-center gap-1 rounded-[var(--radius-sm)] bg-[var(--text-primary)] px-3 text-[11.5px] font-medium text-[var(--bg-app)] cursor-pointer"
            >
              <Check className="h-3 w-3" aria-hidden="true" />
              Allow once
            </button>
            <button
              type="button"
              onClick={() => void handleApproval(false)}
              className="inline-flex h-7 items-center gap-1 rounded-[var(--radius-sm)] border border-[var(--border)] px-3 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              Deny
            </button>
          </div>
        </div>
      )}

      {/* Unified Voice + Text Conversation History */}
      <div
        ref={listRef}
        className="min-h-0 flex-1 overflow-y-auto overscroll-contain px-3.5 py-3 space-y-3"
      >
        {messages.length === 0 && !streamingText ? (
          <div className="flex h-full flex-col items-center justify-center px-4 text-center">
            <AlphaVisionMark size={24} className="mb-3 text-[var(--text-tertiary)]" />
            <p className="text-[13px] font-medium text-[var(--text-primary)]">
              Ask or tell ALPHA what to do
            </p>
            <p className="mt-1 text-[11.5px] leading-[1.48] text-[var(--text-tertiary)]">
              Speak or type in the same conversation. Switch anytime without losing context.
            </p>
          </div>
        ) : (
          messages.map((m) => (
            <div
              key={m.id}
              className={cn(
                "flex flex-col gap-0.5",
                m.role === "user" ? "items-end" : "items-start"
              )}
            >
              <span className="font-mono text-[9.5px] uppercase tracking-[0.08em] text-[var(--text-tertiary)]">
                {m.role === "user" ? "You" : "ALPHA"}
              </span>
              <div
                className={cn(
                  "max-w-[92%] rounded-[var(--radius-md)] px-3 py-2 text-[12.5px]",
                  m.role === "user"
                    ? "bg-[var(--bg-elevated)] text-[var(--text-primary)] border border-[var(--border)]"
                    : "text-[var(--text-body)] px-0 py-0.5 max-w-full"
                )}
              >
                {m.role === "user" ? (
                  <p className="whitespace-pre-wrap break-words leading-[1.45]">
                    {m.content.replace(/^\[Mode:\s*[^\]]+\][^\n]*\n\n?/, "")}
                  </p>
                ) : (
                  <JarvisMarkdown content={m.content || (m.status === "RUNNING" ? "Thinking…" : m.error_message || "")} />
                )}
              </div>
            </div>
          ))
        )}

        {streamingText && (
          <div className="flex flex-col items-start gap-0.5">
            <span className="font-mono text-[9.5px] uppercase tracking-[0.08em] text-[var(--text-tertiary)]">
              ALPHA · streaming
            </span>
            <div className="max-w-full text-[var(--text-body)]">
              <JarvisMarkdown content={streamingText} />
            </div>
          </div>
        )}

        {errorText && (
          <p role="alert" className="rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1.5 text-[11.5px] text-[var(--danger)]">
            {errorText}
          </p>
        )}
      </div>

      {/* Explicit Conversation Session Banner */}
      {sessionActive && (
        <div className="flex shrink-0 items-center justify-between gap-2 border-t border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-1.5 text-[11px]">
          <span className="inline-flex items-center gap-1.5 text-[var(--text-primary)]">
            <Radio className="h-3 w-3 alpha-jarvis-breathe" aria-hidden="true" />
            Conversation session active
          </span>
          <button
            type="button"
            onClick={() => void handleToggleSession()}
            className="font-mono text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] underline underline-offset-2 cursor-pointer"
          >
            End session
          </button>
        </div>
      )}

      {/* Attachments strip */}
      {attachments.length > 0 && (
        <div className="flex shrink-0 flex-wrap gap-1.5 border-t border-[var(--border-subtle)] px-3 py-1.5">
          {attachments.map((a) => (
            <span
              key={a.path}
              className="inline-flex items-center gap-1 rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-surface)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-secondary)]"
            >
              {a.previewUrl && <img src={a.previewUrl} alt="" className="h-3.5 w-3.5 rounded-[2px] object-cover" />}
              <span className="max-w-[130px] truncate">{a.name}</span>
              <span className="text-[var(--text-tertiary)]">{formatBytes(a.size)}</span>
              <button
                type="button"
                aria-label={`Remove ${a.name}`}
                onClick={() => setAttachments((prev) => prev.filter((x) => x.path !== a.path))}
                className="text-[var(--text-tertiary)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <X className="h-2.5 w-2.5" aria-hidden="true" />
              </button>
            </span>
          ))}
        </div>
      )}

      {/* Unified Text + Voice Composer */}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          void submitUnified(draft, "text");
        }}
        className="shrink-0 border-t border-[var(--border-subtle)] bg-[var(--bg-composer)] p-2.5 space-y-2"
      >
        <textarea
          ref={inputRef}
          rows={1}
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void submitUnified(draft, "text");
            }
          }}
          placeholder="Message ALPHA or ask about your screen…"
          aria-label="Message ALPHA"
          className="w-full resize-none bg-transparent px-1.5 py-1 text-[12.5px] leading-[1.45] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)]"
        />

        <div className="flex items-center justify-between gap-1.5">
          <div className="flex items-center gap-0.5">
            <button
              type="button"
              onClick={() => void handlePickFiles()}
              title="Attach files"
              aria-label="Attach files"
              className="flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <Paperclip className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
            <button
              type="button"
              disabled={capturing}
              onClick={() => void handleScreenshot()}
              title="Attach screen capture"
              aria-label="Capture screenshot"
              className="flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] disabled:opacity-45 cursor-pointer"
            >
              <Camera className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
            <button
              type="button"
              onClick={() => void handleToggleMic()}
              title={recording ? "Stop listening" : "Push to talk"}
              aria-label={recording ? "Stop listening" : "Start push to talk"}
              className={cn(
                "flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] transition-colors cursor-pointer",
                recording
                  ? "bg-[var(--text-primary)] text-[var(--bg-app)]"
                  : "text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              )}
            >
              {recording ? (
                <MicOff className="h-3.5 w-3.5" aria-hidden="true" />
              ) : (
                <Mic className="h-3.5 w-3.5" aria-hidden="true" />
              )}
            </button>
            <button
              type="button"
              onClick={() => void handleToggleSession()}
              title={sessionActive ? "End conversation session" : "Start continuous voice conversation"}
              aria-label={sessionActive ? "End conversation session" : "Start conversation session"}
              className={cn(
                "flex h-7 items-center gap-1 rounded-[var(--radius-sm)] px-2 font-mono text-[10px] transition-colors cursor-pointer",
                sessionActive
                  ? "bg-[var(--bg-active)] text-[var(--text-primary)] border border-[var(--border-strong)]"
                  : "text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              )}
            >
              <Radio className="h-3 w-3" aria-hidden="true" />
              <span>{sessionActive ? "Live" : "Talk"}</span>
            </button>
            {lastUserMsg && !isActive && (
              <button
                type="button"
                onClick={() => void submitUnified(lastUserMsg.content, "text")}
                title="Retry last request"
                aria-label="Retry last request"
                className="flex h-7 w-7 items-center justify-center rounded-[var(--radius-sm)] text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <RotateCcw className="h-3 w-3" aria-hidden="true" />
              </button>
            )}
          </div>

          {isActive ? (
            <button
              type="button"
              onClick={() => void handleInterrupt()}
              aria-label="Stop"
              title="Interrupt & stop"
              className="inline-flex h-7 items-center gap-1 rounded-[var(--radius-sm)] bg-[var(--text-primary)] px-2.5 text-[11px] font-medium text-[var(--bg-app)] cursor-pointer"
            >
              <Square className="h-2.5 w-2.5 fill-current" aria-hidden="true" />
              Stop
            </button>
          ) : (
            <button
              type="submit"
              disabled={!draft.trim()}
              aria-label="Send message"
              className="flex h-7 w-7 items-center justify-center rounded-full bg-[var(--text-primary)] text-[var(--bg-app)] disabled:opacity-30 cursor-pointer"
            >
              <ArrowUp className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          )}
        </div>
      </form>
    </div>
  );
}
