import { useEffect, useState } from "react";
import { AnimatePresence, motion, useReducedMotion, useSpring } from "framer-motion";

export type AgentCursorState =
  | "idle"
  | "thinking"
  | "moving"
  | "clicking"
  | "typing"
  | "waiting";

export interface AgentCursorTarget {
  state: AgentCursorState;
  x?: number;
  y?: number;
  label?: string;
  pulseId?: number;
}

/**
 * Unique visual Alpha Agent Cursor representing autonomous OS-level actions.
 * Completely independent from the user's physical mouse cursor (`pointer-events-none`).
 */
export function AlphaAgentCursor({ target }: { target: AgentCursorTarget }) {
  const reduced = useReducedMotion();
  const [rippleKey, setRippleKey] = useState(0);

  const defaultX = typeof window !== "undefined" ? Math.round(window.innerWidth * 0.55) : 640;
  const defaultY = typeof window !== "undefined" ? Math.round(window.innerHeight * 0.45) : 360;

  const hasCoords = typeof target.x === "number" && typeof target.y === "number";
  const destX = hasCoords ? target.x! : defaultX;
  const destY = hasCoords ? target.y! : defaultY;

  const springX = useSpring(destX, { stiffness: 210, damping: 26, mass: 0.7 });
  const springY = useSpring(destY, { stiffness: 210, damping: 26, mass: 0.7 });

  useEffect(() => {
    if (reduced) {
      springX.jump(destX);
      springY.jump(destY);
    } else {
      springX.set(destX);
      springY.set(destY);
    }
  }, [destX, destY, reduced, springX, springY]);

  useEffect(() => {
    if (target.state === "clicking") {
      setRippleKey((k) => k + 1);
    }
  }, [target.state, target.pulseId]);

  if (target.state === "idle") return null;

  const statusText =
    target.label?.trim() ||
    (target.state === "thinking"
      ? "Thinking"
      : target.state === "moving"
        ? "Moving"
        : target.state === "clicking"
          ? "Clicking"
          : target.state === "typing"
            ? "Typing"
            : "Waiting");

  return (
    <motion.div
      aria-hidden="true"
      className="pointer-events-none fixed left-0 top-0 z-[95]"
      style={{ x: springX, y: springY }}
      initial={{ opacity: 0, scale: 0.85 }}
      animate={{ opacity: 1, scale: 1 }}
      exit={{ opacity: 0, scale: 0.85 }}
      transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
    >
      {/* Subtle autonomous click ripple */}
      <AnimatePresence>
        {target.state === "clicking" && !reduced && (
          <motion.span
            key={rippleKey}
            initial={{ scale: 0.3, opacity: 0.85 }}
            animate={{ scale: 2.8, opacity: 0 }}
            exit={{ opacity: 0 }}
            transition={{ duration: 0.55, ease: "easeOut" }}
            className="absolute -left-3 -top-3 h-6 w-6 rounded-full border-2 border-[#2563EB]"
          />
        )}
      </AnimatePresence>

      {/* Subtle blue aura */}
      <span
        className="absolute -left-2 -top-2 h-8 w-8 rounded-full"
        style={{
          background:
            "radial-gradient(circle, rgba(37,99,235,0.28) 0%, rgba(37,99,235,0.06) 55%, rgba(37,99,235,0) 75%)",
        }}
      />

      {/* Custom geometric Alpha Agent pointer (distinct from Windows mouse arrow) */}
      <svg
        width="26"
        height="26"
        viewBox="0 0 26 26"
        fill="none"
        className="relative -left-[2px] -top-[2px] drop-shadow-[0_2px_6px_rgba(37,99,235,0.45)]"
      >
        <path
          d="M3.2 2.6L21.5 10.6L13.1 13.4L10.3 21.8L3.2 2.6Z"
          fill="#2563EB"
          stroke="#FFFFFF"
          strokeWidth="1.8"
          strokeLinejoin="round"
        />
        {target.state === "typing" && (
          <rect x="16" y="15" width="2.2" height="7.5" rx="1" fill="#FFFFFF" />
        )}
      </svg>

      {/* Compact interaction target pill */}
      <div className="absolute left-6 top-3 flex max-w-[220px] items-center gap-1.5 whitespace-nowrap rounded-full border border-[#2563EB]/40 bg-[#0F172A]/88 px-2.5 py-0.5 text-[11px] font-medium text-white shadow-sm">
        <span
          className="h-1.5 w-1.5 shrink-0 rounded-full"
          style={{
            backgroundColor:
              target.state === "waiting"
                ? "#F59E0B"
                : target.state === "clicking" || target.state === "typing"
                  ? "#60A5FA"
                  : "#93C5FD",
          }}
        />
        <span className="truncate">{statusText}</span>
      </div>
    </motion.div>
  );
}
