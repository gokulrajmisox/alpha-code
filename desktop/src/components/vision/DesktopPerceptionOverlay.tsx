import { useEffect, useRef } from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { Captions, Mic, MicOff, Square, Volume2, VolumeX } from "lucide-react";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import { KipCharacter, type CompanionMood } from "../companion/KipCharacter";
import { AlphaAgentCursor, type AgentCursorTarget } from "./AlphaAgentCursor";
import { LiveCaptionStream } from "./LiveCaptionStream";

export interface PerceptionElementBox {
  id: string;
  label: string;
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface LiveCaptionLine {
  id: string;
  speaker: "user" | "agent";
  text: string;
  isFinal: boolean;
}

interface DesktopPerceptionOverlayProps {
  active: boolean;
  stateLabel: string;
  objective: string;
  caption: string;
  mood: CompanionMood;
  cursor: AgentCursorTarget;
  elements?: PerceptionElementBox[];
  muted?: boolean;
  onToggleMute?: () => void;
  onStopSession?: () => void;
  micActive?: boolean;
  micLevel?: number;
  micError?: string | null;
  onToggleMic?: () => void;
  captionsVisible?: boolean;
  onToggleCaptions?: () => void;
  liveCaptions?: LiveCaptionLine[];
}

function MicLevelBars({ level }: { level: number }) {
  const clamped = Math.max(0.15, Math.min(1, level));
  const heights = [
    Math.round(4 + clamped * 8),
    Math.round(6 + clamped * 10),
    Math.round(4 + clamped * 7),
  ];
  return (
    <span className="flex h-3 items-center gap-[1.5px]" aria-hidden="true">
      {heights.map((h, i) => (
        <span
          key={i}
          className="w-[2px] rounded-full bg-[#93C5FD] transition-[height] duration-75"
          style={{ height: `${h}px` }}
        />
      ))}
    </span>
  );
}

export function DesktopPerceptionOverlay({
  active,
  stateLabel,
  objective,
  caption,
  mood,
  cursor,
  elements = [],
  muted = false,
  onToggleMute,
  onStopSession,
  micActive = false,
  micLevel = 0,
  micError = null,
  onToggleMic,
  captionsVisible = true,
  onToggleCaptions,
  liveCaptions = [],
}: DesktopPerceptionOverlayProps) {
  const reduced = useReducedMotion();
  const pillRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    const syncRect = () => {
      const el = pillRef.current;
      if (!active || !el) {
        void alphaIpc.vision2SetHudPillRect(0, 0, 0, 0).catch(() => {});
        return;
      }
      const r = el.getBoundingClientRect();
      void alphaIpc.vision2SetHudPillRect(r.left, r.top, r.width, r.height).catch(() => {});
    };
    syncRect();
    const raf = window.requestAnimationFrame(syncRect);
    const el = pillRef.current;
    let ro: ResizeObserver | null = null;
    if (el && typeof ResizeObserver !== "undefined") {
      ro = new ResizeObserver(syncRect);
      ro.observe(el);
    }
    window.addEventListener("resize", syncRect);
    return () => {
      window.cancelAnimationFrame(raf);
      ro?.disconnect();
      window.removeEventListener("resize", syncRect);
    };
  }, [active, stateLabel, objective, muted, micActive, captionsVisible]);

  return (
    <div
      className="pointer-events-none fixed inset-0 overflow-hidden bg-transparent select-none"
      aria-live="polite"
    >
      <AnimatePresence>
        {active && (
          <motion.div
            initial={reduced ? false : { opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={reduced ? undefined : { opacity: 0 }}
            transition={{ duration: 0.28, ease: [0.22, 1, 0.36, 1] }}
            className="absolute inset-0"
            style={{
              background:
                "radial-gradient(circle at 50% 50%, rgba(37,99,235,0.02) 0%, rgba(59,130,246,0.08) 78%, rgba(37,99,235,0.16) 100%)",
              boxShadow:
                "inset 0 0 0 2px rgba(59,130,246,0.62), inset 0 0 44px rgba(59,130,246,0.22), inset 0 0 90px rgba(37,99,235,0.10)",
            }}
          >
            <span className="absolute left-3 top-3 h-6 w-6 rounded-tl-md border-l-2 border-t-2 border-[#60A5FA]" />
            <span className="absolute right-3 top-3 h-6 w-6 rounded-tr-md border-r-2 border-t-2 border-[#60A5FA]" />
            <span className="absolute bottom-3 left-3 h-6 w-6 rounded-bl-md border-b-2 border-l-2 border-[#60A5FA]" />
            <span className="absolute bottom-3 right-3 h-6 w-6 rounded-br-md border-b-2 border-r-2 border-[#60A5FA]" />

            <div
              ref={pillRef}
              className="pointer-events-auto absolute left-1/2 top-4 flex -translate-x-1/2 items-center gap-1.5 rounded-full border border-[#60A5FA]/45 bg-[#0F172A]/86 px-3.5 py-1.5 text-[11.5px] font-medium text-white shadow-[0_8px_28px_rgba(37,99,235,0.28)]"
            >
              <span
                className="h-2 w-2 shrink-0 rounded-full"
                style={{
                  backgroundColor:
                    mood === "error"
                      ? "#EF4444"
                      : mood === "completed"
                        ? "#22C55E"
                        : "#60A5FA",
                }}
              />
              <span className="whitespace-nowrap tracking-[0.02em]">
                Alpha Vision is in control · {stateLabel}
              </span>
              {objective && (
                <span className="max-w-[200px] truncate text-white/70">{objective}</span>
              )}

              {onToggleMic && (
                <button
                  type="button"
                  onClick={onToggleMic}
                  title={
                    micError
                      ? `Microphone error: ${micError}`
                      : micActive
                        ? "Stop live microphone"
                        : "Start live microphone"
                  }
                  aria-label={micActive ? "Stop microphone" : "Start microphone"}
                  aria-pressed={micActive}
                  className={`relative ml-1 inline-flex h-6 items-center gap-1 rounded-full px-2 transition-colors cursor-pointer ${
                    micError
                      ? "bg-[#EF4444]/25 text-[#FCA5A5] hover:bg-[#EF4444]/35"
                      : micActive
                        ? "bg-[#3B82F6]/30 text-white ring-2 ring-[#60A5FA]/60 hover:bg-[#3B82F6]/45"
                        : "bg-white/10 text-white/85 hover:bg-white/20"
                  }`}
                >
                  {micError ? (
                    <MicOff className="h-3 w-3" />
                  ) : (
                    <Mic className="h-3 w-3" />
                  )}
                  {micActive && !micError && <MicLevelBars level={micLevel} />}
                </button>
              )}

              {onToggleCaptions && (
                <button
                  type="button"
                  onClick={onToggleCaptions}
                  title={captionsVisible ? "Hide live captions" : "Show live captions"}
                  aria-label={captionsVisible ? "Hide live captions" : "Show live captions"}
                  aria-pressed={captionsVisible}
                  className={`flex h-6 w-6 items-center justify-center rounded-full transition-colors cursor-pointer ${
                    captionsVisible
                      ? "bg-[#3B82F6]/30 text-[#93C5FD] hover:bg-[#3B82F6]/45"
                      : "bg-white/10 text-white/60 hover:bg-white/20 hover:text-white"
                  }`}
                >
                  <Captions className="h-3.5 w-3.5" />
                </button>
              )}

              {onToggleMute && (
                <button
                  type="button"
                  onClick={onToggleMute}
                  title={muted ? "Unmute voice narration" : "Mute voice narration"}
                  aria-label={muted ? "Unmute voice narration" : "Mute voice narration"}
                  className="flex h-6 w-6 items-center justify-center rounded-full bg-white/10 text-white/85 transition-colors hover:bg-white/20 cursor-pointer"
                >
                  {muted ? <VolumeX className="h-3 w-3" /> : <Volume2 className="h-3 w-3" />}
                </button>
              )}

              {onStopSession && (
                <button
                  type="button"
                  onClick={onStopSession}
                  title="Stop & close Alpha Vision session (or press Esc twice)"
                  aria-label="Stop session"
                  className="inline-flex h-6 items-center gap-1 rounded-full bg-[#EF4444]/90 px-2.5 text-[10.5px] font-semibold text-white transition-colors hover:bg-[#DC2626] cursor-pointer"
                >
                  <Square className="h-2.5 w-2.5 fill-current" />
                  <span>Stop</span>
                </button>
              )}
            </div>
          </motion.div>
        )}
      </AnimatePresence>

      {elements.map((el) => (
        <div
          key={el.id}
          className="absolute rounded-md border border-[#3B82F6]/75 bg-[#3B82F6]/10"
          style={{
            left: el.x,
            top: el.y,
            width: Math.max(12, el.width),
            height: Math.max(12, el.height),
          }}
        >
          {el.label && (
            <span className="absolute -top-4 left-0 max-w-[160px] truncate rounded-md bg-[#2563EB]/92 px-1.5 py-px text-[9.5px] font-medium text-white">
              {el.label}
            </span>
          )}
        </div>
      ))}

      <AlphaAgentCursor target={cursor} />

      {captionsVisible && liveCaptions.length > 0 && (
        <div
          role="status"
          aria-live="polite"
          className="pointer-events-none fixed bottom-12 left-1/2 z-[90] w-[min(640px,84vw)] -translate-x-1/2 rounded-2xl border border-[#60A5FA]/40 bg-[#0F172A]/82 px-4 py-2.5 text-white shadow-[0_12px_32px_rgba(37,99,235,0.22)] backdrop-blur-md"
        >
          <div className="space-y-1">
            {liveCaptions.slice(-2).map((line) => (
              <div key={line.id} className="flex items-baseline gap-2 text-[13px] leading-[1.45]">
                <span
                  className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-semibold tracking-[0.03em] ${
                    line.speaker === "user"
                      ? "bg-[#3B82F6]/30 text-[#BFDBFE]"
                      : "bg-white/15 text-white/90"
                  }`}
                >
                  {line.speaker === "user" ? "You" : "Alpha Vision"}
                </span>
                <span
                  className={`min-w-0 flex-1 break-words transition-colors duration-75 ${
                    line.isFinal ? "text-white font-normal" : "italic text-white/75"
                  }`}
                >
                  {line.text}
                  {!line.isFinal && (
                    <span
                      aria-hidden="true"
                      className="ml-1.5 inline-block h-1.5 w-1.5 animate-pulse rounded-full bg-[#60A5FA] align-middle"
                    />
                  )}
                </span>
              </div>
            ))}
          </div>
        </div>
      )}

      <AnimatePresence>
        {(active || caption) && (
          <motion.div
            initial={reduced ? false : { opacity: 0, y: 12 }}
            animate={{ opacity: 1, y: 0 }}
            exit={reduced ? undefined : { opacity: 0, y: 12 }}
            transition={{ duration: 0.2 }}
            className="fixed bottom-6 right-6 flex items-end gap-2.5"
          >
            <div className="flex flex-col items-end gap-1.5">
              {(mood === "thinking" ||
                mood === "executing" ||
                mood === "listening" ||
                mood === "speaking") && (
                <div className="inline-flex items-center gap-1.5 rounded-full border border-[#60A5FA]/40 bg-[#0F172A]/88 px-2.5 py-1 text-[11px] font-medium text-white shadow-md">
                  <span className="flex items-center gap-0.5" aria-hidden="true">
                    {[0, 1, 2].map((i) => (
                      <motion.span
                        key={i}
                        className="h-1 w-1 rounded-full bg-[#60A5FA]"
                        animate={reduced ? undefined : { y: [0, -2.5, 0], opacity: [0.4, 1, 0.4] }}
                        transition={{
                          duration: 0.7,
                          repeat: Infinity,
                          delay: i * 0.14,
                          ease: "easeInOut",
                        }}
                      />
                    ))}
                  </span>
                  <span>
                    {mood === "listening"
                      ? "Listening…"
                      : mood === "speaking"
                        ? "Speaking…"
                        : mood === "executing"
                          ? "Processing…"
                          : "Thinking…"}
                  </span>
                </div>
              )}
              <LiveCaptionStream
                text={caption}
                speaking={mood === "speaking"}
                active={
                  mood === "listening" ||
                  mood === "thinking" ||
                  mood === "executing" ||
                  mood === "moving"
                }
                isError={mood === "error"}
                compact
              />
            </div>
            <KipCharacter mood={mood} micLevel={micLevel} size={52} />
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
