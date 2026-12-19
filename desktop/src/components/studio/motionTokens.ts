/**
 * ALPHA CODE — Creative Engineering Studio Motion System
 *
 * Calibrated for precision desktop feel on Windows 11 laptops (16 GB / entry dGPU).
 * Only animates transform and opacity; respects prefers-reduced-motion automatically.
 */

export const STUDIO_EASE = [0.22, 1, 0.36, 1] as const;
export const STUDIO_EASE_SNAPPY = [0.16, 1, 0.3, 1] as const;

/** Target durations in seconds for Framer Motion transitions */
export const STUDIO_DURATION = {
  micro: 0.12,
  button: 0.16,
  dropdown: 0.21,
  panel: 0.26,
  workspace: 0.36,
} as const;

/** Interruptible spring presets (no overshoot bounce spam) */
export const STUDIO_SPRING = {
  snappy: { type: "spring" as const, stiffness: 520, damping: 38, mass: 0.7 },
  popover: { type: "spring" as const, stiffness: 460, damping: 36, mass: 0.75 },
  panel: { type: "spring" as const, stiffness: 380, damping: 34, mass: 0.9 },
  indicator: { type: "spring" as const, stiffness: 560, damping: 42, mass: 0.65 },
} as const;

export function studioTransition(
  reduced: boolean | null | undefined,
  kind: keyof typeof STUDIO_DURATION = "dropdown"
) {
  if (reduced) return { duration: 0 };
  return { duration: STUDIO_DURATION[kind], ease: STUDIO_EASE };
}
