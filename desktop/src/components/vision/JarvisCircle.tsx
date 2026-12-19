import { useRef } from "react";
import { getCurrentWindow, PhysicalPosition } from "@tauri-apps/api/window";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type { JarvisState } from "../../lib/types";
import { cn } from "../../lib/utils";
import { AlphaVisionMark } from "../brand/AlphaMark";

export interface JarvisCircleProps {
  state: JarvisState;
  micLevel?: number; // 0..1 from real cpal RMS
  speaking?: boolean;
  standalone?: boolean;
  size?: "sm" | "lg";
  expanded?: boolean;
  onClick: () => void;
  className?: string;
}

export function jarvisStateLabel(state: JarvisState): string {
  switch (state) {
    case "LISTENING":
      return "Listening";
    case "TRANSCRIBING":
      return "Transcribing";
    case "UNDERSTANDING":
      return "Understanding";
    case "THINKING":
      return "Thinking";
    case "OBSERVING":
      return "Observing";
    case "PLANNING":
      return "Planning";
    case "WAITING_FOR_APPROVAL":
      return "Approval needed";
    case "EXECUTING":
      return "Executing";
    case "VERIFYING":
      return "Verifying";
    case "SPEAKING":
      return "Speaking";
    case "INTERRUPTED":
      return "Interrupted";
    case "COMPLETED":
      return "Done";
    case "ERROR":
      return "Error";
    default:
      return "Ready";
  }
}

/**
 * Persistent floating circular ALPHA assistant.
 * Strictly monochrome Geist identity using the original AlphaVisionMark symbol.
 * Outer ring reacts strictly to actual backend state and live microphone RMS level.
 */
export function JarvisCircle({
  state,
  micLevel = 0,
  speaking = false,
  standalone = false,
  size = "sm",
  expanded = false,
  onClick,
  className,
}: JarvisCircleProps) {
  const dragRef = useRef<{
    pointerId: number;
    startScreenX: number;
    startScreenY: number;
    startWinX: number;
    startWinY: number;
    moved: boolean;
  } | null>(null);
  const suppressClickRef = useRef(false);

  const isBusy =
    state === "TRANSCRIBING" ||
    state === "UNDERSTANDING" ||
    state === "THINKING" ||
    state === "PLANNING" ||
    state === "EXECUTING" ||
    state === "VERIFYING";
  const isListening = state === "LISTENING";
  const isSpeaking = state === "SPEAKING" || speaking;
  const isObserving = state === "OBSERVING";
  const isApproval = state === "WAITING_FOR_APPROVAL";
  const isError = state === "ERROR";

  const clampedMic = Math.max(0, Math.min(1, micLevel));
  const ringScale = isListening ? 1 + clampedMic * 0.24 : isSpeaking ? 1.08 : 1;
  const dimPx = size === "lg" ? 96 : 60;
  const iconPx = size === "lg" ? 30 : 21;

  const handlePointerDown = async (e: React.PointerEvent<HTMLButtonElement>) => {
    if (e.button !== 0 || !standalone || !isTauriRuntime()) return;
    const win = getCurrentWindow();
    const pos = await win.outerPosition().catch(() => null);
    if (!pos) return;
    dragRef.current = {
      pointerId: e.pointerId,
      startScreenX: e.screenX,
      startScreenY: e.screenY,
      startWinX: pos.x,
      startWinY: pos.y,
      moved: false,
    };
    e.currentTarget.setPointerCapture(e.pointerId);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLButtonElement>) => {
    const d = dragRef.current;
    if (!d || !standalone || !isTauriRuntime() || d.pointerId !== e.pointerId) return;
    const dx = e.screenX - d.startScreenX;
    const dy = e.screenY - d.startScreenY;
    if (!d.moved && Math.hypot(dx, dy) < 6) return;
    d.moved = true;
    const win = getCurrentWindow();
    void win.setPosition(new PhysicalPosition(Math.round(d.startWinX + dx), Math.round(d.startWinY + dy)));
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLButtonElement>) => {
    const d = dragRef.current;
    if (standalone && isTauriRuntime() && d && d.pointerId === e.pointerId) {
      e.currentTarget.releasePointerCapture(e.pointerId);
      dragRef.current = null;
      if (d.moved) {
        suppressClickRef.current = true;
        const dx = e.screenX - d.startScreenX;
        const dy = e.screenY - d.startScreenY;
        void alphaIpc.setCommandBarPosition(Math.round(d.startWinX + dx), Math.round(d.startWinY + dy));
      }
      return;
    }
    dragRef.current = null;
  };

  return (
    <div
      className={cn(
        "relative inline-flex items-center justify-center select-none",
        size === "lg" ? "h-[132px] w-[132px]" : "h-[80px] w-[80px]",
        className
      )}
    >
      {/* State-driven outer ring */}
      <span
        aria-hidden="true"
        style={{
          transform: `scale(${ringScale})`,
          transition: isListening ? "transform 70ms linear" : "transform 220ms cubic-bezier(0.22, 1, 0.36, 1)",
        }}
        className={cn(
          "pointer-events-none absolute rounded-full border",
          size === "lg" ? "h-[114px] w-[114px]" : "h-[72px] w-[72px]",
          isError
            ? "border-[var(--danger)]"
            : isApproval
              ? "border-2 border-dashed border-[var(--text-primary)] alpha-jarvis-spin"
              : isBusy || isObserving
                ? "border-[var(--text-tertiary)] border-t-[var(--text-primary)] alpha-jarvis-spin"
                : isSpeaking
                  ? "border-[var(--text-primary)] alpha-jarvis-breathe"
                  : isListening
                    ? "border-[var(--text-primary)]"
                    : "border-[var(--border-strong)] opacity-60"
        )}
      />

      {/* Secondary faint ring for waiting approval or active observing */}
      {(isApproval || isListening || isObserving) && (
        <span
          aria-hidden="true"
          className={cn(
            "pointer-events-none absolute rounded-full border",
            size === "lg" ? "h-[126px] w-[126px]" : "h-[80px] w-[80px]",
            isApproval ? "border-[var(--text-secondary)] opacity-60" : "border-[var(--border)] opacity-45"
          )}
        />
      )}

      {/* Main monochrome circular button */}
      <button
        type="button"
        onPointerDown={(e) => void handlePointerDown(e)}
        onPointerMove={handlePointerMove}
        onPointerUp={handlePointerUp}
        onClick={() => {
          if (suppressClickRef.current) {
            suppressClickRef.current = false;
            return;
          }
          onClick();
        }}
        aria-label={`ALPHA assistant — ${jarvisStateLabel(state)}. ${expanded ? "Minimize" : "Open"}`}
        aria-expanded={expanded}
        title={`ALPHA · ${jarvisStateLabel(state)} (Ctrl+Shift+Space)`}
        style={{
          width: `${dimPx}px`,
          height: `${dimPx}px`,
          boxShadow: "0 12px 32px rgba(0,0,0,0.42)",
        }}
        className={cn(
          "relative z-10 flex items-center justify-center rounded-full border transition-transform duration-100 cursor-pointer focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[var(--text-primary)]",
          isError
            ? "border-[var(--danger)] bg-[var(--bg-composer)] text-[var(--danger)]"
            : isListening || isSpeaking
              ? "border-[var(--text-primary)] bg-[var(--text-primary)] text-[var(--bg-app)]"
              : isApproval
                ? "border-2 border-[var(--text-primary)] bg-[var(--bg-composer)] text-[var(--text-primary)]"
                : "border-[var(--border-strong)] bg-[var(--bg-composer)] text-[var(--text-primary)] hover:border-[var(--text-primary)]"
        )}
      >
        {isListening ? (
          <span className="flex items-center gap-[3px]" aria-hidden="true">
            {[0.45, 0.85, 1.0, 0.78, 0.42].map((scale, i) => (
              <span
                key={i}
                style={{
                  height: `${Math.max(5, Math.round((0.28 + clampedMic * 0.72) * (size === "lg" ? 30 : 20) * scale))}px`,
                  transition: "height 70ms linear",
                }}
                className={cn(
                  "rounded-full bg-current",
                  size === "lg" ? "w-[3px]" : "w-[2.5px]"
                )}
              />
            ))}
          </span>
        ) : (
          <AlphaVisionMark size={iconPx} />
        )}
      </button>

      {/* Tiny corner state dot (only when non-idle) */}
      {state !== "IDLE" && (
        <span
          aria-hidden="true"
          className={cn(
            "pointer-events-none absolute z-20 h-2.5 w-2.5 rounded-full border-2 border-[var(--bg-composer)]",
            size === "lg" ? "bottom-[18px] right-[18px]" : "bottom-[10px] right-[10px]",
            isError
              ? "bg-[var(--danger)]"
              : state === "COMPLETED"
                ? "bg-[var(--success)]"
                : "bg-[var(--text-primary)]"
          )}
        />
      )}
    </div>
  );
}
