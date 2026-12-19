import { useEffect, useId, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { useReducedMotion } from "framer-motion";
import { HugeiconsIcon } from "@hugeicons/react";
import { Archive02Icon, Tick02Icon, Undo02Icon } from "@hugeicons/core-free-icons";
import "./FuseButton.css";

export interface FuseButtonProps {
  label?: string;
  undoLabel?: string;
  doneLabel?: string;
  icon?: ReactNode;
  color?: string;
  background?: string;
  fuseColor?: string;
  size?: "sm" | "md" | "lg";
  radius?: number;
  undoWindow?: number;
  fuse?: "timer" | "outline" | "bottom" | "top";
  fuseThickness?: number;
  crossfadeMs?: number;
  commitOn?: "press" | "fuseEnd";
  pauseOnHover?: boolean;
  settle?: "reset" | "stay";
  disabled?: boolean;
  onCommit?: (reason: "press" | "fuseEnd") => void;
  onUndo?: () => void;
  onFuseEnd?: () => void;
  onPhaseChange?: (phase: "idle" | "armed" | "settled") => void;
  className?: string;
  type?: "button" | "submit" | "reset";
}

const LINE = [{ transform: "scaleX(1)" }, { transform: "scaleX(0)" }];
const OUTLINE = [{ strokeDashoffset: 0 }, { strokeDashoffset: -1 }];
const SIZES = {
  sm: { height: 32, font: 12, icon: 13, px: 11 },
  md: { height: 38, font: 13, icon: 14, px: 15 },
  lg: { height: 44, font: 14, icon: 16, px: 18 },
};

export default function FuseButton({
  label = "Archive",
  undoLabel = "Undo",
  doneLabel = "Archived",
  icon,
  color = "var(--text-primary)",
  background = "var(--bg-elevated)",
  fuseColor = "var(--accent)",
  size = "sm",
  radius = 8,
  undoWindow = 4000,
  fuse = "timer",
  fuseThickness = 1.5,
  crossfadeMs = 180,
  commitOn = "press",
  pauseOnHover = true,
  settle = "reset",
  disabled = false,
  onCommit,
  onUndo,
  onFuseEnd,
  onPhaseChange,
  className = "",
  type = "button",
}: FuseButtonProps) {
  const reduce = useReducedMotion();
  const [phase, setPhase] = useState<"idle" | "armed" | "settled">("idle");
  const [instant, setInstant] = useState(false);
  const rootRef = useRef<HTMLSpanElement | null>(null);
  const idleRef = useRef<HTMLButtonElement | null>(null);
  const undoRef = useRef<HTMLButtonElement | null>(null);
  const lineRef = useRef<HTMLElement | null>(null);
  const timerRef = useRef<SVGCircleElement | null>(null);
  const rimRef = useRef<SVGRectElement | null>(null);
  const anim = useRef<Animation | null>(null);
  const fallbackTimer = useRef<number | undefined>(undefined);
  const startedAtRef = useRef<number>(0);
  const committedRef = useRef(false);
  const pause = useRef({ hover: false, hidden: false, canHoverPause: false });
  const lastInput = useRef<"pointer" | "keyboard">("pointer");
  const windowRef = useRef(undoWindow);
  const [seconds, setSeconds] = useState(Math.ceil(undoWindow / 1000));
  const latest = useRef({ onCommit, onUndo, onFuseEnd, onPhaseChange, commitOn, settle });
  latest.current = { onCommit, onUndo, onFuseEnd, onPhaseChange, commitOn, settle };
  const statusId = useId();
  const preset = SIZES[size] || SIZES.md;

  const go = (next: "idle" | "armed" | "settled") => {
    setInstant(lastInput.current === "keyboard");
    setPhase(next);
    latest.current.onPhaseChange?.(next);
  };

  const syncPlayState = () => {
    const a = anim.current;
    if (!a) return;
    if (pause.current.hover || pause.current.hidden) {
      if (a.playState === "running") a.pause();
    } else if (a.playState === "paused") {
      a.play();
    }
  };

  const completeFuse = () => {
    if (committedRef.current) return;
    const l = latest.current;
    l.onFuseEnd?.();
    if (l.commitOn === "fuseEnd") {
      committedRef.current = true;
      l.onCommit?.("fuseEnd");
    }
    lastInput.current = reduce ? "keyboard" : "pointer";
    go(l.settle === "stay" ? "settled" : "idle");
  };

  const light = (from = 0) => {
    window.clearTimeout(fallbackTimer.current);
    anim.current?.cancel();
    startedAtRef.current = performance.now() - from;
    if (reduce) {
      fallbackTimer.current = window.setTimeout(
        completeFuse,
        Math.max(0, windowRef.current - from)
      );
      return;
    }
    const el = fuse === "timer" ? timerRef.current : fuse === "outline" ? rimRef.current : lineRef.current;
    if (!el) return;
    const a = el.animate(fuse === "outline" || fuse === "timer" ? OUTLINE : LINE, {
      duration: windowRef.current,
      easing: "linear",
      fill: "forwards",
    });
    if (from) a.currentTime = from;
    a.onfinish = () => {
      if (anim.current !== a) return;
      completeFuse();
    };
    anim.current = a;
    syncPlayState();
  };

  const arm = () => {
    if (disabled || phase !== "idle") return;
    committedRef.current = false;
    windowRef.current = undoWindow;
    setSeconds(Math.ceil(undoWindow / 1000));
    pause.current.canHoverPause = false;
    pause.current.hover = false;
    light();
    if (commitOn === "press") {
      committedRef.current = true;
      onCommit?.("press");
    }
    go("armed");
  };

  const undo = () => {
    if (phase !== "armed") return;
    window.clearTimeout(fallbackTimer.current);
    const a = anim.current;
    if (a) {
      a.onfinish = null;
      a.pause();
    }
    onUndo?.();
    go("idle");
  };

  useEffect(() => {
    if (phase !== "armed" || fuse !== "timer") return;
    const interval = window.setInterval(() => {
      const elapsed = reduce
        ? performance.now() - startedAtRef.current
        : Number(anim.current?.currentTime ?? 0);
      setSeconds(Math.max(1, Math.ceil((windowRef.current - elapsed) / 1000)));
    }, 100);
    return () => window.clearInterval(interval);
  }, [phase, fuse, reduce]);

  useEffect(() => {
    const inside = rootRef.current?.contains(document.activeElement);
    if (phase === "armed") undoRef.current?.focus({ preventScroll: true });
    else if (inside) (phase === "idle" ? idleRef.current : rootRef.current)?.focus({ preventScroll: true });
  }, [phase]);

  useEffect(() => {
    const onVisibility = () => {
      pause.current.hidden = document.hidden;
      syncPlayState();
    };
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      document.removeEventListener("visibilitychange", onVisibility);
      window.clearTimeout(fallbackTimer.current);
      anim.current?.cancel();
    };
  }, []);

  useEffect(() => {
    if (pauseOnHover) return;
    pause.current.hover = false;
    syncPlayState();
  }, [pauseOnHover]);

  const actionIcon = icon ?? <HugeiconsIcon icon={Archive02Icon} size={preset.icon} strokeWidth={1.8} />;

  return (
    <span
      ref={rootRef}
      tabIndex={-1}
      className={`fuse-button${className ? ` ${className}` : ""}`}
      data-phase={phase}
      data-fuse={fuse}
      data-instant={instant ? "" : undefined}
      aria-disabled={phase === "settled" || undefined}
      style={
        {
          "--fb-ink": color,
          "--fb-bg": background,
          "--fb-fuse": fuseColor,
          "--fb-fuse-h": `${fuseThickness}px`,
          "--fb-radius": `${radius}px`,
          "--fb-fade": `${crossfadeMs}ms`,
          "--fb-h": `${preset.height}px`,
          "--fb-fs": `${preset.font}px`,
          "--fb-icon": `${preset.icon}px`,
          "--fb-px": `${preset.px}px`,
        } as CSSProperties
      }
      onPointerDown={(e) => {
        lastInput.current = "pointer";
        const pressable = phase === "armed" || (phase === "idle" && !disabled);
        if (e.button === 0 && pressable && rootRef.current) rootRef.current.dataset.pressed = "";
      }}
      onPointerUp={() => {
        if (rootRef.current) delete rootRef.current.dataset.pressed;
      }}
      onPointerCancel={() => {
        if (rootRef.current) delete rootRef.current.dataset.pressed;
      }}
      onPointerEnter={(e) => {
        if (pauseOnHover && e.pointerType === "mouse" && pause.current.canHoverPause) {
          pause.current.hover = true;
          syncPlayState();
        }
      }}
      onPointerLeave={(e) => {
        if (rootRef.current) delete rootRef.current.dataset.pressed;
        if (e.pointerType !== "mouse") return;
        pause.current.canHoverPause = true;
        pause.current.hover = false;
        syncPlayState();
      }}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") lastInput.current = "keyboard";
        if (e.key === "Escape" && phase === "armed") {
          e.preventDefault();
          lastInput.current = "keyboard";
          undo();
        }
      }}
    >
      <button
        ref={idleRef}
        type={type}
        className="fuse-button__face fuse-button__idle"
        disabled={disabled}
        inert={phase !== "idle" || undefined}
        onClick={arm}
      >
        <span className="fuse-button__icon" aria-hidden="true">
          {actionIcon}
        </span>
        {label}
      </button>
      <button
        ref={undoRef}
        type="button"
        className="fuse-button__face fuse-button__undo"
        aria-describedby={statusId}
        aria-keyshortcuts="Escape"
        inert={phase !== "armed" || undefined}
        onClick={undo}
      >
        {fuse === "timer" ? (
          <span aria-hidden="true" className="fuse-button__timer">
            <svg className="fuse-button__dial" viewBox="0 0 24 24" fill="none" strokeWidth={fuseThickness}>
              <circle cx="12" cy="12" r="10" stroke="currentColor" opacity=".2" />
              <circle
                ref={timerRef}
                cx="12"
                cy="12"
                r="10"
                pathLength="1"
                stroke="var(--fb-fuse)"
                strokeLinecap="round"
                strokeDasharray="1"
              />
            </svg>
            <span key={seconds} className="fuse-button__seconds">
              {seconds}
            </span>
          </span>
        ) : (
          <span className="fuse-button__icon fuse-button__icon--undo" aria-hidden="true">
            <HugeiconsIcon icon={Undo02Icon} size={preset.icon} strokeWidth={2} />
          </span>
        )}
        {undoLabel}
        {(fuse === "top" || fuse === "bottom") && (
          <i ref={lineRef} className="fuse-button__fuse" aria-hidden="true" />
        )}
      </button>
      <span className="fuse-button__face fuse-button__settled" inert={phase !== "settled" || undefined}>
        <span className="fuse-button__icon" aria-hidden="true">
          <HugeiconsIcon icon={Tick02Icon} size={preset.icon} strokeWidth={2.2} />
        </span>
        {doneLabel}
      </span>
      {fuse === "outline" && (
        <svg className="fuse-button__rim" aria-hidden="true">
          <rect ref={rimRef} pathLength="1" />
        </svg>
      )}
      <span className="fuse-button__status" id={statusId} role="status" aria-live="polite">
        {phase === "idle"
          ? ""
          : phase === "armed"
            ? `Press Escape to undo within ${windowRef.current / 1000} seconds.`
            : doneLabel}
      </span>
    </span>
  );
}
