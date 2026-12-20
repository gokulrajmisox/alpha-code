/**
 * ALPHA CODE Unified Design System — Motion & Timing Tokens
 *
 * Adapted from restrained Animate UI, unstill, and Craftwork interaction patterns:
 * - Zero overshoot bounce spam
 * - GPU-friendly transform/opacity only (entry-dGPU / 16 GB laptop budget)
 * - Automatic prefers-reduced-motion fallback
 */

export const ALPHA_EASE = [0.22, 1, 0.36, 1] as const;
export const ALPHA_EASE_EXIT = [0.4, 0, 1, 1] as const;

export const ALPHA_DURATION_MS = {
  micro: 140,
  popover: 190,
  panel: 260,
  major: 360,
} as const;

export const ALPHA_DURATION_S = {
  micro: ALPHA_DURATION_MS.micro / 1000,
  popover: ALPHA_DURATION_MS.popover / 1000,
  panel: ALPHA_DURATION_MS.panel / 1000,
  major: ALPHA_DURATION_MS.major / 1000,
} as const;

export function motionTransition(
  reduced: boolean | null | undefined,
  tier: keyof typeof ALPHA_DURATION_S = "popover"
) {
  if (reduced) return { duration: 0 };
  return { duration: ALPHA_DURATION_S[tier], ease: ALPHA_EASE };
}
