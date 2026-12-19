import { motion, useReducedMotion } from "framer-motion";
import type { ProviderRegistryEntry } from "../../lib/types";
import { cn } from "../../lib/utils";
import { STUDIO_SPRING } from "./motionTokens";

export interface ProviderSelectorProps {
  providers: ProviderRegistryEntry[];
  activeProviderId: string | "all";
  onSelect: (providerId: string | "all") => void;
  countsByProvider?: Record<string, number>;
  layoutGroupId?: string;
  showAllOption?: boolean;
  className?: string;
}

/**
 * Monochrome studio provider rail with shared-layout active indicator.
 * Renders only real registry entries — never invents providers or statuses.
 */
export function ProviderSelector({
  providers,
  activeProviderId,
  onSelect,
  countsByProvider,
  layoutGroupId = "studio-provider-rail",
  showAllOption = true,
  className,
}: ProviderSelectorProps) {
  const reduced = useReducedMotion();

  return (
    <div
      role="tablist"
      aria-label="Model providers"
      aria-orientation="vertical"
      className={cn("flex min-h-0 flex-col gap-0.5 overflow-y-auto overscroll-contain p-1.5", className)}
    >
      {showAllOption && (
        <button
          type="button"
          role="tab"
          aria-selected={activeProviderId === "all"}
          onClick={() => onSelect("all")}
          className={cn(
            "relative flex h-8 items-center justify-between gap-2 rounded-[var(--radius-sm)] px-2.5 text-left text-[12px] transition-colors cursor-pointer",
            activeProviderId === "all"
              ? "font-medium text-[var(--text-primary)]"
              : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          )}
        >
          {activeProviderId === "all" && (
            <motion.span
              layoutId={layoutGroupId}
              transition={reduced ? { duration: 0 } : STUDIO_SPRING.indicator}
              aria-hidden="true"
              className="absolute inset-0 rounded-[var(--radius-sm)] bg-[var(--bg-elevated)] border border-[var(--border)]"
            />
          )}
          <span className="relative z-10 truncate">All ready</span>
          <span className="relative z-10 font-mono text-[10px] text-[var(--text-tertiary)]">
            {providers.filter((p) => p.configured || p.local).length}
          </span>
        </button>
      )}

      {providers.map((p) => {
        const active = activeProviderId === p.id;
        const ready = p.configured || p.local;
        const discCount = countsByProvider?.[p.id];
        return (
          <button
            key={p.id}
            type="button"
            role="tab"
            aria-selected={active}
            onClick={() => onSelect(p.id)}
            className={cn(
              "relative flex h-8 items-center justify-between gap-2 rounded-[var(--radius-sm)] px-2.5 text-left text-[12px] transition-colors cursor-pointer",
              active
                ? "font-medium text-[var(--text-primary)]"
                : ready
                  ? "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                  : "text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-secondary)]"
            )}
          >
            {active && (
              <motion.span
                layoutId={layoutGroupId}
                transition={reduced ? { duration: 0 } : STUDIO_SPRING.indicator}
                aria-hidden="true"
                className="absolute inset-0 rounded-[var(--radius-sm)] bg-[var(--bg-elevated)] border border-[var(--border)]"
              />
            )}
            <span className="relative z-10 flex min-w-0 items-center gap-2">
              <span
                aria-hidden="true"
                className={cn(
                  "h-[5px] w-[5px] shrink-0 rounded-full",
                  p.configured
                    ? "bg-[var(--success)]"
                    : p.local
                      ? "bg-[var(--text-secondary)]"
                      : "bg-[var(--border-strong)]"
                )}
              />
              <span className="truncate">{p.name}</span>
            </span>
            {discCount != null && discCount > 0 ? (
              <span className="relative z-10 shrink-0 font-mono text-[10px] text-[var(--text-tertiary)]">
                {discCount}
              </span>
            ) : !ready ? (
              <span className="relative z-10 shrink-0 font-mono text-[9.5px] text-[var(--text-disabled)]">
                key
              </span>
            ) : null}
          </button>
        );
      })}
    </div>
  );
}
