import React, { useCallback, useEffect, useRef, useState } from "react";
import { motion, useReducedMotion, AnimatePresence } from "framer-motion";
import { cn } from "../../lib/utils";

const EASE_OUT_QUINT = [0.22, 1, 0.36, 1] as const;

/**
 * BlurText (React Bits–inspired): restrained editorial entrance for hero headings.
 */
export function BlurText({
  text,
  className,
  delay = 0,
}: {
  text: string;
  className?: string;
  delay?: number;
}) {
  const reduced = useReducedMotion();
  if (reduced) {
    return <span className={className}>{text}</span>;
  }
  return (
    <motion.span
      initial={{ opacity: 0, filter: "blur(8px)", y: 8 }}
      animate={{ opacity: 1, filter: "blur(0px)", y: 0 }}
      transition={{ duration: 0.42, delay, ease: EASE_OUT_QUINT }}
      className={cn("inline-block", className)}
    >
      {text}
    </motion.span>
  );
}

/**
 * SplitText (React Bits–inspired): lightweight word-staggered display text.
 */
export function SplitText({
  text,
  className,
  delay = 0,
}: {
  text: string;
  className?: string;
  delay?: number;
}) {
  const reduced = useReducedMotion();
  if (reduced) {
    return <span className={className}>{text}</span>;
  }
  const words = text.split(" ");
  return (
    <span className={cn("inline-flex flex-wrap gap-x-[0.26em]", className)}>
      {words.map((word, idx) => (
        <motion.span
          key={`${word}-${idx}`}
          initial={{ opacity: 0, y: 10 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{
            duration: 0.3,
            delay: delay + idx * 0.035,
            ease: EASE_OUT_QUINT,
          }}
          className="inline-block"
        >
          {word}
        </motion.span>
      ))}
    </span>
  );
}

/**
 * AnimatedContent: consistent section/page entrance wrapper.
 */
export function AnimatedContent({
  children,
  className,
  delay = 0,
  y = 10,
}: {
  children: React.ReactNode;
  className?: string;
  delay?: number;
  y?: number;
}) {
  const reduced = useReducedMotion();
  if (reduced) {
    return <div className={className}>{children}</div>;
  }
  return (
    <motion.div
      initial={{ opacity: 0, y }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.28, delay, ease: EASE_OUT_QUINT }}
      className={className}
    >
      {children}
    </motion.div>
  );
}

/**
 * SpotlightCard (React Bits–inspired): updates CSS custom properties directly
 * on the DOM ref so pointer movement causes ZERO React re-renders.
 */
export function SpotlightCard({
  children,
  className,
  onClick,
  as: Tag = "div",
  ...rest
}: {
  children: React.ReactNode;
  className?: string;
  onClick?: React.MouseEventHandler<HTMLElement>;
  as?: "div" | "button" | "article" | "section";
} & React.HTMLAttributes<HTMLElement>) {
  const ref = useRef<HTMLElement | null>(null);
  const reduced = useReducedMotion();

  const handleMove = useCallback(
    (e: React.MouseEvent<HTMLElement>) => {
      if (reduced || !ref.current) return;
      const rect = ref.current.getBoundingClientRect();
      ref.current.style.setProperty("--spot-x", `${e.clientX - rect.left}px`);
      ref.current.style.setProperty("--spot-y", `${e.clientY - rect.top}px`);
      ref.current.style.setProperty("--spot-opacity", "1");
    },
    [reduced]
  );

  const handleLeave = useCallback(() => {
    ref.current?.style.setProperty("--spot-opacity", "0");
  }, []);

  const Component = Tag as React.ElementType;
  return (
    <Component
      ref={ref}
      onMouseMove={handleMove}
      onMouseLeave={handleLeave}
      onClick={onClick}
      className={cn("alpha-spotlight", className)}
      {...rest}
    >
      {children}
    </Component>
  );
}

/**
 * MagnetButton (React Bits–inspired): subtle magnetic pull for primary CTAs.
 */
export function MagnetButton({
  children,
  className,
  strength = 0.16,
  disabled,
  onClick,
  type = "button",
  "aria-label": ariaLabel,
  title,
}: {
  children: React.ReactNode;
  className?: string;
  strength?: number;
  disabled?: boolean;
  onClick?: React.MouseEventHandler<HTMLButtonElement>;
  type?: "button" | "submit" | "reset";
  "aria-label"?: string;
  title?: string;
}) {
  const ref = useRef<HTMLButtonElement | null>(null);
  const reduced = useReducedMotion();

  const handleMove = (e: React.MouseEvent<HTMLButtonElement>) => {
    if (reduced || disabled || !ref.current) return;
    const rect = ref.current.getBoundingClientRect();
    const dx = (e.clientX - (rect.left + rect.width / 2)) * strength;
    const dy = (e.clientY - (rect.top + rect.height / 2)) * strength;
    ref.current.style.transform = `translate3d(${dx.toFixed(1)}px, ${dy.toFixed(1)}px, 0)`;
  };

  const handleLeave = () => {
    if (!ref.current) return;
    ref.current.style.transform = "translate3d(0, 0, 0)";
  };

  return (
    <button
      ref={ref}
      type={type}
      disabled={disabled}
      onClick={onClick}
      onMouseMove={handleMove}
      onMouseLeave={handleLeave}
      aria-label={ariaLabel}
      title={title}
      style={{ transition: "transform 180ms cubic-bezier(0.22, 1, 0.36, 1)" }}
      className={className}
    >
      {children}
    </button>
  );
}

/**
 * ShinyText (React Bits–inspired): subtle living shimmer for active status labels.
 */
export function ShinyText({
  text,
  active = true,
  className,
}: {
  text: string;
  active?: boolean;
  className?: string;
}) {
  return (
    <span className={cn(active ? "alpha-shiny-text" : "text-[var(--text-secondary)]", className)}>
      {text}
    </span>
  );
}

/**
 * CountUp (React Bits–inspired): smooth numeric tween without external chart deps.
 */
export function CountUp({
  value,
  durationMs = 380,
  className,
}: {
  value: number;
  durationMs?: number;
  className?: string;
}) {
  const reduced = useReducedMotion();
  const [display, setDisplay] = useState(value);
  const prevRef = useRef(value);

  useEffect(() => {
    if (reduced) {
      setDisplay(value);
      prevRef.current = value;
      return;
    }
    const start = prevRef.current;
    const diff = value - start;
    if (diff === 0) return;
    const startTime = performance.now();
    let raf = 0;
    const tick = (now: number) => {
      const t = Math.min(1, (now - startTime) / durationMs);
      const eased = 1 - Math.pow(1 - t, 3);
      setDisplay(Math.round(start + diff * eased));
      if (t < 1) {
        raf = requestAnimationFrame(tick);
      } else {
        prevRef.current = value;
      }
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [value, durationMs, reduced]);

  return <span className={className}>{display}</span>;
}

/**
 * ClickSpark: tiny crisp radial confirmation spark around key submit actions.
 */
export function ClickSpark({
  children,
  className,
}: {
  children: React.ReactNode;
  className?: string;
}) {
  const reduced = useReducedMotion();
  const [sparks, setSparks] = useState<{ id: number; x: number; y: number }[]>([]);
  const nextId = useRef(0);

  const trigger = (e: React.MouseEvent<HTMLDivElement>) => {
    if (reduced) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const id = nextId.current++;
    setSparks((prev) => [...prev.slice(-3), { id, x: e.clientX - rect.left, y: e.clientY - rect.top }]);
    window.setTimeout(() => {
      setSparks((prev) => prev.filter((s) => s.id !== id));
    }, 460);
  };

  return (
    <div className={cn("relative inline-flex", className)} onClick={trigger}>
      {children}
      {sparks.map((s) => (
        <span
          key={s.id}
          aria-hidden="true"
          className="pointer-events-none absolute"
          style={{ left: s.x, top: s.y }}
        >
          {[0, 60, 120, 180, 240, 300].map((angle) => (
            <span
              key={angle}
              className="alpha-spark-dot"
              style={{ ["--spark-angle" as string]: `${angle}deg` }}
            />
          ))}
        </span>
      ))}
    </div>
  );
}

/**
 * AnimatedList: smooth choreographed list transitions using AnimatePresence.
 */
export function AnimatedList<T extends { id: string }>({
  items,
  renderItem,
  className,
}: {
  items: T[];
  renderItem: (item: T, index: number) => React.ReactNode;
  className?: string;
}) {
  const reduced = useReducedMotion();
  return (
    <div className={className}>
      <AnimatePresence initial={false}>
        {items.map((item, idx) => (
          <motion.div
            key={item.id}
            layout={!reduced}
            initial={reduced ? false : { opacity: 0, y: 6 }}
            animate={{ opacity: 1, y: 0 }}
            exit={reduced ? undefined : { opacity: 0, y: -4 }}
            transition={{ duration: 0.2, ease: EASE_OUT_QUINT }}
          >
            {renderItem(item, idx)}
          </motion.div>
        ))}
      </AnimatePresence>
    </div>
  );
}
