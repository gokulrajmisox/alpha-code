import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { motion, useMotionValue, useReducedMotion, useSpring } from "framer-motion";

/**
 * Lightweight magnetic attraction for interactive companion controls.
 * Never alters or replaces the real OS cursor.
 */
export function useMagnetic(strength = 0.2) {
  const reduced = useReducedMotion();
  const x = useMotionValue(0);
  const y = useMotionValue(0);
  const sx = useSpring(x, { stiffness: 360, damping: 24, mass: 0.3 });
  const sy = useSpring(y, { stiffness: 360, damping: 24, mass: 0.3 });

  const onPointerMove = useCallback(
    (e: React.PointerEvent<HTMLElement>) => {
      if (reduced) return;
      const rect = e.currentTarget.getBoundingClientRect();
      const dx = e.clientX - (rect.left + rect.width / 2);
      const dy = e.clientY - (rect.top + rect.height / 2);
      x.set(dx * strength);
      y.set(dy * strength);
    },
    [reduced, strength, x, y]
  );

  const onPointerLeave = useCallback(() => {
    x.set(0);
    y.set(0);
  }, [x, y]);

  return { style: { x: sx, y: sy }, onPointerMove, onPointerLeave };
}

interface AnimatedCaretTextareaProps {
  value: string;
  onChange: (next: string) => void;
  onSubmit: () => void;
  placeholder?: string;
  disabled?: boolean;
  autoFocus?: boolean;
}

/**
 * Multiline instruction textarea with a smooth interpolated cobalt caret overlay.
 * Native OS cursor, IME composition, selection, and keyboard shortcuts stay 100% intact.
 */
export function AnimatedCaretTextarea({
  value,
  onChange,
  onSubmit,
  placeholder = "Describe anything you need...",
  disabled = false,
  autoFocus = false,
}: AnimatedCaretTextareaProps) {
  const reduced = useReducedMotion();
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const mirrorRef = useRef<HTMLDivElement | null>(null);
  const markerRef = useRef<HTMLSpanElement | null>(null);
  const [focused, setFocused] = useState(false);
  const [caretPos, setCaretPos] = useState({ left: 0, top: 2, active: false });
  const [selectionIndex, setSelectionIndex] = useState(0);

  const rawLeft = useMotionValue(0);
  const rawTop = useMotionValue(2);
  const smoothLeft = useSpring(rawLeft, { stiffness: 520, damping: 38, mass: 0.25 });
  const smoothTop = useSpring(rawTop, { stiffness: 520, damping: 38, mass: 0.25 });

  // Auto-grow smoothly up to 108px
  useLayoutEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(108, Math.max(40, el.scrollHeight))}px`;
  }, [value]);

  const measureCaret = useCallback(() => {
    const ta = textareaRef.current;
    const mirror = mirrorRef.current;
    const marker = markerRef.current;
    if (!ta || !mirror || !marker) return;
    const idx = ta.selectionEnd ?? value.length;
    setSelectionIndex(idx);
    const left = marker.offsetLeft;
    const top = marker.offsetTop - ta.scrollTop;
    setCaretPos({ left, top, active: true });
    rawLeft.set(left);
    rawTop.set(top);
  }, [rawLeft, rawTop, value.length]);

  useLayoutEffect(() => {
    if (focused) measureCaret();
  }, [focused, value, selectionIndex, measureCaret]);

  useEffect(() => {
    if (autoFocus) {
      const id = window.setTimeout(() => textareaRef.current?.focus(), 60);
      return () => window.clearTimeout(id);
    }
  }, [autoFocus]);

  const beforeCaret = value.slice(0, Math.min(selectionIndex, value.length));
  const afterCaret = value.slice(Math.min(selectionIndex, value.length));

  return (
    <div className="relative w-full">
      {/* Hidden mirror measuring exact caret offset without mutating layout */}
      <div
        ref={mirrorRef}
        aria-hidden="true"
        className="pointer-events-none invisible absolute inset-0 overflow-hidden whitespace-pre-wrap break-words font-sans text-[13px] leading-[1.48]"
      >
        <span>{beforeCaret}</span>
        <span ref={markerRef} className="inline-block h-[16px] w-[1px] align-text-bottom" />
        <span>{afterCaret || " "}</span>
      </div>

      <textarea
        ref={textareaRef}
        rows={1}
        value={value}
        disabled={disabled}
        placeholder={placeholder}
        onChange={(e) => {
          onChange(e.target.value);
          setSelectionIndex(e.target.selectionEnd ?? e.target.value.length);
        }}
        onSelect={measureCaret}
        onKeyUp={measureCaret}
        onClick={measureCaret}
        onScroll={measureCaret}
        onFocus={() => {
          setFocused(true);
          window.requestAnimationFrame(measureCaret);
        }}
        onBlur={() => setFocused(false)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey) {
            e.preventDefault();
            onSubmit();
          }
        }}
        className="relative z-10 block min-h-[40px] max-h-[108px] w-full resize-none bg-transparent font-sans text-[13px] leading-[1.48] text-[#111111] placeholder:text-[#626262] focus:outline-none caret-transparent"
        style={reduced ? { caretColor: "#3D4FE0" } : undefined}
      />

      {/* Premium interpolated animated caret */}
      {focused && caretPos.active && !reduced && (
        <motion.span
          aria-hidden="true"
          className="pointer-events-none absolute top-0 left-0 z-20 h-[17px] w-[2px] rounded-full bg-[#3D4FE0]"
          style={{ x: smoothLeft, y: smoothTop }}
          animate={{ opacity: [1, 1, 0.15, 1] }}
          transition={{ duration: 1.05, repeat: Infinity, times: [0, 0.5, 0.55, 1] }}
        />
      )}
    </div>
  );
}

export interface CursorActionPing {
  id: number;
  kind: "click" | "type" | "keypress" | "launch" | "focus";
  label?: string;
  x?: number;
  y?: number;
}

/**
 * Subtle target-reticle indicator rendered inside the companion surface whenever
 * the desktop agent performs a real OS mouse/keyboard/window action.
 */
export function DesktopTargetBadge({ ping }: { ping: CursorActionPing | null }) {
  const reduced = useReducedMotion();
  if (!ping) return null;
  const text =
    ping.kind === "click" && typeof ping.x === "number" && typeof ping.y === "number"
      ? `Target ${ping.x}, ${ping.y}`
      : ping.label || ping.kind;

  return (
    <motion.div
      key={ping.id}
      initial={reduced ? false : { opacity: 0, y: 4, scale: 0.94 }}
      animate={{ opacity: 1, y: 0, scale: 1 }}
      exit={{ opacity: 0, y: -3 }}
      transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
      className="flex items-center gap-1.5 font-mono text-[10px] tracking-[0.02em] text-[#626262]"
    >
      <motion.span
        className="inline-block h-2 w-2 rounded-full border border-[#3D4FE0] bg-[#3D4FE0]/25"
        animate={reduced ? {} : { scale: [1, 1.55, 1], opacity: [1, 0.45, 1] }}
        transition={{ duration: 0.55 }}
      />
      <span className="max-w-[200px] truncate">{text}</span>
    </motion.div>
  );
}
