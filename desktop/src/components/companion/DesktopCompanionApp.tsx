import { useCallback, useEffect, useRef, useState } from "react";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { ArrowUp, ExternalLink, EyeOff, Mic, MicOff, Square, X } from "lucide-react";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type { JarvisSnapshot, VoiceEventPayload } from "../../lib/types";
import {
  AnimatedCaretTextarea,
  DesktopTargetBadge,
  type CursorActionPing,
  useMagnetic,
} from "./CompanionCursorFx";
import { KipCharacter, type CompanionMood } from "./KipCharacter";

interface DesktopCompanionAppProps {
  standalone?: boolean;
  defaultModel?: string | null;
  onDismiss?: () => void;
}

interface Vision2CompanionEvent {
  session_id: string;
  task_id: string;
  timestamp_ms: number;
  event_type: string;
  payload?: {
    state?: string;
    objective?: string | null;
    tool?: string;
    text?: string;
    error?: string | null;
  };
}

/**
 * Minimal floating Alpha Vision desktop companion (`#companion`).
 *
 * Strictly decoupled from Alpha Code chat (`ExecutionManager` / `daemon_session`):
 *   - Submits typed and voice instructions directly to Alpha Vision (`jarvisSubmitInput`).
 *   - Subscribes exclusively to `alpha://vision2-event`, `alpha://jarvis-event`,
 *     `alpha://voice-event`, and `alpha://companion-cursor`.
 *   - Interrupts only Alpha Vision tasks — never cancels Alpha Code chat executions.
 */
export function DesktopCompanionApp({
  standalone = false,
  onDismiss,
}: DesktopCompanionAppProps) {
  const reduced = useReducedMotion();
  const [expanded, setExpanded] = useState(!standalone);
  const [mood, setMood] = useState<CompanionMood>("idle");
  const [statusLabel, setStatusLabel] = useState("");
  const [instruction, setInstruction] = useState("");
  const [micLevel, setMicLevel] = useState(0);
  const [micDenied, setMicDenied] = useState(false);
  const [cursorPing, setCursorPing] = useState<CursorActionPing | null>(null);

  const resetTimerRef = useRef<number | null>(null);
  const dragStartRef = useRef<{ x: number; y: number } | null>(null);
  const draggedRef = useRef(false);
  const moodRef = useRef<CompanionMood>(mood);
  moodRef.current = mood;

  const micMag = useMagnetic(0.22);
  const sendMag = useMagnetic(0.22);

  const scheduleReturnIdle = useCallback((ms = 2600) => {
    if (resetTimerRef.current) window.clearTimeout(resetTimerRef.current);
    resetTimerRef.current = window.setTimeout(() => {
      setMood((curr) => (curr === "completed" || curr === "error" ? "idle" : curr));
      setStatusLabel("");
    }, ms);
  }, []);

  const syncExpanded = useCallback(
    async (next: boolean) => {
      setExpanded(next);
      if (standalone && isTauriRuntime()) {
        await alphaIpc.companionSetExpanded(next).catch(() => {});
      }
    },
    [standalone]
  );

  useEffect(() => {
    return () => {
      if (resetTimerRef.current) window.clearTimeout(resetTimerRef.current);
    };
  }, []);

  // Subscribe exclusively to Alpha Vision's own independent event streams
  useEffect(() => {
    if (!isTauriRuntime()) return;
    let active = true;
    const unlisteners: (() => void)[] = [];

    void listen<VoiceEventPayload>("alpha://voice-event", (ev) => {
      if (!active || !ev.payload) return;
      if (typeof ev.payload.level === "number") {
        setMicLevel(ev.payload.level);
      }
      if (ev.payload.state === "error") {
        const msg = ev.payload.error || "Microphone unavailable";
        if (/permission|denied|no microphone/i.test(msg)) setMicDenied(true);
        setMood("error");
        setStatusLabel(msg.length > 44 ? "Mic access needed" : msg);
        scheduleReturnIdle(3800);
      }
      if (ev.payload.speech_ended && moodRef.current === "listening") {
        void stopVoiceAndRun();
      }
    }).then((fn) => unlisteners.push(fn));

    void listen<Vision2CompanionEvent>("alpha://vision2-event", (ev) => {
      if (!active || !ev.payload) return;
      const p = ev.payload.payload;
      if (ev.payload.event_type === "vision.task.state") {
        const st = p?.state;
        if (st === "OBSERVING") {
          setMood("thinking");
          setStatusLabel("Observing…");
        } else if (st === "PLANNING" || st === "UNDERSTANDING") {
          setMood("thinking");
          setStatusLabel("Thinking…");
        } else if (st === "EXECUTING") {
          setMood("executing");
          setStatusLabel("Working…");
        } else if (st === "VERIFYING") {
          setMood("executing");
          setStatusLabel("Verifying…");
        } else if (st === "WAITING_FOR_APPROVAL") {
          setMood("thinking");
          setStatusLabel("Approval needed in Vision");
        } else if (st === "COMPLETED") {
          setMood("completed");
          setStatusLabel("Done");
          scheduleReturnIdle(2600);
        } else if (st === "CANCELLED") {
          setMood("idle");
          setStatusLabel("Stopped");
          scheduleReturnIdle(1400);
        } else if (st === "FAILED") {
          setMood("error");
          setStatusLabel("Needs attention");
          scheduleReturnIdle(3600);
        }
      } else if (ev.payload.event_type === "vision.action.started" && p?.tool) {
        setMood("executing");
        setStatusLabel(`Running ${p.tool.replace(/_/g, " ")}`);
      } else if (ev.payload.event_type === "vision.response.completed") {
        setMood("completed");
        setStatusLabel(p?.text ? p.text.slice(0, 42) : "Done");
        scheduleReturnIdle(3200);
      } else if (ev.payload.event_type === "vision.error") {
        setMood("error");
        setStatusLabel(p?.error ? p.error.slice(0, 42) : "Vision error");
        scheduleReturnIdle(3800);
      }
    }).then((fn) => unlisteners.push(fn));

    void listen<JarvisSnapshot>("alpha://jarvis-event", (ev) => {
      if (!active || !ev.payload) return;
      const st = ev.payload.state;
      if (st === "LISTENING") {
        setMood("listening");
        setStatusLabel("Listening…");
      } else if (st === "OBSERVING") {
        setMood("thinking");
        setStatusLabel("Observing…");
      } else if (st === "THINKING" || st === "UNDERSTANDING" || st === "PLANNING") {
        setMood("thinking");
        setStatusLabel("Thinking…");
      } else if (st === "EXECUTING" || st === "VERIFYING") {
        setMood("executing");
        setStatusLabel(st === "VERIFYING" ? "Verifying…" : "Working…");
      } else if (st === "SPEAKING") {
        setMood("completed");
        setStatusLabel(ev.payload.assistant_subtitle?.slice(0, 40) || "Speaking…");
      } else if (st === "INTERRUPTED") {
        setMood("idle");
        setStatusLabel("Stopped");
        scheduleReturnIdle(1400);
      } else if (st === "ERROR") {
        setMood("error");
        setStatusLabel(ev.payload.last_error?.slice(0, 42) || "Needs attention");
        scheduleReturnIdle(3800);
      } else if (st === "COMPLETED") {
        setMood("completed");
        setStatusLabel(ev.payload.assistant_subtitle?.slice(0, 42) || "Done");
        scheduleReturnIdle(2800);
      }
    }).then((fn) => unlisteners.push(fn));

    void listen<{ kind?: string; x?: number; y?: number; label?: string }>(
      "alpha://companion-cursor",
      (ev) => {
        if (!active || !ev.payload) return;
        setCursorPing({
          id: Date.now() + Math.random(),
          kind: (ev.payload.kind as CursorActionPing["kind"]) || "click",
          x: ev.payload.x,
          y: ev.payload.y,
          label: ev.payload.label,
        });
        window.setTimeout(() => {
          if (active) setCursorPing(null);
        }, 1600);
      }
    ).then((fn) => unlisteners.push(fn));

    return () => {
      active = false;
      for (const fn of unlisteners) fn();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [scheduleReturnIdle]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (mood === "listening" || mood === "thinking" || mood === "executing") {
          void handleInterrupt();
        } else if (expanded) {
          if (standalone) {
            void syncExpanded(false);
          } else {
            onDismiss?.();
          }
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  // Route every instruction strictly to Alpha Vision's independent execution system.
  const dispatchInstruction = useCallback(
    async (rawText: string, modality: "text" | "voice" = "text") => {
      const prompt = rawText.trim();
      if (!prompt) return;
      if (!isTauriRuntime()) {
        setMood("error");
        setStatusLabel("Desktop runtime unavailable");
        scheduleReturnIdle(2800);
        return;
      }

      if (resetTimerRef.current) window.clearTimeout(resetTimerRef.current);
      setMood("thinking");
      setStatusLabel("Thinking…");

      try {
        const res = await alphaIpc.jarvisSubmitInput({
          text: prompt,
          input_modality: modality,
        });
        setInstruction("");
        if (!res.ok) {
          setMood("error");
          setStatusLabel(res.speech_error?.slice(0, 44) || "Request failed");
          scheduleReturnIdle(3800);
        } else if (res.handled_locally && res.assistant_text) {
          setMood("completed");
          setStatusLabel(res.assistant_text.slice(0, 44));
          scheduleReturnIdle(2800);
        }
      } catch (err) {
        const msg = String(err);
        setMood("error");
        setStatusLabel(msg.length > 44 ? "Request failed" : msg);
        scheduleReturnIdle(3800);
      }
    },
    [scheduleReturnIdle]
  );

  const stopVoiceAndRun = useCallback(async () => {
    setMood("thinking");
    setStatusLabel("Transcribing…");
    setMicLevel(0);
    try {
      const stopRes = await alphaIpc.voiceStopRecording();
      if (stopRes.error) {
        setMood("error");
        setStatusLabel(
          /permission|denied|mic/i.test(stopRes.error) ? "Mic access needed" : "Voice error"
        );
        scheduleReturnIdle(3500);
        return;
      }
      const transcript = (stopRes.transcript || "").trim();
      if (!transcript) {
        setMood("idle");
        setStatusLabel("Didn't catch that");
        scheduleReturnIdle(1800);
        return;
      }
      setInstruction(transcript);
      await dispatchInstruction(transcript, "voice");
    } catch {
      setMood("error");
      setStatusLabel("Mic error");
      scheduleReturnIdle(3000);
    }
  }, [dispatchInstruction, scheduleReturnIdle]);

  const startVoice = useCallback(async () => {
    if (!expanded) void syncExpanded(true);
    setMicDenied(false);
    if (!isTauriRuntime()) {
      setMood("error");
      setStatusLabel("Mic requires desktop app");
      scheduleReturnIdle(2800);
      return;
    }
    try {
      await alphaIpc.voiceStartRecording();
      setMood("listening");
      setStatusLabel("Listening…");
    } catch (err) {
      const msg = String(err);
      if (/permission|denied|no microphone/i.test(msg)) {
        setMicDenied(true);
        setStatusLabel("Mic access denied");
      } else {
        setStatusLabel("Mic unavailable");
      }
      setMood("error");
      scheduleReturnIdle(3800);
    }
  }, [expanded, scheduleReturnIdle, syncExpanded]);

  // Interrupts ONLY Alpha Vision tasks — never cancels Alpha Code chat sessions.
  const handleInterrupt = useCallback(async () => {
    if (resetTimerRef.current) window.clearTimeout(resetTimerRef.current);
    setMicLevel(0);
    if (mood === "listening") {
      await alphaIpc.voiceCancelRecording().catch(() => {});
    }
    await alphaIpc.vision2CancelActive().catch(() => {});
    await alphaIpc.jarvisInterrupt("Stopped from companion").catch(() => {});
    setMood("idle");
    setStatusLabel("Stopped");
    scheduleReturnIdle(1400);
  }, [mood, scheduleReturnIdle]);

  const handleOpenVision = useCallback(() => {
    if (standalone && isTauriRuntime()) {
      void alphaIpc.companionOpenVision().catch(() => {
        void emit("alpha://open-vision", {});
      });
    } else {
      window.dispatchEvent(new CustomEvent("alpha-open-vision"));
    }
  }, [standalone]);

  const handleHideCompanion = useCallback(() => {
    if (standalone && isTauriRuntime()) {
      void alphaIpc.companionHide().catch(() => {});
    } else {
      onDismiss?.();
    }
  }, [onDismiss, standalone]);

  const handleCompanionClick = useCallback(() => {
    if (draggedRef.current) {
      draggedRef.current = false;
      return;
    }
    if (mood === "listening") {
      void stopVoiceAndRun();
      return;
    }
    if (mood === "thinking" || mood === "executing") {
      void handleInterrupt();
      return;
    }
    void startVoice();
  }, [handleInterrupt, mood, startVoice, stopVoiceAndRun]);

  const handlePointerDownDrag = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (!standalone || !isTauriRuntime() || e.button !== 0) return;
      dragStartRef.current = { x: e.screenX, y: e.screenY };
      draggedRef.current = false;
    },
    [standalone]
  );

  const handlePointerMoveDrag = useCallback(
    (e: React.PointerEvent<HTMLDivElement>) => {
      if (!standalone || !isTauriRuntime() || !dragStartRef.current) return;
      const dist = Math.hypot(
        e.screenX - dragStartRef.current.x,
        e.screenY - dragStartRef.current.y
      );
      if (dist > 6 && !draggedRef.current) {
        draggedRef.current = true;
        dragStartRef.current = null;
        void getCurrentWindow().startDragging().catch(() => {});
      }
    },
    [standalone]
  );

  const handlePointerUpDrag = useCallback(() => {
    dragStartRef.current = null;
    if (standalone && isTauriRuntime() && draggedRef.current) {
      void getCurrentWindow()
        .outerPosition()
        .then((p) => alphaIpc.companionSetPosition(p.x, p.y))
        .catch(() => {});
    }
  }, [standalone]);

  const isBusy = mood === "thinking" || mood === "executing";
  const displayStatus =
    statusLabel ||
    (mood === "listening"
      ? "Listening"
      : mood === "thinking"
        ? "Thinking"
        : mood === "executing"
          ? "Working"
          : mood === "completed"
            ? "Done"
            : mood === "error"
              ? micDenied
                ? "Mic access denied"
                : "Needs attention"
              : "");

  return (
    <div
      className={
        standalone
          ? "flex h-full w-full flex-col items-center justify-start bg-transparent pt-2 select-none"
          : "fixed bottom-6 right-6 z-[75] flex flex-col items-center gap-2 select-none"
      }
    >
      <div
        onPointerDown={handlePointerDownDrag}
        onPointerMove={handlePointerMoveDrag}
        onPointerUp={handlePointerUpDrag}
        className="relative flex flex-col items-center"
      >
        <KipCharacter
          mood={mood}
          micLevel={micLevel}
          size={72}
          onClick={handleCompanionClick}
          title={
            mood === "listening"
              ? "Click to finish speaking"
              : isBusy
                ? "Click to stop"
                : "Click to speak · Drag to move"
          }
        />
      </div>

      <AnimatePresence mode="wait">
        {(displayStatus || cursorPing) && (
          <motion.div
            key={cursorPing ? `ping-${cursorPing.id}` : `st-${displayStatus}`}
            initial={reduced ? false : { opacity: 0, y: 3 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: -2 }}
            transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
            className="mt-0.5 flex flex-col items-center gap-0.5"
          >
            {displayStatus && (
              <span
                className="font-mono text-[10.5px] font-medium tracking-[0.02em]"
                style={{
                  color:
                    mood === "error"
                      ? "#C62828"
                      : mood === "completed"
                        ? "#157A3D"
                        : mood === "listening" || mood === "executing"
                          ? "#3D4FE0"
                          : "#111111",
                  backgroundColor: "rgba(245, 245, 243, 0.94)",
                  padding: "1px 8px",
                  borderRadius: 2,
                }}
              >
                {displayStatus}
              </span>
            )}
            <DesktopTargetBadge ping={cursorPing} />
          </motion.div>
        )}
      </AnimatePresence>

      <AnimatePresence>
        {expanded && (
          <motion.div
            initial={reduced ? false : { opacity: 0, y: -8, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={reduced ? undefined : { opacity: 0, y: -6, scale: 0.97 }}
            transition={{ duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
            className="mt-2.5 w-[332px] max-w-[calc(100vw-24px)] border border-[#C9C9C7] bg-[#F5F5F3] p-3 shadow-[0_12px_28px_rgba(17,17,17,0.14)]"
            style={{ borderRadius: 4 }}
          >
            <div className="flex items-start gap-2">
              <AnimatedCaretTextarea
                value={instruction}
                onChange={setInstruction}
                onSubmit={() => {
                  if (isBusy) return;
                  void dispatchInstruction(instruction, "text");
                }}
                placeholder={
                  mood === "listening"
                    ? "Listening to your voice…"
                    : "Tell Alpha Vision what to do…"
                }
                disabled={mood === "listening"}
                autoFocus
              />
              <button
                type="button"
                aria-label="Hide instruction input"
                title="Collapse input (Esc)"
                onClick={() => {
                  if (standalone) void syncExpanded(false);
                  else onDismiss?.();
                }}
                className="mt-0.5 shrink-0 p-1 text-[#626262] transition-colors hover:text-[#111111] cursor-pointer"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>

            <div className="mt-2.5 flex items-center justify-between gap-1 border-t border-[#C9C9C7] pt-2">
              <div className="flex items-center gap-0.5">
                <motion.button
                  type="button"
                  {...micMag}
                  whileTap={reduced ? undefined : { scale: 0.94 }}
                  onClick={() => {
                    if (mood === "listening") void stopVoiceAndRun();
                    else void startVoice();
                  }}
                  aria-label={mood === "listening" ? "Stop listening" : "Start voice"}
                  className="inline-flex h-8 items-center gap-1.5 px-2.5 font-mono text-[11px] font-medium transition-colors cursor-pointer focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#3D4FE0]"
                  style={{
                    borderRadius: 2,
                    color:
                      mood === "listening"
                        ? "#FFFFFF"
                        : micDenied
                          ? "#C62828"
                          : "#111111",
                    backgroundColor:
                      mood === "listening" ? "#3D4FE0" : "transparent",
                  }}
                >
                  {micDenied ? <MicOff className="h-3.5 w-3.5" /> : <Mic className="h-3.5 w-3.5" />}
                  <span>{mood === "listening" ? "Listening" : "Mic"}</span>
                </motion.button>
                <button
                  type="button"
                  onClick={handleOpenVision}
                  title="Open Alpha Vision"
                  aria-label="Open Alpha Vision"
                  className="flex h-8 w-8 items-center justify-center text-[#626262] transition-colors hover:bg-[#E8E8E6] hover:text-[#111111] cursor-pointer"
                >
                  <ExternalLink className="h-3.5 w-3.5" />
                </button>
                <button
                  type="button"
                  onClick={handleHideCompanion}
                  title="Hide companion"
                  aria-label="Hide companion"
                  className="flex h-8 w-8 items-center justify-center text-[#626262] transition-colors hover:bg-[#E8E8E6] hover:text-[#111111] cursor-pointer"
                >
                  <EyeOff className="h-3.5 w-3.5" />
                </button>
              </div>

              {isBusy || mood === "listening" ? (
                <motion.button
                  type="button"
                  {...sendMag}
                  whileTap={reduced ? undefined : { scale: 0.94 }}
                  onClick={() => void handleInterrupt()}
                  aria-label="Stop"
                  className="inline-flex h-8 items-center gap-1.5 bg-[#C62828] px-3 font-mono text-[11px] font-medium text-white transition-opacity hover:opacity-90 cursor-pointer focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#111111]"
                  style={{ borderRadius: 2 }}
                >
                  <Square className="h-2.5 w-2.5 fill-current" />
                  <span>Stop</span>
                </motion.button>
              ) : (
                <motion.button
                  type="button"
                  {...sendMag}
                  whileTap={reduced ? undefined : { scale: 0.94 }}
                  disabled={!instruction.trim()}
                  onClick={() => void dispatchInstruction(instruction, "text")}
                  aria-label="Start"
                  className="inline-flex h-8 items-center gap-1.5 bg-[#3D4FE0] px-3 font-mono text-[11px] font-medium text-white transition-opacity hover:bg-[#2E3EC9] disabled:opacity-35 disabled:cursor-not-allowed cursor-pointer focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#111111]"
                  style={{ borderRadius: 2 }}
                >
                  <ArrowUp className="h-3.5 w-3.5" />
                  <span>Start</span>
                </motion.button>
              )}
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
