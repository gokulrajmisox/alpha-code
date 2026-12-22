import { useCallback, useEffect, useRef, useState } from "react";
import { open as openNativeDialog } from "@tauri-apps/plugin-dialog";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  Activity,
  Brain,
  Captions,
  History,
  Pin,
  Plus,
  RefreshCw,
  Search,
  Trash2,
  Volume2,
  VolumeX,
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
  VisionMemoryItem,
  VoiceCaptionEvent,
  VoiceEventPayload,
} from "../../lib/types";

interface BrowserSpeechRecognition {
  continuous: boolean;
  interimResults: boolean;
  lang: string;
  onresult: ((ev: {
    resultIndex: number;
    results: ArrayLike<{ isFinal: boolean; 0: { transcript: string } }>;
  }) => void) | null;
  onerror: ((ev: { error?: string }) => void) | null;
  onend: (() => void) | null;
  start: () => void;
  stop: () => void;
}
import { cn } from "../../lib/utils";
import { KipCharacter, type CompanionMood } from "../companion/KipCharacter";
import type { LiveCaptionLine } from "./DesktopPerceptionOverlay";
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
  const [processingLabel, setProcessingLabel] = useState("");
  const [liveCaptions, setLiveCaptions] = useState<LiveCaptionLine[]>([]);
  const [captionsVisible, setCaptionsVisible] = useState(true);
  const [muted, setMuted] = useState(false);
  const [micLevel, setMicLevel] = useState(0);
  const [listening, setListening] = useState(false);
  const [micDenied, setMicDenied] = useState(false);
  const [overlayActive, setOverlayActive] = useState(false);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [memoryOpen, setMemoryOpen] = useState(false);
  const [diagOpen, setDiagOpen] = useState(false);
  const [memoryItems, setMemoryItems] = useState<VisionMemoryItem[]>([]);
  const [memorySearch, setMemorySearch] = useState("");
  const [memoryFilter, setMemoryFilter] = useState<string>("all");
  const [memoryDraft, setMemoryDraft] = useState("");
  const [memoryCategory, setMemoryCategory] = useState<string>("preference");
  const [memoryBusy, setMemoryBusy] = useState(false);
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
  const listeningRef = useRef(listening);
  listeningRef.current = listening;
  const mutedRef = useRef(muted);
  mutedRef.current = muted;
  const speechRecRef = useRef<BrowserSpeechRecognition | null>(null);
  const voiceModeRef = useRef<"native" | "webspeech" | null>(null);
  const lastDispatchedRef = useRef<{ text: string; at: number }>({ text: "", at: 0 });

  const pushLiveCaption = useCallback((speaker: "user" | "agent", text: string, isFinal: boolean) => {
    const clean = text.trim();
    if (!clean) return;
    setLiveCaptions((prev) => {
      const next = [...prev];
      const last = next[next.length - 1];
      if (last && last.speaker === speaker && (!last.isFinal || last.text === clean)) {
        next[next.length - 1] = {
          id: last.id,
          speaker,
          text: clean,
          isFinal,
        };
      } else {
        next.push({
          id: `${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
          speaker,
          text: clean,
          isFinal,
        });
      }
      return next.slice(-3);
    });
  }, []);

  const loadMessages = useCallback(async (sid?: string | null) => {
    if (!isTauriRuntime()) return;
    const rows = await alphaIpc.vision2GetMessages(sid ?? null).catch(() => []);
    setMessages(rows);
  }, []);

  const loadMemory = useCallback(async (q?: string, cat?: string) => {
    if (!isTauriRuntime()) return;
    const rows = await alphaIpc
      .vision2ListMemory(q ?? memorySearch, cat ?? memoryFilter)
      .catch(() => []);
    setMemoryItems(rows);
  }, [memorySearch, memoryFilter]);

  useEffect(() => {
    if (memoryOpen) {
      void loadMemory(memorySearch, memoryFilter);
    }
  }, [memoryOpen, memorySearch, memoryFilter, loadMemory]);

  const handleAddMemory = async () => {
    const text = memoryDraft.trim();
    if (!text || !isTauriRuntime()) return;
    setMemoryBusy(true);
    try {
      await alphaIpc.vision2AddMemory(memoryCategory, text, false);
      setMemoryDraft("");
      await loadMemory(memorySearch, memoryFilter);
    } catch (err) {
      setErrorText(String(err));
    } finally {
      setMemoryBusy(false);
    }
  };

  const handleTogglePinMemory = async (id: string) => {
    if (!isTauriRuntime()) return;
    await alphaIpc.vision2ToggleMemoryPin(id).catch(() => null);
    await loadMemory(memorySearch, memoryFilter);
  };

  const handleDeleteMemory = async (id: string) => {
    if (!isTauriRuntime()) return;
    await alphaIpc.vision2DeleteMemory(id).catch(() => false);
    await loadMemory(memorySearch, memoryFilter);
  };

  const handleClearMemory = async () => {
    if (!isTauriRuntime()) return;
    await alphaIpc.vision2ClearMemory().catch(() => 0);
    setMemoryItems([]);
  };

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
      if (j.response_modality === "text_only") {
        setMuted(true);
      } else if (j.response_modality === "auto") {
        setMuted(false);
        void alphaIpc.jarvisSetModality("voice_subtitles").catch(() => {});
      } else {
        setMuted(false);
      }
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
      const nextMood = jarvisToMood(ev.payload.state);
      setMood(nextMood);
      const st = ev.payload.state.toUpperCase();
      if (st === "OBSERVING") setProcessingLabel("Observing your screen…");
      else if (st === "UNDERSTANDING") setProcessingLabel("Understanding your request…");
      else if (st === "PLANNING") setProcessingLabel("Planning steps…");
      else if (st === "THINKING") setProcessingLabel("Thinking…");
      else if (st === "EXECUTING")
        setProcessingLabel(ev.payload.current_task || "Executing action…");
      else if (st === "VERIFYING") setProcessingLabel("Verifying result…");
      else if (st === "SPEAKING") setProcessingLabel("Speaking…");
      else if (st === "LISTENING") setProcessingLabel("Listening…");
      else if (st === "COMPLETED" || st === "IDLE" || st === "ERROR") setProcessingLabel("");
      if (ev.payload.assistant_subtitle) {
        setCaption(ev.payload.assistant_subtitle);
        if (st === "SPEAKING" || st === "COMPLETED") {
          pushLiveCaption("agent", ev.payload.assistant_subtitle, true);
        }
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
        setProcessingLabel("Responding…");
        setStreamingText((prev) => {
          const next = prev + p.delta!;
          pushLiveCaption("agent", next.slice(-240), false);
          return next;
        });
        setCaption((prev) => (prev + p.delta!).slice(-240));
      } else if (ev.payload.event_type === "vision.action.started" && p?.tool) {
        const label = p.tool.replace(/_/g, " ");
        setMood("executing");
        setProcessingLabel(`Processing ${label}…`);
        setCaption(`Working on ${label}`);
        pushLiveCaption("agent", `Working on ${label}…`, false);
      } else if (ev.payload.event_type === "vision.response.completed") {
        setStreamingText("");
        setProcessingLabel("");
        setMood("completed");
        if (p?.text) {
          setCaption(p.text);
          pushLiveCaption("agent", p.text, true);
        }
        setErrorText(null);
        void loadMessages(ev.payload.session_id);
      } else if (ev.payload.event_type === "vision.memory.updated") {
        void loadMemory();
      } else if (ev.payload.event_type === "vision.error" && p?.error) {
        setStreamingText("");
        setProcessingLabel("");
        setMood("error");
        setErrorText(p.error);
        setCaption(p.error);
        pushLiveCaption("agent", p.error, true);
      }
    }).then((fn) => unlisteners.push(fn));

    void listen<
      VoiceEventPayload & {
        live_mic?: boolean;
        speaking?: boolean;
        completed?: boolean;
        subtitle_text?: string;
        stt_notice?: string;
      }
    >("alpha://voice-event", (ev) => {
      if (!active || !ev.payload) return;
      if (typeof ev.payload.level === "number") setMicLevel(ev.payload.level);
      if (ev.payload.state === "speaking" || ev.payload.speaking === true) {
        setMood("speaking");
        setProcessingLabel("Speaking…");
        if (ev.payload.subtitle_text) {
          setCaption(ev.payload.subtitle_text);
          pushLiveCaption("agent", ev.payload.subtitle_text, true);
        }
      } else if (ev.payload.completed === true || ev.payload.speaking === false) {
        setProcessingLabel(listeningRef.current ? "Listening…" : "");
        setMood(listeningRef.current ? "listening" : "idle");
      } else if (ev.payload.state === "error" && ev.payload.error) {
        setListening(false);
        setMicLevel(0);
        setProcessingLabel("");
        setCaption(ev.payload.error);
        pushLiveCaption("agent", ev.payload.error, true);
      } else if (ev.payload.stt_notice) {
        setCaption(ev.payload.stt_notice);
      }
    }).then((fn) => unlisteners.push(fn));

    void listen<VoiceCaptionEvent>("voice://caption", (ev) => {
      if (!active || !ev.payload) return;
      const text = ev.payload.text.trim();
      if (!text) return;
      const speaker = ev.payload.speaker === "user" ? "user" : "agent";
      pushLiveCaption(speaker, text, Boolean(ev.payload.is_final));
      if (speaker === "agent") {
        setCaption(text);
        return;
      }
      if (!ev.payload.is_final) {
        if (listeningRef.current) {
          setCaption(text);
          setProcessingLabel("Hearing you…");
        }
        return;
      }
      if (voiceModeRef.current === "native" && listeningRef.current) {
        void dispatchNaturalVoiceCommand(text);
      }
    }).then((fn) => unlisteners.push(fn));

    return () => {
      active = false;
      for (const fn of unlisteners) fn();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [loadMessages]);

  useEffect(() => {
    return () => {
      if (speechRecRef.current) {
        try {
          speechRecRef.current.stop();
        } catch {
        }
        speechRecRef.current = null;
      }
      if (isTauriRuntime()) {
        void alphaIpc.stopMic().catch(() => {});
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
    setProcessingLabel("Thinking…");
    pushLiveCaption("user", prompt, true);
    setCaption(prompt.length > 60 ? "Thinking…" : `Working on "${prompt}"`);
    const attachedPaths = attachments.map((a) => a.path);
    setDraft("");
    setAttachments([]);

    if (!isTauriRuntime()) {
      setMood("error");
      setProcessingLabel("");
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
        setProcessingLabel("");
        setErrorText(res.speech_error || "Request failed");
        setCaption(res.speech_error || "Something went wrong.");
      } else if (res.handled_locally && res.assistant_text) {
        setMood(res.spoken ? "speaking" : "completed");
        setProcessingLabel(res.spoken ? "Speaking…" : "");
        setCaption(res.assistant_text);
        pushLiveCaption("agent", res.assistant_text, true);
        void loadMessages(res.conversation_id);
      }
    } catch (err) {
      setMood("error");
      setProcessingLabel("");
      setErrorText(String(err));
      setCaption(String(err));
    }
  };

  const handleToggleMute = async () => {
    const nextMuted = !muted;
    setMuted(nextMuted);
    if (!isTauriRuntime()) return;
    if (nextMuted) {
      await alphaIpc.voiceStopSpeaking().catch(() => {});
      await alphaIpc.jarvisSetModality("text_only").catch(() => {});
    } else {
      await alphaIpc.jarvisSetModality("voice_subtitles").catch(() => {});
      void alphaIpc.voiceSpeak("Voice output enabled.").catch(() => {});
    }
  };

  const stopLiveVoice = async () => {
    setListening(false);
    setMicLevel(0);
    voiceModeRef.current = null;
    if (speechRecRef.current) {
      try {
        speechRecRef.current.onend = null;
        speechRecRef.current.stop();
      } catch {
      }
      speechRecRef.current = null;
    }
    if (isTauriRuntime()) {
      await alphaIpc.stopMic().catch(() => {});
      await alphaIpc.voiceCancelRecording().catch(() => {});
    }
  };

  const dispatchNaturalVoiceCommand = async (rawText: string) => {
    const text = rawText.trim();
    if (!text) return;
    const now = Date.now();
    if (
      lastDispatchedRef.current.text.toLowerCase() === text.toLowerCase() &&
      now - lastDispatchedRef.current.at < 2500
    ) {
      return;
    }
    lastDispatchedRef.current = { text, at: now };
    setCaption(text);
    if (!isTauriRuntime()) {
      await handleSubmit(text, "voice");
      return;
    }
    try {
      const outcome = await alphaIpc.voiceProcessTranscript(text, "act", true);
      if (outcome.handled) {
        if (
          outcome.intent.action === "interrupt_all" ||
          outcome.intent.action === "end_session" ||
          outcome.intent.action === "mute_mic"
        ) {
          await stopLiveVoice();
          setMood("idle");
        } else {
          setMood(listeningRef.current ? "listening" : "completed");
        }
        setCaption(outcome.message || outcome.spoken_feedback || "Done.");
        void loadMemory();
        return;
      }
    } catch {
    }
    await handleSubmit(text, "voice");
  };

  const handleToggleMic = async () => {
    if (listening) {
      await stopLiveVoice();
      setMood("idle");
      setProcessingLabel("");
      setCaption("Voice paused.");
      return;
    }
    setMicDenied(false);
    setErrorText(null);

    if (isTauriRuntime()) {
      try {
        await alphaIpc.startMic();
        voiceModeRef.current = "native";
        setListening(true);
        setMood("listening");
        setProcessingLabel("Listening…");
        setCaption("Listening naturally… speak any command.");
        return;
      } catch (err) {
        const msg = String(err);
        if (/permission|denied|no microphone/i.test(msg)) {
          setMicDenied(true);
          setMood("error");
          setProcessingLabel("");
          setCaption("Microphone unavailable or permission denied.");
          return;
        }
      }
    }

    const w = window as unknown as {
      SpeechRecognition?: new () => BrowserSpeechRecognition;
      webkitSpeechRecognition?: new () => BrowserSpeechRecognition;
    };
    const RecCtor = w.SpeechRecognition || w.webkitSpeechRecognition;
    if (RecCtor) {
      try {
        const rec = new RecCtor();
        rec.continuous = true;
        rec.interimResults = true;
        rec.lang = "en-US";
        rec.onresult = (ev) => {
          let interim = "";
          let finalText = "";
          for (let i = ev.resultIndex; i < ev.results.length; i += 1) {
            const res = ev.results[i];
            const t = res?.[0]?.transcript ?? "";
            if (res.isFinal) finalText += ` ${t}`;
            else interim += t;
          }
          if (interim.trim()) {
            setCaption(interim.trim());
            pushLiveCaption("user", interim.trim(), false);
            setMicLevel(0.55);
          }
          if (finalText.trim()) {
            setMicLevel(0.2);
            pushLiveCaption("user", finalText.trim(), true);
            void dispatchNaturalVoiceCommand(finalText.trim());
          }
        };
        rec.onerror = (ev) => {
          const code = ev.error || "speech_error";
          if (code === "not-allowed" || code === "service-not-allowed") {
            setMicDenied(true);
            setListening(false);
            voiceModeRef.current = null;
            setMood("error");
            setProcessingLabel("");
            setCaption("Microphone permission denied.");
          }
        };
        rec.onend = () => {
          if (listeningRef.current && voiceModeRef.current === "webspeech") {
            try {
              rec.start();
            } catch {
              setListening(false);
              voiceModeRef.current = null;
            }
          }
        };
        speechRecRef.current = rec;
        voiceModeRef.current = "webspeech";
        rec.start();
        setListening(true);
        setMood("listening");
        setProcessingLabel("Listening…");
        setCaption("Live natural voice active — speak any instruction.");
        return;
      } catch {
        speechRecRef.current = null;
        voiceModeRef.current = null;
      }
    }

    setCaption("Speech recognition unavailable in this environment.");
  };

  const handleStop = async () => {
    await stopLiveVoice();
    setStreamingText("");
    if (isTauriRuntime()) {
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
            onClick={() => void handleToggleMute()}
            title={muted ? "Unmute Alpha Vision voice" : "Mute Alpha Vision voice"}
            aria-label={muted ? "Unmute voice" : "Mute voice"}
            aria-pressed={!muted}
            className={cn(
              "flex h-8 w-8 items-center justify-center rounded-full cursor-pointer transition-colors",
              muted
                ? "text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                : "bg-[var(--bg-surface)] text-[var(--accent)] border border-[var(--border)]"
            )}
          >
            {muted ? <VolumeX className="h-4 w-4" /> : <Volume2 className="h-4 w-4" />}
          </button>
          <button
            type="button"
            onClick={() => setCaptionsVisible((v) => !v)}
            title={captionsVisible ? "Hide live captions" : "Show live captions"}
            aria-label={captionsVisible ? "Hide live captions" : "Show live captions"}
            aria-pressed={captionsVisible}
            className={cn(
              "flex h-8 w-8 items-center justify-center rounded-full cursor-pointer transition-colors",
              captionsVisible
                ? "bg-[var(--bg-surface)] text-[var(--accent)] border border-[var(--border)]"
                : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            )}
          >
            <Captions className="h-4 w-4" />
          </button>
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
              setMemoryOpen(false);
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
              setDiagOpen(false);
              setMemoryOpen((v) => !v);
            }}
            title="Alpha Vision memory"
            aria-label="Alpha Vision memory"
            aria-pressed={memoryOpen}
            className={cn(
              "flex h-8 w-8 items-center justify-center rounded-full cursor-pointer transition-colors",
              memoryOpen
                ? "bg-[var(--bg-surface)] text-[var(--accent)] border border-[var(--border)]"
                : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            )}
          >
            <Brain className="h-4 w-4" />
          </button>
          <button
            type="button"
            onClick={() => {
              setHistoryOpen(false);
              setMemoryOpen(false);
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

      {/* Calm center stage: Alpha Pet + live Thinking/Processing Pill + Live Captions */}
      <main className="relative z-10 flex min-h-0 flex-1 flex-col items-center justify-center gap-4 px-6 pb-28">
        <KipCharacter
          mood={mood}
          micLevel={micLevel}
          size={92}
          onClick={() => void handleToggleMic()}
          title={listening ? "Click to stop listening" : "Click to speak"}
        />

        <AnimatePresence>
          {(busy || listening || mood === "speaking") && (
            <motion.div
              key="pet-loading-pill"
              initial={reduced ? false : { opacity: 0, y: 6 }}
              animate={{ opacity: 1, y: 0 }}
              exit={reduced ? undefined : { opacity: 0, y: -4 }}
              transition={{ duration: 0.18 }}
              className="inline-flex items-center gap-2 rounded-full border border-[var(--accent)]/30 bg-[var(--bg-surface)] px-3.5 py-1.5 text-[12px] font-medium text-[var(--text-primary)] shadow-sm"
            >
              <span className="flex items-center gap-1" aria-hidden="true">
                {[0, 1, 2].map((i) => (
                  <motion.span
                    key={i}
                    className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]"
                    animate={reduced ? undefined : { y: [0, -3, 0], opacity: [0.35, 1, 0.35] }}
                    transition={{
                      duration: 0.75,
                      repeat: Infinity,
                      delay: i * 0.14,
                      ease: "easeInOut",
                    }}
                  />
                ))}
              </span>
              <span className="max-w-[280px] truncate">
                {processingLabel ||
                  (mood === "listening"
                    ? "Listening…"
                    : mood === "speaking"
                      ? "Speaking…"
                      : mood === "executing"
                        ? "Processing…"
                        : "Thinking…")}
              </span>
              {listening && (
                <span className="ml-1 flex h-3 items-end gap-[2px]" aria-hidden="true">
                  {[0.7, 1.0, 0.8].map((mult, idx) => (
                    <span
                      key={idx}
                      className="w-[2.5px] rounded-full bg-[var(--accent)] transition-[height] duration-75"
                      style={{
                        height: `${Math.max(3, Math.round(3 + Math.min(1, micLevel) * 10 * mult))}px`,
                      }}
                    />
                  ))}
                </span>
              )}
            </motion.div>
          )}
        </AnimatePresence>

        {captionsVisible && liveCaptions.length > 0 ? (
          <div
            role="status"
            aria-live="polite"
            className="w-full max-w-[520px] space-y-1.5 rounded-2xl border border-[var(--border)] bg-[var(--bg-surface)] px-4 py-3 shadow-[0_10px_28px_rgba(17,17,17,0.06)]"
          >
            {liveCaptions.slice(-3).map((line) => (
              <div key={line.id} className="flex items-baseline gap-2.5 text-[13px] leading-[1.45]">
                <span
                  className={cn(
                    "shrink-0 rounded-full px-2 py-0.5 text-[10px] font-semibold tracking-[0.02em]",
                    line.speaker === "user"
                      ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                      : "bg-[var(--bg-canvas)] text-[var(--text-secondary)]"
                  )}
                >
                  {line.speaker === "user" ? "You" : "Alpha Vision"}
                </span>
                <p
                  className={cn(
                    "min-w-0 flex-1 break-words transition-colors duration-75",
                    line.isFinal
                      ? "text-[var(--text-primary)]"
                      : "italic text-[var(--text-secondary)]"
                  )}
                >
                  {line.text}
                  {!line.isFinal && (
                    <span
                      aria-hidden="true"
                      className="ml-1.5 inline-block h-1.5 w-1.5 animate-pulse rounded-full bg-[var(--accent)] align-middle"
                    />
                  )}
                </p>
              </div>
            ))}
          </div>
        ) : (
          <LiveCaptionStream
            text={streamingText || caption || (errorText ?? "")}
            speaking={mood === "speaking"}
            active={busy || listening}
            isError={mood === "error"}
            onToggleHistory={() => setHistoryOpen(true)}
          />
        )}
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

      <AnimatePresence>
        {memoryOpen && (
          <motion.aside
            initial={reduced ? false : { x: 24, opacity: 0 }}
            animate={{ x: 0, opacity: 1 }}
            exit={reduced ? undefined : { x: 24, opacity: 0 }}
            transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
            className="absolute right-4 top-14 bottom-24 z-30 flex w-[360px] max-w-[calc(100vw-32px)] flex-col rounded-2xl border border-[var(--border)] bg-[var(--bg-surface)] shadow-xl"
          >
            <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-4 py-2.5">
              <div className="flex items-center gap-1.5">
                <Brain className="h-3.5 w-3.5 text-[var(--accent)]" />
                <span className="text-[12.5px] font-semibold text-[var(--text-primary)]">
                  Vision Memory ({memoryItems.length})
                </span>
              </div>
              <div className="flex items-center gap-1">
                {memoryItems.length > 0 && (
                  <button
                    type="button"
                    onClick={() => void handleClearMemory()}
                    className="rounded-full px-2 py-0.5 text-[10.5px] text-[var(--error)] hover:bg-[var(--error)]/10 cursor-pointer"
                  >
                    Clear all
                  </button>
                )}
                <button
                  type="button"
                  aria-label="Close vision memory"
                  onClick={() => setMemoryOpen(false)}
                  className="rounded-full p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              </div>
            </div>

            <div className="space-y-2 border-b border-[var(--border-subtle)] p-3">
              <div className="flex items-center gap-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1.5">
                <Search className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
                <input
                  value={memorySearch}
                  onChange={(e) => setMemorySearch(e.target.value)}
                  placeholder="Search vision memory…"
                  className="w-full bg-transparent text-[12px] text-[var(--text-primary)] placeholder:text-[var(--text-secondary)] focus:outline-none"
                />
              </div>

              <div className="flex flex-wrap gap-1">
                {(
                  [
                    { id: "all", label: "All" },
                    { id: "preference", label: "Preference" },
                    { id: "workflow", label: "Workflow" },
                    { id: "app_context", label: "App" },
                    { id: "constraint", label: "Constraint" },
                    { id: "fact", label: "Fact" },
                  ] as const
                ).map((c) => (
                  <button
                    key={c.id}
                    type="button"
                    onClick={() => setMemoryFilter(c.id)}
                    className={cn(
                      "rounded-full px-2 py-0.5 text-[10.5px] font-medium transition-colors cursor-pointer",
                      memoryFilter === c.id
                        ? "bg-[var(--accent)] text-white"
                        : "bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                    )}
                  >
                    {c.label}
                  </button>
                ))}
              </div>

              <div className="flex items-center gap-1.5">
                <select
                  aria-label="Memory category"
                  value={memoryCategory}
                  onChange={(e) => setMemoryCategory(e.target.value)}
                  className="h-8 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2 text-[11px] text-[var(--text-primary)] focus:outline-none"
                >
                  <option value="preference">Preference</option>
                  <option value="workflow">Workflow</option>
                  <option value="app_context">App</option>
                  <option value="constraint">Constraint</option>
                  <option value="fact">Fact</option>
                </select>
                <input
                  value={memoryDraft}
                  onChange={(e) => setMemoryDraft(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" && !memoryBusy) void handleAddMemory();
                  }}
                  placeholder="Remember something for Vision…"
                  className="h-8 min-w-0 flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 text-[12px] text-[var(--text-primary)] placeholder:text-[var(--text-secondary)] focus:border-[var(--accent)] focus:outline-none"
                />
                <button
                  type="button"
                  disabled={memoryBusy || !memoryDraft.trim()}
                  onClick={() => void handleAddMemory()}
                  className="btn-primary btn-sm rounded-full px-3"
                >
                  Save
                </button>
              </div>
            </div>

            <div className="flex-1 space-y-2 overflow-y-auto p-3">
              {memoryItems.length === 0 ? (
                <p className="py-8 text-center text-[12px] text-[var(--text-tertiary)]">
                  No saved Vision memories yet. Add preferences, app habits, or say &ldquo;Remember that…&rdquo;.
                </p>
              ) : (
                memoryItems.map((item) => (
                  <div
                    key={item.id}
                    className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2.5 text-[12px]"
                  >
                    <div className="flex items-start justify-between gap-2">
                      <span className="rounded-full bg-[var(--accent-soft)] px-2 py-0.5 font-mono text-[9.5px] uppercase text-[var(--accent)]">
                        {item.category.replace("_", " ")}
                      </span>
                      <div className="flex items-center gap-1">
                        <button
                          type="button"
                          onClick={() => void handleTogglePinMemory(item.id)}
                          title={item.pinned ? "Unpin memory" : "Pin memory"}
                          aria-label={item.pinned ? "Unpin memory" : "Pin memory"}
                          className={cn(
                            "rounded-full p-1 transition-colors cursor-pointer",
                            item.pinned
                              ? "text-[var(--accent)] bg-[var(--accent-soft)]"
                              : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                          )}
                        >
                          <Pin className="h-3 w-3" />
                        </button>
                        <button
                          type="button"
                          onClick={() => void handleDeleteMemory(item.id)}
                          title="Delete memory"
                          aria-label="Delete memory"
                          className="rounded-full p-1 text-[var(--text-secondary)] hover:text-[var(--error)] cursor-pointer"
                        >
                          <Trash2 className="h-3 w-3" />
                        </button>
                      </div>
                    </div>
                    <p className="mt-1.5 whitespace-pre-wrap break-words leading-[1.45] text-[var(--text-primary)]">
                      {item.content}
                    </p>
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
