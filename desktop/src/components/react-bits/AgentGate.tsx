import { useState, useRef, useId, useLayoutEffect, type CSSProperties, type ReactNode } from "react";
import { motion, useReducedMotion, AnimatePresence } from "framer-motion";
import { HugeiconsIcon } from "@hugeicons/react";
import {
  Undo02Icon,
  Tick02Icon,
  Cancel01Icon,
  Clock01Icon,
  Chat01Icon,
} from "@hugeicons/core-free-icons";
import "./AgentGate.css";

export type AgentGateScope = "once" | "session";
export type AgentGateDecision = "allow" | "deny" | null;

export interface AgentGateProps {
  title?: string;
  description?: string;
  icon?: ReactNode;
  decision?: AgentGateDecision;
  defaultScope?: AgentGateScope;
  showScope?: boolean;
  reversible?: boolean;
  disabled?: boolean;
  onDecision?: (decision: AgentGateDecision, scope: AgentGateScope) => void;
  onScopeChange?: (scope: AgentGateScope) => void;
  width?: number | string;
  radius?: number;
  duration?: number;
  folderColor?: string;
  surfaceColor?: string;
  color?: string;
  className?: string;
  style?: CSSProperties;
}

const SCOPES: AgentGateScope[] = ["once", "session"];
const LABELS: Record<AgentGateScope, string> = {
  once: "Just once",
  session: "This session",
};

export default function AgentGate({
  title = "Read project files?",
  description = "An agent wants to access your workspace.",
  icon,
  decision: controlled,
  defaultScope = "once",
  showScope = true,
  reversible = true,
  disabled = false,
  onDecision,
  onScopeChange,
  width = 348,
  radius = 12,
  duration = 320,
  folderColor = "var(--text-secondary)",
  surfaceColor = "var(--bg-composer)",
  color = "var(--text-primary)",
  className = "",
  style,
}: AgentGateProps) {
  const [local, setLocal] = useState<AgentGateDecision>(null);
  const [selected, setSelected] = useState<AgentGateScope>(defaultScope);
  const decision = controlled === undefined ? local : controlled;
  const scope: AgentGateScope = showScope ? selected : "once";
  const settled = decision !== null;
  const allowed = decision === "allow";
  const group = useRef<HTMLDivElement | null>(null);
  const titleId = useId();
  const reduce = useReducedMotion();
  const time = reduce ? 0 : Math.max(duration, 0) / 1000;
  const spring = time
    ? ({ type: "spring", duration: time, bounce: 0.12 } as const)
    : ({ duration: 0 } as const);
  const fade = { duration: time * 0.55 };

  const choose = (next: AgentGateScope) => {
    if (disabled || next === scope) return;
    setSelected(next);
    onScopeChange?.(next);
  };

  const shouldFocus = useRef(false);
  useLayoutEffect(() => {
    if (!shouldFocus.current) return;
    shouldFocus.current = false;
    const el =
      group.current?.querySelector<HTMLElement>(
        settled ? '[aria-label="Undo decision"]' : '[aria-checked="true"],button[data-deny]'
      ) ?? group.current;
    el?.focus({ preventScroll: true });
  }, [settled]);

  const respond = (next: AgentGateDecision) => {
    if (disabled) return;
    shouldFocus.current = true;
    if (controlled === undefined) setLocal(next);
    onDecision?.(next, scope);
  };

  return (
    <div
      ref={group}
      className={`agent-gate ${className}`.trim()}
      role="group"
      tabIndex={-1}
      aria-labelledby={titleId}
      aria-busy={disabled || undefined}
      data-disabled={disabled ? "true" : undefined}
      style={
        {
          "--ag-bg": surfaceColor,
          "--ag-ink": color,
          "--ag-folder": folderColor,
          "--ag-radius": `${radius}px`,
          width,
          ...style,
        } as CSSProperties
      }
    >
      <div className="agent-gate__header">
        <div className="agent-gate__art" aria-hidden="true">
          {icon ?? (
            <motion.svg
              width="50"
              height="50"
              viewBox="0 0 52 52"
              initial={false}
              animate={{ rotate: settled ? 0 : -5 }}
              transition={spring}
            >
              <path
                fill="currentColor"
                opacity="0.72"
                d="M4 13a5 5 0 015-5h10c4 0 4 5 8 5h16a5 5 0 015 5v21a5 5 0 01-5 5H9a5 5 0 01-5-5Z"
              />
              <motion.g
                initial={false}
                animate={{
                  y: settled ? 2 : scope === "session" ? -5 : 0,
                  rotate: settled ? 0 : scope === "session" ? 7 : -3,
                }}
                transition={spring}
              >
                <rect x="8" y="16" width="36" height="24" rx="3" fill="var(--bg-active)" transform="rotate(-4 26 28)" />
                <rect x="10" y="15" width="33" height="23" rx="3" fill="var(--text-primary)" opacity="0.92" transform="rotate(5 26 27)" />
                <path d="M15 19h12m-12 3h19" stroke="var(--text-tertiary)" strokeLinecap="round" />
              </motion.g>
              <motion.path
                initial={false}
                animate={{ scaleY: settled ? 1.26 : scope === "session" ? 0.91 : 1 }}
                transition={spring}
                style={{ originY: 1 }}
                fill="currentColor"
                d="M3 25a4 4 0 014-4h13c4 0 4-3 8-3h17a4 4 0 014 4l-1.6 17a6 6 0 01-6 5H10.6a6 6 0 01-6-5Z"
              />
            </motion.svg>
          )}
          <AnimatePresence initial={false}>
            {settled && (
              <motion.span
                className="agent-gate__seal"
                style={{ background: allowed ? "var(--success)" : "var(--error)" }}
                initial={{ scale: 0 }}
                animate={{ scale: 1 }}
                exit={{ scale: 0 }}
                transition={spring}
              >
                <HugeiconsIcon
                  icon={allowed ? Tick02Icon : Cancel01Icon}
                  size={14}
                  strokeWidth={2.8}
                />
              </motion.span>
            )}
          </AnimatePresence>
        </div>
        <div className="agent-gate__copy" role="status" aria-atomic="true">
          <motion.div
            key={decision ?? "ask"}
            initial={reduce || !shouldFocus.current ? false : { opacity: 0, y: 4 }}
            animate={{ opacity: 1, y: 0 }}
            transition={fade}
          >
            <div className="agent-gate__title" id={titleId}>
              {settled ? (allowed ? "Access allowed" : "Access denied") : title}
            </div>
            <div className="agent-gate__description">
              {settled
                ? allowed
                  ? scope === "once"
                    ? "For this request only"
                    : "Until this session ends"
                  : "No access granted"
                : description}
            </div>
          </motion.div>
        </div>
        {settled && reversible && (
          <motion.button
            type="button"
            className="agent-gate__tap agent-gate__undo"
            aria-label="Undo decision"
            disabled={disabled}
            onClick={() => respond(null)}
            initial={{ opacity: 0, rotate: reduce ? 0 : 40 }}
            animate={{ opacity: 1, rotate: 0 }}
            transition={spring}
          >
            <HugeiconsIcon icon={Undo02Icon} size={18} strokeWidth={1.9} aria-hidden="true" />
          </motion.button>
        )}
      </div>
      <motion.div
        initial={false}
        animate={{ height: settled ? 0 : "auto", opacity: settled ? 0 : 1 }}
        transition={{ ...spring, opacity: fade }}
        className="agent-gate__clip"
        inert={settled || undefined}
      >
        {showScope && (
          <div role="radiogroup" aria-label="Access duration" className="agent-gate__switch">
            <motion.div
              className="agent-gate__selection"
              aria-hidden="true"
              initial={false}
              animate={{ x: scope === "once" ? "0%" : "100%" }}
              transition={spring}
            />
            {SCOPES.map((option) => (
              <button
                type="button"
                key={option}
                role="radio"
                className="agent-gate__tap agent-gate__option"
                data-scope={option}
                aria-checked={scope === option}
                disabled={disabled}
                tabIndex={scope === option ? 0 : -1}
                onClick={() => choose(option)}
                onKeyDown={(e) => {
                  if (!["ArrowRight", "ArrowLeft", "ArrowUp", "ArrowDown", "Home", "End"].includes(e.key)) {
                    return;
                  }
                  e.preventDefault();
                  const next: AgentGateScope =
                    e.key === "Home"
                      ? "once"
                      : e.key === "End"
                        ? "session"
                        : scope === "once"
                          ? "session"
                          : "once";
                  choose(next);
                  group.current?.querySelector<HTMLElement>(`[data-scope="${next}"]`)?.focus();
                }}
              >
                <HugeiconsIcon
                  icon={option === "once" ? Clock01Icon : Chat01Icon}
                  size={15}
                  strokeWidth={1.8}
                  aria-hidden="true"
                />
                {LABELS[option]}
              </button>
            ))}
          </div>
        )}
        <div className="agent-gate__actions">
          <button
            type="button"
            data-deny=""
            disabled={disabled}
            className="agent-gate__tap agent-gate__deny"
            onClick={() => respond("deny")}
          >
            Deny
          </button>
          <button
            type="button"
            disabled={disabled}
            className="agent-gate__tap agent-gate__allow"
            onClick={() => respond("allow")}
          >
            Allow
          </button>
        </div>
      </motion.div>
    </div>
  );
}
