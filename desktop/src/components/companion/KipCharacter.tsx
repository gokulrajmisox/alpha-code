import { useEffect, useState } from "react";
import { motion, useMotionValue, useReducedMotion, useSpring } from "framer-motion";

export type CompanionMood =
  | "idle"
  | "listening"
  | "thinking"
  | "executing"
  | "moving"
  | "speaking"
  | "completed"
  | "error";

interface KipCharacterProps {
  mood: CompanionMood;
  micLevel?: number; // 0..1
  size?: number;
  onClick?: () => void;
  title?: string;
}

/**
 * Kip — original geometric-editorial desktop companion for ALPHA CODE.
 * Strictly uses the existing Alpha Code palette:
 *   body #F5F5F3 | ink #111111 | cobalt #3D4FE0 | success #157A3D | error #C62828
 * Zero glassmorphism, zero gradients, zero copied mascot art.
 */
export function KipCharacter({
  mood,
  micLevel = 0,
  size = 76,
  onClick,
  title = "Click to speak · Drag to move",
}: KipCharacterProps) {
  const reduced = useReducedMotion();
  const [blinking, setBlinking] = useState(false);
  const [pressed, setPressed] = useState(false);

  // Real-time cursor-tracking spring for Kip's aperture eyes
  const rawEyeX = useMotionValue(0);
  const rawEyeY = useMotionValue(0);
  const eyeX = useSpring(rawEyeX, { stiffness: 260, damping: 22, mass: 0.4 });
  const eyeY = useSpring(rawEyeY, { stiffness: 260, damping: 22, mass: 0.4 });

  useEffect(() => {
    if (reduced) return;
    const onMove = (e: PointerEvent) => {
      const cx = window.innerWidth / 2;
      const cy = Math.min(window.innerHeight / 2, 72);
      const dx = (e.clientX - cx) / 140;
      const dy = (e.clientY - cy) / 140;
      const clampedX = Math.max(-1, Math.min(1, dx)) * 4.2;
      const clampedY = Math.max(-1, Math.min(1, dy)) * 3.0;
      rawEyeX.set(clampedX);
      rawEyeY.set(clampedY);
    };
    window.addEventListener("pointermove", onMove, { passive: true });
    return () => window.removeEventListener("pointermove", onMove);
  }, [rawEyeX, rawEyeY, reduced]);

  // Natural blinking rhythm (3.2s - 5.4s randomized)
  useEffect(() => {
    if (reduced || mood === "completed") return;
    let cancelled = false;
    let timer = 0;
    const schedule = () => {
      const delay = 3100 + Math.random() * 2400;
      timer = window.setTimeout(() => {
        if (cancelled) return;
        setBlinking(true);
        window.setTimeout(() => {
          if (!cancelled) setBlinking(false);
          schedule();
        }, 130);
      }, delay);
    };
    schedule();
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [mood, reduced]);

  const pipColor =
    mood === "completed"
      ? "#157A3D"
      : mood === "error"
        ? "#C62828"
        : mood === "idle"
          ? "#626262"
          : "#3D4FE0";

  const clampedMic = Math.max(0, Math.min(1, micLevel));
  const audioScale = mood === "listening" ? 1 + clampedMic * 0.28 : 1;

  // Body choreography per state
  const bodyAnimate = reduced
    ? { y: 0, rotate: 0, scale: pressed ? 0.94 : 1 }
    : mood === "listening"
      ? {
          y: [0, -2.5, 0],
          rotate: 0,
          scale: pressed ? 0.93 : 1 + clampedMic * 0.055,
        }
      : mood === "thinking"
        ? {
            y: [0, -3, 0],
            rotate: [-4, 4, -4],
            scale: pressed ? 0.93 : 1,
          }
        : mood === "executing"
          ? {
              y: [0, -4, 0],
              rotate: [0, -2, 2, 0],
              scale: pressed ? 0.93 : [1, 1.03, 1],
            }
          : mood === "moving"
            ? {
                x: [0, 3, -3, 0],
                y: [0, -2, 0],
                rotate: [-4, 4, -4],
                scale: pressed ? 0.93 : 1.02,
              }
            : mood === "speaking"
              ? {
                  y: [0, -2, 0],
                  rotate: 0,
                  scale: pressed ? 0.93 : [1, 1.04, 1],
                }
              : mood === "completed"
            ? {
                y: [0, -10, 0, -4, 0],
                rotate: [0, -5, 5, 0],
                scale: [1, 1.08, 1],
              }
            : mood === "error"
              ? {
                  x: [0, -5, 5, -3, 3, 0],
                  y: 0,
                  rotate: [0, -3, 3, 0],
                  scale: pressed ? 0.94 : 1,
                }
              : {
                  y: [0, -3.2, 0],
                  rotate: 0,
                  scale: pressed ? 0.94 : [1, 1.022, 1],
                };

  const bodyTransition =
    mood === "completed"
      ? { duration: 0.65, ease: [0.22, 1, 0.36, 1] as const }
      : mood === "error"
        ? { duration: 0.45, ease: [0.22, 1, 0.36, 1] as const }
        : mood === "executing"
          ? { duration: 0.85, repeat: Infinity, ease: "easeInOut" as const }
          : mood === "moving"
            ? { duration: 1.1, repeat: Infinity, ease: "easeInOut" as const }
            : mood === "speaking"
              ? { duration: 0.52, repeat: Infinity, ease: "easeInOut" as const }
              : mood === "thinking"
            ? { duration: 2.2, repeat: Infinity, ease: "easeInOut" as const }
            : mood === "listening"
              ? { duration: 0.25, ease: "easeOut" as const }
              : { duration: 3.4, repeat: Infinity, ease: "easeInOut" as const };

  return (
    <button
      type="button"
      onClick={onClick}
      onPointerDown={() => setPressed(true)}
      onPointerUp={() => setPressed(false)}
      onPointerLeave={() => setPressed(false)}
      title={title}
      aria-label={`Kip desktop companion (${mood})`}
      className="group relative flex items-center justify-center rounded-full bg-transparent p-2 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#3D4FE0] cursor-pointer select-none"
      style={{ width: size + 24, height: size + 24 }}
    >
      {/* Audio-reactive ring while listening */}
      {mood === "listening" && (
        <motion.span
          aria-hidden="true"
          className="pointer-events-none absolute inset-1 rounded-full border border-[#3D4FE0]"
          animate={
            reduced
              ? { opacity: 0.6, scale: 1 }
              : {
                  scale: audioScale,
                  opacity: [0.45, 0.85, 0.45],
                }
          }
          transition={{ duration: 0.18, ease: "easeOut" }}
        />
      )}

      {/* Pulsing halo + orbiting signal ring + floating thought dots while thinking / executing */}
      {(mood === "thinking" || mood === "executing" || mood === "moving") && !reduced && (
        <>
          <motion.span
            aria-hidden="true"
            className="pointer-events-none absolute inset-0.5 rounded-full bg-[#3D4FE0]/10"
            animate={{ scale: [0.96, 1.08, 0.96], opacity: [0.35, 0.75, 0.35] }}
            transition={{ duration: 1.6, repeat: Infinity, ease: "easeInOut" }}
          />
          <motion.span
            aria-hidden="true"
            className="pointer-events-none absolute inset-1.5 rounded-full border-[1.5px] border-dashed border-[#3D4FE0]/75"
            animate={{ rotate: 360 }}
            transition={{
              duration: mood === "executing" ? 2.0 : 3.6,
              repeat: Infinity,
              ease: "linear",
            }}
          />
          <span
            aria-hidden="true"
            className="pointer-events-none absolute -right-1 -top-1 flex items-center gap-1 rounded-full border border-[#3D4FE0]/30 bg-[#F5F5F3] px-1.5 py-1 shadow-sm"
          >
            {[0, 1, 2].map((i) => (
              <motion.span
                key={i}
                className="h-1.5 w-1.5 rounded-full bg-[#3D4FE0]"
                animate={{ y: [0, -3, 0], opacity: [0.4, 1, 0.4] }}
                transition={{
                  duration: 0.75,
                  repeat: Infinity,
                  delay: i * 0.14,
                  ease: "easeInOut",
                }}
              />
            ))}
          </span>
        </>
      )}

      {/* Speaking acoustic pulse ring */}
      {mood === "speaking" && !reduced && (
        <motion.span
          aria-hidden="true"
          className="pointer-events-none absolute inset-1 rounded-full border-[1.5px] border-[#3D4FE0]/70"
          animate={{ scale: [1, 1.12, 1], opacity: [0.6, 0.25, 0.6] }}
          transition={{ duration: 0.9, repeat: Infinity, ease: "easeInOut" }}
        />
      )}

      {/* Minimal celebration burst on completion */}
      {mood === "completed" && !reduced && (
        <span aria-hidden="true" className="pointer-events-none absolute inset-0">
          {[0, 72, 144, 216, 288].map((deg) => (
            <motion.span
              key={deg}
              className="absolute left-1/2 top-1/2 h-1.5 w-1.5 -translate-x-1/2 -translate-y-1/2 rounded-full bg-[#157A3D]"
              initial={{ opacity: 1, x: 0, y: 0, scale: 0.8 }}
              animate={{
                opacity: [1, 1, 0],
                x: Math.cos((deg * Math.PI) / 180) * (size * 0.62),
                y: Math.sin((deg * Math.PI) / 180) * (size * 0.62),
                scale: [0.8, 1.15, 0.3],
              }}
              transition={{ duration: 0.72, ease: [0.22, 1, 0.36, 1] }}
            />
          ))}
        </span>
      )}

      {/* Kip's animated body */}
      <motion.div
        animate={bodyAnimate}
        transition={bodyTransition}
        style={{ width: size, height: size }}
        className="relative flex items-center justify-center"
      >
        <svg
          width={size}
          height={size}
          viewBox="0 0 88 88"
          fill="none"
          xmlns="http://www.w3.org/2000/svg"
          className="overflow-visible drop-shadow-[0_6px_14px_rgba(17,17,17,0.16)] transition-transform duration-150 group-hover:scale-[1.03]"
        >
          {/* Floating crown signal pip */}
          <motion.circle
            cx={44}
            cy={12}
            r={4.2}
            fill={pipColor}
            initial={{ cx: 44, cy: 12, scale: 1 }}
            animate={
              reduced || mood === "completed" || mood === "error"
                ? { cx: 44, cy: 12, scale: 1 }
                : mood === "listening" || mood === "executing" || mood === "speaking"
                  ? { cx: 44, cy: [12, 8.5, 12], scale: [1, 1.22, 1] }
                  : mood === "moving"
                    ? { cx: [44, 48, 40, 44], cy: [12, 10, 12], scale: 1 }
                    : mood === "thinking"
                      ? { cx: [44, 46, 42, 44], cy: [12, 9.5, 12], scale: 1 }
                      : { cx: 44, cy: [12, 10.5, 12], scale: 1 }
            }
            transition={{
              duration: mood === "executing" ? 0.65 : mood === "listening" ? 0.9 : 2.8,
              repeat: mood === "completed" || mood === "error" || reduced ? 0 : Infinity,
              ease: "easeInOut",
            }}
          />
          <line x1="44" y1="16.5" x2="44" y2="23" stroke="#111111" strokeWidth="2" strokeLinecap="round" />

          {/* Tiny geometric ear tabs */}
          <motion.rect
            x="9"
            y="41"
            width="7"
            height="14"
            rx="3.5"
            fill="#111111"
            animate={
              mood === "listening" && !reduced
                ? { scaleY: [1, 1.22, 1] }
                : { scaleY: 1 }
            }
            style={{ originX: "12.5px", originY: "48px" }}
            transition={{ duration: 0.45, repeat: mood === "listening" ? Infinity : 0 }}
          />
          <motion.rect
            x="72"
            y="41"
            width="7"
            height="14"
            rx="3.5"
            fill="#111111"
            animate={
              mood === "listening" && !reduced
                ? { scaleY: [1, 1.22, 1] }
                : { scaleY: 1 }
            }
            style={{ originX: "75.5px", originY: "48px" }}
            transition={{ duration: 0.45, repeat: mood === "listening" ? Infinity : 0, delay: 0.08 }}
          />

          {/* Main ceramic-porcelain squircle head/body */}
          <rect
            x="16"
            y="22"
            width="56"
            height="50"
            rx="19"
            fill="#F5F5F3"
            stroke="#111111"
            strokeWidth="2.4"
          />

          {/* Minimalist inner bezel line */}
          <rect
            x="22"
            y="29"
            width="44"
            height="33"
            rx="12"
            fill="#E8E8E6"
          />

          {/* Expressive cursor-tracking eyes */}
          <motion.g style={reduced ? undefined : { x: eyeX, y: eyeY }}>
            {mood === "completed" ? (
              <>
                <path
                  d="M30 46 Q35 39 40 46"
                  stroke="#111111"
                  strokeWidth="3"
                  strokeLinecap="round"
                  fill="none"
                />
                <path
                  d="M48 46 Q53 39 58 46"
                  stroke="#111111"
                  strokeWidth="3"
                  strokeLinecap="round"
                  fill="none"
                />
              </>
            ) : mood === "error" ? (
              <>
                <line x1="31" y1="42" x2="39" y2="48" stroke="#111111" strokeWidth="2.8" strokeLinecap="round" />
                <line x1="39" y1="42" x2="31" y2="48" stroke="#111111" strokeWidth="2.8" strokeLinecap="round" />
                <line x1="49" y1="42" x2="57" y2="48" stroke="#111111" strokeWidth="2.8" strokeLinecap="round" />
                <line x1="57" y1="42" x2="49" y2="48" stroke="#111111" strokeWidth="2.8" strokeLinecap="round" />
              </>
            ) : blinking ? (
              <>
                <line x1="30" y1="45" x2="40" y2="45" stroke="#111111" strokeWidth="2.8" strokeLinecap="round" />
                <line x1="48" y1="45" x2="58" y2="45" stroke="#111111" strokeWidth="2.8" strokeLinecap="round" />
              </>
            ) : (
              <>
                {/* Left eye */}
                <rect
                  x="31"
                  y={mood === "listening" ? "39" : mood === "executing" ? "41.5" : "40"}
                  width="8"
                  height={mood === "listening" ? "12" : mood === "executing" ? "7.5" : "10"}
                  rx="4"
                  fill="#111111"
                />
                <circle cx="33.8" cy={mood === "executing" ? "43.5" : "42.5"} r="1.5" fill="#FFFFFF" />
                {/* Right eye */}
                <rect
                  x="49"
                  y={mood === "listening" ? "39" : mood === "executing" ? "41.5" : "40"}
                  width="8"
                  height={mood === "listening" ? "12" : mood === "executing" ? "7.5" : "10"}
                  rx="4"
                  fill="#111111"
                />
                <circle cx="51.8" cy={mood === "executing" ? "43.5" : "42.5"} r="1.5" fill="#FFFFFF" />
              </>
            )}

            {/* Subtle tiny mouth / thinking dots / speaking bars */}
            {mood === "thinking" || mood === "executing" ? (
              <>
                <motion.circle
                  cx="38"
                  cy="55"
                  r="1.6"
                  fill="#3D4FE0"
                  animate={reduced ? undefined : { cy: [55, 52.8, 55], opacity: [0.45, 1, 0.45] }}
                  transition={{ duration: 0.8, repeat: Infinity, delay: 0 }}
                />
                <motion.circle
                  cx="44"
                  cy="55"
                  r="1.6"
                  fill="#3D4FE0"
                  animate={reduced ? undefined : { cy: [55, 52.8, 55], opacity: [0.45, 1, 0.45] }}
                  transition={{ duration: 0.8, repeat: Infinity, delay: 0.16 }}
                />
                <motion.circle
                  cx="50"
                  cy="55"
                  r="1.6"
                  fill="#3D4FE0"
                  animate={reduced ? undefined : { cy: [55, 52.8, 55], opacity: [0.45, 1, 0.45] }}
                  transition={{ duration: 0.8, repeat: Infinity, delay: 0.32 }}
                />
              </>
            ) : mood === "speaking" ? (
              <motion.rect
                x="39"
                y="53"
                width="10"
                height="4"
                rx="2"
                fill="#3D4FE0"
                animate={reduced ? undefined : { scaleY: [0.5, 1.35, 0.7, 1.2, 0.5] }}
                style={{ originX: "44px", originY: "55px" }}
                transition={{ duration: 0.48, repeat: Infinity, ease: "easeInOut" }}
              />
            ) : mood === "listening" ? (
              <rect
                x="40"
                y={54 - clampedMic * 2}
                width="8"
                height={2.4 + clampedMic * 3.5}
                rx="1.5"
                fill="#3D4FE0"
              />
            ) : mood === "completed" ? (
              <path
                d="M39 54 Q44 58.5 49 54"
                stroke="#157A3D"
                strokeWidth="2.2"
                strokeLinecap="round"
                fill="none"
              />
            ) : mood === "error" ? (
              <path
                d="M39 56.5 Q44 53 49 56.5"
                stroke="#C62828"
                strokeWidth="2"
                strokeLinecap="round"
                fill="none"
              />
            ) : (
              <line
                x1="40.5"
                y1="55"
                x2="47.5"
                y2="55"
                stroke="#111111"
                strokeWidth="2"
                strokeLinecap="round"
              />
            )}
          </motion.g>

          {/* Subtle ceramic foot shadow */}
          <ellipse cx="44" cy="79" rx="18" ry="3" fill="#111111" opacity="0.1" />
        </svg>
      </motion.div>
    </button>
  );
}
