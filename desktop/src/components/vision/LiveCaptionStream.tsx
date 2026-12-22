import { useEffect, useRef, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { History } from "lucide-react";

interface LiveCaptionStreamProps {
  text: string;
  speaking?: boolean;
  active?: boolean;
  isError?: boolean;
  onToggleHistory?: () => void;
  compact?: boolean;
}

/**
 * Synchronized live caption bubble shown beside the Alpha Pet.
 * Deduplicates consecutive identical lines, streams naturally, and auto-dismisses
 * after completion when idle.
 */
export function LiveCaptionStream({
  text,
  speaking = false,
  active = false,
  isError = false,
  onToggleHistory,
  compact = false,
}: LiveCaptionStreamProps) {
  const reduced = useReducedMotion();
  const [visible, setVisible] = useState(false);
  const [displayText, setDisplayText] = useState("");
  const lastRef = useRef("");
  const timerRef = useRef<number | null>(null);

  useEffect(() => {
    const clean = text.trim();
    if (!clean) {
      if (!active && !speaking) {
        setVisible(false);
      }
      return;
    }
    if (clean === lastRef.current && visible) {
      return;
    }
    lastRef.current = clean;
    setDisplayText(clean);
    setVisible(true);

    if (timerRef.current) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
    if (!active && !speaking && !isError) {
      timerRef.current = window.setTimeout(() => {
        setVisible(false);
      }, 6500);
    }
  }, [text, active, speaking, isError, visible]);

  useEffect(() => {
    return () => {
      if (timerRef.current) window.clearTimeout(timerRef.current);
    };
  }, []);

  const clipped =
    displayText.length > (compact ? 140 : 220)
      ? `${displayText.slice(0, compact ? 139 : 219).trimEnd()}…`
      : displayText;

  return (
    <AnimatePresence>
      {visible && clipped && (
        <motion.div
          role="status"
          aria-live="polite"
          initial={reduced ? false : { opacity: 0, y: 6, scale: 0.98 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={reduced ? undefined : { opacity: 0, y: -4, scale: 0.98 }}
          transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
          className={
            compact
              ? "max-w-[320px] rounded-xl border border-white/15 bg-[#0F172A]/85 px-3.5 py-2 text-[12.5px] leading-[1.45] text-white shadow-lg"
              : "max-w-[440px] rounded-xl border border-[var(--border)] bg-[var(--bg-surface)] px-4 py-2.5 text-[13.5px] leading-[1.5] text-[var(--text-primary)] shadow-[0_8px_24px_rgba(17,17,17,0.06)]"
          }
        >
          <div className="flex items-start gap-2.5">
            {speaking && (
              <span className="mt-1.5 flex shrink-0 items-end gap-[2px] h-3" aria-hidden="true">
                {[0, 1, 2].map((i) => (
                  <motion.span
                    key={i}
                    className="w-[2.5px] rounded-full bg-[#2563EB]"
                    animate={
                      reduced
                        ? { height: 6 }
                        : { height: [3, i === 1 ? 11 : 8, 4] }
                    }
                    transition={{
                      duration: 0.55,
                      repeat: Infinity,
                      delay: i * 0.1,
                      ease: "easeInOut",
                    }}
                  />
                ))}
              </span>
            )}
            <p
              className="min-w-0 flex-1 break-words"
              style={isError ? { color: "#DC2626" } : undefined}
            >
              {clipped}
            </p>
            {onToggleHistory && !compact && (
              <button
                type="button"
                onClick={onToggleHistory}
                title="Expand history"
                aria-label="Expand history"
                className="mt-0.5 shrink-0 rounded p-1 text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <History className="h-3.5 w-3.5" />
              </button>
            )}
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
