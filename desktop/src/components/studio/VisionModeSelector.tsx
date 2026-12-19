import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { Eye, FileSearch, Hand, ShieldAlert } from "lucide-react";
import type { VisionExecutionMode } from "../../lib/types";
import { cn } from "../../lib/utils";
import { STUDIO_EASE, STUDIO_SPRING } from "./motionTokens";

export const VISION_MODE_SPECS: {
  id: VisionExecutionMode;
  label: string;
  tag: string;
  summary: string;
  safety: string;
  icon: React.ComponentType<{ className?: string }>;
}[] = [
  {
    id: "guide",
    label: "Guide",
    tag: "Read only",
    summary:
      "Inspects the screen, reads UI controls and OCR text, and draws monochrome annotations without executing any mouse or keyboard action.",
    safety: "Zero input actions permitted in Guide mode.",
    icon: Eye,
  },
  {
    id: "dry_run",
    label: "Dry Run",
    tag: "Plan only",
    summary:
      "Generates an ordered execution plan listing target apps, risk ratings, and required confirmations before touching your desktop.",
    safety: "Plan requires explicit user approval before Act runs.",
    icon: FileSearch,
  },
  {
    id: "act",
    label: "Act",
    tag: "Safety-gated",
    summary:
      "Operates the desktop through SafetyController with physical takeover detection, confirmation gates for sensitive actions, and Esc emergency stop.",
    safety: "SafetyController enforces confirmation tickets and Esc halt.",
    icon: Hand,
  },
  {
    id: "background",
    label: "Background",
    tag: "Capability check",
    summary:
      "Verifies whether isolated non-foreground control is supported on this OS session. Never spoofs foreground mouse movement as background execution.",
    safety: "Returns honest unavailable status when OS isolation is absent.",
    icon: ShieldAlert,
  },
];

export interface VisionModeSelectorProps {
  mode: VisionExecutionMode;
  onChange: (mode: VisionExecutionMode) => void;
  layoutGroupId?: string;
  compact?: boolean;
  className?: string;
}

/**
 * Horizontal segmented ALPHA VISION operating mode selector with shared-layout
 * sliding surface and animated capability/safety disclosure.
 */
export function VisionModeSelector({
  mode,
  onChange,
  layoutGroupId = "vision-mode-indicator",
  compact = false,
  className,
}: VisionModeSelectorProps) {
  const reduced = useReducedMotion();
  const active = VISION_MODE_SPECS.find((m) => m.id === mode) ?? VISION_MODE_SPECS[0];

  return (
    <div className={cn("space-y-2.5", className)}>
      <div
        role="radiogroup"
        aria-label="ALPHA VISION operating mode"
        className="relative grid grid-cols-4 gap-0.5 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-1"
      >
        {VISION_MODE_SPECS.map((m) => {
          const selected = mode === m.id;
          const Icon = m.icon;
          return (
            <button
              key={m.id}
              type="button"
              role="radio"
              aria-checked={selected}
              onClick={() => onChange(m.id)}
              className={cn(
                "relative flex h-9 items-center justify-center gap-1.5 rounded-[var(--radius-sm)] px-2 text-[12px] transition-colors cursor-pointer whitespace-nowrap",
                selected
                  ? "font-medium text-[var(--accent-ink)]"
                  : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              )}
            >
              {selected && (
                <motion.span
                  layoutId={layoutGroupId}
                  transition={reduced ? { duration: 0 } : STUDIO_SPRING.indicator}
                  aria-hidden="true"
                  className="absolute inset-0 rounded-[var(--radius-sm)] bg-[var(--accent)]"
                />
              )}
              <Icon className="relative z-10 h-3.5 w-3.5 shrink-0" aria-hidden="true" />
              <span className="relative z-10 truncate">{m.label}</span>
            </button>
          );
        })}
      </div>

      {!compact && (
        <div className="min-h-[64px] rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-2.5 overflow-hidden">
          <AnimatePresence mode="wait" initial={false}>
            <motion.div
              key={active.id}
              initial={reduced ? false : { opacity: 0, y: 4 }}
              animate={{ opacity: 1, y: 0 }}
              exit={reduced ? undefined : { opacity: 0, y: -4 }}
              transition={reduced ? { duration: 0 } : { duration: 0.16, ease: STUDIO_EASE }}
              className="space-y-1"
            >
              <div className="flex items-center justify-between gap-2">
                <span className="text-[12px] font-medium text-[var(--text-primary)]">
                  {active.label} mode
                </span>
                <span className="font-mono text-[10px] uppercase tracking-[0.06em] text-[var(--text-tertiary)]">
                  {active.tag}
                </span>
              </div>
              <p className="text-[12px] leading-[1.45] text-[var(--text-secondary)]">
                {active.summary}
              </p>
              <p className="font-mono text-[10.5px] text-[var(--text-tertiary)]">
                {active.safety}
              </p>
            </motion.div>
          </AnimatePresence>
        </div>
      )}
    </div>
  );
}
