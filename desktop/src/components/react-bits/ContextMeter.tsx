import { useId, useState, useRef, type CSSProperties } from "react";
import { motion, useReducedMotion } from "framer-motion";
import { HugeiconsIcon } from "@hugeicons/react";
import { ArrowDown01Icon } from "@hugeicons/core-free-icons";
import "./ContextMeter.css";

export interface ContextMeterItem {
  label: string;
  tokens: number;
  color?: string;
}

export interface ContextMeterProps {
  items: ContextMeterItem[];
  limit?: number;
  title?: string;
  defaultOpen?: boolean;
  onOpenChange?: (open: boolean) => void;
  onSelect?: (item: ContextMeterItem | null) => void;
  segments?: number;
  showRemaining?: boolean;
  width?: number | string;
  radius?: number;
  duration?: number;
  surfaceColor?: string;
  color?: string;
  className?: string;
  style?: CSSProperties;
}

const PALETTE = ["var(--accent)", "var(--text-secondary)", "var(--text-primary)", "var(--border-strong)"];
const amount = (n: number) => (Number.isFinite(n) ? Math.max(0, Math.round(n)) : 0);
const fmt = (n: number) => n.toLocaleString("en-US");

export default function ContextMeter({
  items,
  limit = 128000,
  title = "Token budget",
  defaultOpen = false,
  onOpenChange,
  onSelect,
  segments = 48,
  showRemaining = true,
  width = "100%",
  radius = 14,
  duration = 320,
  surfaceColor = "var(--bg-elevated)",
  color = "var(--text-primary)",
  className = "",
  style,
}: ContextMeterProps) {
  const [open, setOpen] = useState(defaultOpen);
  const [hover, setHover] = useState(-1);
  const [focused, setFocused] = useState(-1);
  const [pinned, setPinned] = useState(-1);
  const button = useRef<HTMLButtonElement | null>(null);
  const id = useId();
  const max = Math.max(1, amount(limit));
  const count = Math.max(16, Math.min(96, amount(segments)));
  const data = items.map((item, i) => ({
    ...item,
    tokens: amount(item.tokens),
    color: item.color ?? PALETTE[i % PALETTE.length],
  }));

  let total = 0;
  const ends = data.map((item) => {
    total += item.tokens;
    return total / max;
  });

  const current = hover >= 0 ? hover : focused >= 0 ? focused : pinned;
  const chosen = data[current];
  const percentage = (value: number) => {
    const pct = Math.round((value / max) * 100);
    return pct > 999 ? "999%+" : `${pct}%`;
  };
  const over = total > max;
  const pctText = percentage(chosen?.tokens ?? total);
  const reduce = useReducedMotion();
  const time = reduce ? 0 : Math.max(0, duration) / 1000;
  const spring = time
    ? ({ type: "spring", duration: time, bounce: 0 } as const)
    : ({ duration: 0 } as const);
  const fade = { duration: time * 0.55 };

  const reset = () => {
    setHover(-1);
    setFocused(-1);
    setPinned(-1);
    if (pinned !== -1) onSelect?.(null);
  };
  const toggle = () => {
    if (open) reset();
    setOpen(!open);
    onOpenChange?.(!open);
  };

  const headline = chosen?.label ?? title;
  const caption = chosen ? `${fmt(chosen.tokens)} tokens` : `${fmt(total)} / ${fmt(max)} tokens`;

  return (
    <div
      className={`context-meter ${className}`.trim()}
      style={
        {
          width,
          "--cm-ink": color,
          "--cm-bg": surfaceColor,
          "--cm-radius": `${radius}px`,
          ...style,
        } as CSSProperties
      }
      onKeyDown={(e) => {
        if (e.key === "Escape" && open) {
          e.preventDefault();
          toggle();
          button.current?.focus({ preventScroll: true });
        }
      }}
    >
      <div className="context-meter__panel">
        <button
          ref={button}
          type="button"
          className="context-meter__toggle"
          aria-expanded={open}
          aria-controls={id}
          onClick={toggle}
          aria-label={`${title}, ${fmt(total)} of ${fmt(max)} tokens used${over ? ", over limit" : ""}`}
        >
          <motion.span
            className="context-meter__dial"
            initial={false}
            animate={{ width: open ? 56 : 32, height: open ? 56 : 32 }}
            transition={spring}
            aria-hidden="true"
          >
            <svg viewBox="0 0 80 80" width="100%" height="100%">
              {Array.from({ length: count }, (_, i) => {
                const owner = ends.findIndex((end) => end > (i + 0.5) / count);
                const segment = data[owner];
                const lit = chosen && owner === current;
                return (
                  <g key={i} transform={`rotate(${(360 * i) / count} 40 40)`}>
                    <motion.line
                      x1="40"
                      y1="3"
                      x2="40"
                      y2="12"
                      stroke={segment?.color ?? "var(--cm-empty)"}
                      strokeWidth={Math.min(5, 138 / count)}
                      strokeLinecap="round"
                      initial={false}
                      animate={{ opacity: chosen && !lit ? 0.24 : 1, y2: lit ? 15 : open ? 12 : 14 }}
                      transition={{ duration: time * 0.5, delay: lit ? (time * 0.18 * i) / count : 0 }}
                    />
                  </g>
                );
              })}
            </svg>
            <motion.span
              className="context-meter__percent"
              initial={false}
              animate={{ opacity: open ? 1 : 0, scale: open ? 1 : 0.6 }}
              transition={spring}
            >
              {pctText}
            </motion.span>
          </motion.span>
          <span className="context-meter__reading">
            <span className="context-meter__name">
              {open ? headline : `${percentage(total)} used`}
            </span>
            <span className="context-meter__sub">{caption}</span>
          </span>
          <motion.span
            className="context-meter__chevron"
            initial={false}
            animate={{ rotate: open ? 180 : 0 }}
            transition={spring}
          >
            <HugeiconsIcon icon={ArrowDown01Icon} size={16} strokeWidth={1.85} aria-hidden="true" />
          </motion.span>
        </button>
        <motion.div
          className="context-meter__clip"
          aria-hidden={!open}
          id={id}
          initial={false}
          animate={{ gridTemplateRows: open ? "1fr" : "0fr", opacity: open ? 1 : 0 }}
          transition={{ ...spring, opacity: fade }}
          inert={!open || undefined}
        >
          <div className="context-meter__body">
            <div className="context-meter__list" onPointerLeave={() => setHover(-1)}>
              {data.map((item, i) => (
                <button
                  key={item.label}
                  type="button"
                  className="context-meter__row"
                  data-active={current === i ? "" : undefined}
                  aria-pressed={pinned === i}
                  onPointerMove={(e) => {
                    if (e.pointerType === "mouse") setHover(i);
                  }}
                  onFocus={(e) => {
                    if (e.currentTarget.matches(":focus-visible")) setFocused(i);
                  }}
                  onBlur={() => setFocused(-1)}
                  onClick={() => {
                    const next = pinned === i ? -1 : i;
                    setPinned(next);
                    onSelect?.(items[next] ?? null);
                  }}
                >
                  <span className="context-meter__swatch" style={{ background: item.color }} />
                  <span className="context-meter__item">{item.label}</span>
                  <span className="context-meter__bar">
                    <motion.span
                      initial={false}
                      animate={{
                        width: open ? `${Math.min(100, (item.tokens / max) * 100)}%` : "0%",
                        opacity: chosen && current !== i ? 0.45 : 1,
                      }}
                      className="context-meter__fill"
                      style={{ background: item.color }}
                      transition={{ ...spring, delay: open ? time * 0.045 * Math.min(i, 5) : 0 }}
                    />
                  </span>
                  <span className="context-meter__count">{fmt(item.tokens)}</span>
                </button>
              ))}
              {(!data.length || showRemaining || over) && (
                <div
                  className="context-meter__remaining"
                  onPointerEnter={() => setHover(-1)}
                >
                  <span>{over ? "Over limit" : "Available"}</span>
                  <span>{fmt(Math.abs(max - total))} tokens</span>
                </div>
              )}
            </div>
          </div>
        </motion.div>
      </div>
    </div>
  );
}
