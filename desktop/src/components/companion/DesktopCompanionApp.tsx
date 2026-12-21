import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { ArrowUp, Mic, MicOff, Square, X } from "lucide-react";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type {
  DaemonSessionEvent,
  ExecutionEvent,
  VoiceEventPayload,
} from "../../lib/types";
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

/**
 * Minimal floating desktop companion surface (`#companion`).
 *
 * Strictly contains ONLY the three primary interaction elements:
 *   1. Floating animated companion (Kip) — click to start/stop voice, drag to move.
 *   2. Minimal single-line state indicator.
 *   3. Compact instruction input with animated caret + [ Mic ] + [ Start / Stop ].
 *
 * Reuses the existing Alpha Code voice engine, active model/provider routing,
 * daemon session, and ExecutionManager (with all 22 desktop/filesystem/terminal tools).
 */
export function DesktopCompanionApp({
  standalone = false,
  defaultModel,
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

  const activeExecIdRef = useRef<string | null>(null);
  const activeDaemonSidRef = useRef<string | null>(null);
  const resetTimerRef = useRef<number | null>(null);
  const dragStartRef = useRef<{ x: number; y: number } | null>(null);
  const draggedRef = useRef(false);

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

  // Clean up timers on unmount
  useEffect(() => {
    return () => {
      if (resetTimerRef.current) window.clearTimeout(resetTimerRef.current);
    };
  }, []);

  // Subscribe to real Alpha Code voice, execution, daemon, computer-use, and cursor events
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
      if (ev.payload.speech_ended && mood === "listening") {
        void stopVoiceAndRun();
      }
    }).then((fn) => unlisteners.push(fn));

    void listen<ExecutionEvent>("alpha://execution-event", (ev) => {
      if (!active || !ev.payload) return;
      if (activeExecIdRef.current && ev.payload.execution_id !== activeExecIdRef.current) {
        return;
      }
      const et = ev.payload.event_type || "";
      if (et === "execution.started" || et === "execution.planning") {
        setMood("thinking");
        setStatusLabel("Thinking…");
      } else if (et === "execution.tool.started") {
        setMood("executing");
        const tool = typeof ev.payload.payload?.tool_name === "string"
          ? ev.payload.payload.tool_name
          : "action";
        setStatusLabel(`Running ${tool.replace(/_/g, " ")}`);
      } else if (et === "execution.completed") {
        activeExecIdRef.current = null;
        setMood("completed");
        setStatusLabel("Done");
        scheduleReturnIdle(2600);
      } else if (
        et === "execution.failed" ||
        et === "execution.timed_out" ||
        et === "execution.budget_exceeded"
      ) {
        activeExecIdRef.current = null;
        setMood("error");
        setStatusLabel("Needs attention");
        scheduleReturnIdle(3600);
      } else if (et === "execution.cancelled") {
        activeExecIdRef.current = null;
        setMood("idle");
        setStatusLabel("Stopped");
        scheduleReturnIdle(1400);
      }
    }).then((fn) => unlisteners.push(fn));

    void listen<DaemonSessionEvent>("alpha://daemon-session-event", (ev) => {
      if (!active || !ev.payload) return;
      if (activeDaemonSidRef.current && ev.payload.session_id !== activeDaemonSidRef.current) {
        return;
      }
      const et = ev.payload.event_type;
      if (et === "turn_started") {
        setMood("thinking");
        setStatusLabel("Thinking…");
      } else if (et === "tool_start" || et === "tool_exec") {
        setMood("executing");
        const name = typeof ev.payload.payload?.name === "string" ? ev.payload.payload.name : "step";
        setStatusLabel(`Working · ${name.replace(/_/g, " ")}`);
      } else if (et === "done" || et === "turn_stopped") {
        activeDaemonSidRef.current = null;
        setMood("completed");
        setStatusLabel("Done");
        scheduleReturnIdle(2600);
      } else if (et === "interrupted") {
        activeDaemonSidRef.current = null;
        setMood("idle");
        setStatusLabel("Stopped");
        scheduleReturnIdle(1400);
      } else if (et === "error") {
        activeDaemonSidRef.current = null;
        setMood("error");
        setStatusLabel("Could not complete");
        scheduleReturnIdle(3600);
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

  // Esc dismisses input while leaving Kip floating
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

  // Execute instruction using Alpha Code's EXISTING model/session/orchestration pipeline.
  const dispatchInstruction = useCallback(
    async (rawText: string) => {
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
        // Prefer the active Alpha Code daemon session so we reuse the EXACT selected chat model.
        const sessions = await alphaIpc.daemonListSessions(false, 20).catch(() => []);
        const attached = sessions.find((s) => s.is_attached) ?? null;
        if (attached) {
          activeDaemonSidRef.current = attached.id;
          await alphaIpc.daemonSendMessage({
            sessionId: attached.id,
            content: prompt,
          });
          setInstruction("");
          return;
        }

        // Otherwise dispatch via ExecutionManager (which includes all 22 desktop/filesystem/terminal tools
        // and uses Alpha Code's configured default provider/model).
        const rec = await alphaIpc.startExecution({
          prompt,
          mode: "assist",
          model: defaultModel || null,
        });
        activeExecIdRef.current = rec.id;
        setInstruction("");
      } catch (err) {
        const msg = String(err);
        setMood("error");
        setStatusLabel(msg.length > 48 ? "Request failed" : msg);
        scheduleReturnIdle(3800);
      }
    },
    [defaultModel, scheduleReturnIdle]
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
      // Route through Alpha Code's existing voice intent classifier first (handles "stop", "open app", etc.)
      const outcome = await alphaIpc.voiceProcessTranscript(transcript, "assist", false).catch(() => null);
      if (outcome?.handled && !outcome.prompt_to_dispatch) {
        setMood("completed");
        setStatusLabel(outcome.message.slice(0, 42) || "Done");
        scheduleReturnIdle(2400);
        return;
      }
      await dispatchInstruction(outcome?.prompt_to_dispatch || transcript);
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

  const handleInterrupt = useCallback(async () => {
    if (resetTimerRef.current) window.clearTimeout(resetTimerRef.current);
    setMicLevel(0);
    if (mood === "listening") {
      await alphaIpc.voiceCancelRecording().catch(() => {});
    }
    await alphaIpc.voiceInterruptAll().catch(() => {});
    await alphaIpc.terminalStopAll().catch(() => {});
    if (activeExecIdRef.current) {
      await alphaIpc.cancelExecution(activeExecIdRef.current).catch(() => {});
      activeExecIdRef.current = null;
    }
    if (activeDaemonSidRef.current) {
      await alphaIpc.daemonCancelSession(activeDaemonSidRef.current).catch(() => {});
      activeDaemonSidRef.current = null;
    }
    setMood("idle");
    setStatusLabel("Stopped");
    scheduleReturnIdle(1400);
  }, [mood, scheduleReturnIdle]);

  // Clicking Kip: if busy/listening -> stop/interrupt; otherwise -> open input & start voice immediately!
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

  // Allow dragging the standalone transparent window by grabbing Kip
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
      {/* 1. Floating Animated Companion (Kip) */}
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

      {/* 2. Minimal Status Line + Real Cursor Target Feedback */}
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
                  backgroundColor: "rgba(245, 245, 243, 0.92)",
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

      {/* 3. Compact Instruction Input (appears smoothly beneath Kip) */}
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
                  void dispatchInstruction(instruction);
                }}
                placeholder={
                  mood === "listening"
                    ? "Listening to your voice…"
                    : "Describe anything you need..."
                }
                disabled={mood === "listening"}
                autoFocus
              />
              <button
                type="button"
                aria-label="Hide instruction input"
                title="Hide input (Esc)"
                onClick={() => {
                  if (standalone) void syncExpanded(false);
                  else onDismiss?.();
                }}
                className="mt-0.5 shrink-0 p-1 text-[#626262] transition-colors hover:text-[#111111] cursor-pointer"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>

            <div className="mt-2.5 flex items-center justify-between border-t border-[#C9C9C7] pt-2">
              {/* [ Mic ] control */}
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
                {micDenied ? (
                  <MicOff className="h-3.5 w-3.5" />
                ) : (
                  <Mic className="h-3.5 w-3.5" />
                )}
                <span>{mood === "listening" ? "Listening" : "Mic"}</span>
              </motion.button>

              {/* [ Start / Stop ] control */}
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
                  onClick={() => void dispatchInstruction(instruction)}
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
