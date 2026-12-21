import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { cn } from "../../lib/utils";
import { STUDIO_EASE, STUDIO_SPRING } from "./motionTokens";

export interface ContextualPopoverProps {
  open: boolean;
  anchorRef: React.RefObject<HTMLElement | null>;
  width: number;
  maxHeight?: number;
  align?: "left" | "right" | "center";
  placement?: "top" | "bottom" | "auto";
  label: string;
  onClose: (restoreFocus?: boolean) => void;
  className?: string;
  children: React.ReactNode;
}

interface ComputedPosition {
  left: number;
  top?: number;
  bottom?: number;
  maxHeight: number;
  transformOrigin: string;
  opensAbove: boolean;
}

/**
 * Spatial, anchor-aware floating menu rendered in a portal.
 * Clamps cleanly within the viewport, computes transformOrigin directly from the
 * trigger element's center, traps arrow-key cycling, and restores focus on Escape.
 */
export function ContextualPopover({
  open,
  anchorRef,
  width,
  maxHeight = 460,
  align = "left",
  placement = "auto",
  label,
  onClose,
  className,
  children,
}: ContextualPopoverProps) {
  const reduced = useReducedMotion();
  const panelRef = useRef<HTMLDivElement | null>(null);
  const [pos, setPos] = useState<ComputedPosition>({
    left: 16,
    bottom: 80,
    maxHeight: Math.min(380, maxHeight),
    transformOrigin: "bottom left",
    opensAbove: true,
  });

  const reposition = useCallback(() => {
    const el = anchorRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const pad = 12;
    const headerReserve = 66;
    const effectiveWidth = Math.min(width, window.innerWidth - pad * 2);

    let left: number;
    if (align === "right") {
      left = rect.right - effectiveWidth;
    } else if (align === "center") {
      left = rect.left + rect.width / 2 - effectiveWidth / 2;
    } else {
      left = rect.left;
    }
    left = Math.max(pad, Math.min(left, window.innerWidth - effectiveWidth - pad));

    const spaceAbove = rect.top - headerReserve;
    const spaceBelow = window.innerHeight - rect.bottom - pad;
    const opensAbove =
      placement === "top"
        ? true
        : placement === "bottom"
          ? false
          : spaceAbove >= spaceBelow || spaceBelow < 220;

    const anchorCenterX = rect.left + rect.width / 2 - left;
    const clampedOriginX = Math.max(12, Math.min(effectiveWidth - 12, anchorCenterX));

    if (opensAbove) {
      const bottom = Math.max(pad, window.innerHeight - rect.top + 8);
      setPos({
        left,
        bottom,
        maxHeight: Math.max(180, Math.min(maxHeight, spaceAbove)),
        transformOrigin: `${Math.round(clampedOriginX)}px 100%`,
        opensAbove: true,
      });
    } else {
      const top = Math.max(headerReserve, rect.bottom + 8);
      setPos({
        left,
        top,
        maxHeight: Math.max(180, Math.min(maxHeight, spaceBelow)),
        transformOrigin: `${Math.round(clampedOriginX)}px 0%`,
        opensAbove: false,
      });
    }
  }, [anchorRef, width, maxHeight, align, placement]);

  useLayoutEffect(() => {
    if (!open) return;
    reposition();
  }, [open, reposition]);

  useEffect(() => {
    if (!open) return;
    const onResize = () => reposition();
    const onScroll = (e: Event) => {
      if (e.target instanceof Node && panelRef.current?.contains(e.target)) return;
      reposition();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        onClose(true);
        return;
      }
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        const panel = panelRef.current;
        if (!panel) return;
        // Let custom roving handlers inside the popover opt out via data-custom-nav
        if (panel.querySelector("[data-custom-nav='true']")) return;
        const items = Array.from(
          panel.querySelectorAll<HTMLElement>(
            'button:not(:disabled), input:not(:disabled), select:not(:disabled), [tabindex="0"]'
          )
        );
        if (items.length === 0) return;
        const idx = items.indexOf(document.activeElement as HTMLElement);
        if (e.target instanceof HTMLInputElement && e.key === "ArrowUp" && idx <= 0) return;
        if (e.target instanceof HTMLInputElement && e.key !== "ArrowDown") return;
        e.preventDefault();
        const next =
          e.key === "ArrowDown"
            ? items[(idx + 1) % items.length]
            : items[(idx - 1 + items.length) % items.length];
        next?.focus({ preventScroll: true });
      }
    };
    window.addEventListener("resize", onResize);
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("resize", onResize);
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("keydown", onKey, true);
    };
  }, [open, onClose, reposition]);

  if (typeof document === "undefined") return null;

  const yOffset = pos.opensAbove ? 8 : -8;

  return createPortal(
    <AnimatePresence>
      {open && (
        <>
          <motion.div
            key="backdrop"
            initial={reduced ? false : { opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={reduced ? undefined : { opacity: 0 }}
            transition={{ duration: 0.14, ease: STUDIO_EASE }}
            className="fixed inset-0 z-[55] bg-transparent"
            onClick={() => onClose(false)}
            aria-hidden="true"
          />
          <motion.div
            key="panel"
            ref={panelRef}
            role="dialog"
            aria-label={label}
            initial={reduced ? false : { opacity: 0, scale: 0.96, y: yOffset }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            exit={reduced ? undefined : { opacity: 0, scale: 0.97, y: yOffset * 0.4, transition: { duration: 0.11, ease: STUDIO_EASE } }}
            transition={reduced ? { duration: 0 } : STUDIO_SPRING.popover}
            style={{
              position: "fixed",
              left: pos.left,
              top: pos.top,
              bottom: pos.bottom,
              width: `min(${width}px, calc(100vw - 24px))`,
              maxHeight: pos.maxHeight,
              transformOrigin: pos.transformOrigin,
              boxShadow: "var(--shadow-lg)",
            }}
            className={cn(
              "z-[60] flex flex-col overflow-hidden rounded-[var(--radius-lg)] border border-[var(--border)] bg-[var(--bg-composer)] text-[var(--text-body)]",
              className
            )}
          >
            {children}
          </motion.div>
        </>
      )}
    </AnimatePresence>,
    document.body
  );
}
