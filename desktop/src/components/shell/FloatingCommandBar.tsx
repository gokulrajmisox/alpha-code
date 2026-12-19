import { useCallback, useEffect, useRef, useState } from "react";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  ArrowUp,
  ChevronDown,
  ChevronUp,
  ExternalLink,
  Mic,
  MicOff,
  Pause,
  Play,
  Square,
  X,
} from "lucide-react";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type { VisionExecutionMode, VisionModeResult } from "../../lib/types";
import { cn } from "../../lib/utils";
import { AlphaVisionMark } from "../brand/AlphaMark";

const BAR_POS_KEY = "alpha-command-bar-pos";
const BAR_MODE_KEY = "alpha-command-bar-mode";

const MODE_LABELS: { id: VisionExecutionMode; label: string; hint: string }[] = [
  { id: "guide", label: "Guide", hint: "Read-only inspection" },
  { id: "dry_run", label: "Dry run", hint: "Plan first, touch nothing" },
  { id: "act", label: "Act", hint: "Run approved desktop actions" },
  { id: "background", label: "Background", hint: "Checks isolated support" },
];

type PillTone = "neutral" | "active" | "warning" | "success" | "error";

interface PillStep {
  id: string;
  label: string;
  status: "done" | "active" | "error" | "waiting";
  ts: string;
}

interface FloatingCommandBarProps {
  standalone?: boolean;
  open?: boolean;
  onClose?: () => void;
  onExpandToDesktop?: () => void;
  defaultModel?: string;
}

export function FloatingCommandBar({
  standalone = false,
  open = true,
  onClose,
  onExpandToDesktop,
  defaultModel,
}: FloatingCommandBarProps) {
  const reduced = useReducedMotion();
  const [expanded, setExpanded] = useState(false);
  const [input, setInput] = useState("");
  const [mode, setMode] = useState<VisionExecutionMode>(() => {
    try {
      const saved = window.localStorage.getItem(BAR_MODE_KEY) as VisionExecutionMode | null;
      if (saved && MODE_LABELS.some((m) => m.id === saved)) return saved;
    } catch {
      // ignore
    }
    return "guide";
  });
  const [running, setRunning] = useState(false);
  const [paused, setPaused] = useState(false);
  const [listening, setListening] = useState(false);
  const [taskTitle, setTaskTitle] = useState<string>("");
  const [statusText, setStatusText] = useState<string>("Ready");
  const [tone, setTone] = useState<PillTone>("neutral");
  const [steps, setSteps] = useState<PillStep[]>([]);
  const [messages, setMessages] = useState<{ id: string; role: "user" | "assistant"; text: string }[]>([]);
  const [lastResult, setLastResult] = useState<VisionModeResult | null>(null);
  const [pos, setPos] = useState<{ x: number; y: number }>(() => {
    try {
      const raw = window.localStorage.getItem(BAR_POS_KEY);
      if (raw) {
        const parsed = JSON.parse(raw) as { x: number; y: number };
        if (typeof parsed.x === "number" && typeof parsed.y === "number") return parsed;
      }
    } catch {
      // ignore
    }
    return { x: 0, y: 0 };
  });

  const inputRef = useRef<HTMLInputElement | null>(null);
  const followUpRef = useRef<HTMLInputElement | null>(null);
  const dragOriginRef = useRef<{ startX: number; startY: number; origX: number; origY: number } | null>(null);

  const pushStep = useCallback((label: string, status: PillStep["status"]) => {
    const ts = new Date().toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
    setSteps((prev) => {
      const finalized = prev.map((s) => (s.status === "active" && status !== "active" ? { ...s, status: "done" as const } : s));
      return [...finalized.slice(-7), { id: `${Date.now()}-${Math.random().toString(36).slice(2, 6)}`, label, status, ts }];
    });
  }, []);

  useEffect(() => {
    if (!standalone || !isTauriRuntime()) return;
    const targetHeight = expanded ? 460 : 62;
    void alphaIpc.resizeCommandBar(targetHeight).catch(() => {});
  }, [expanded, standalone]);

  useEffect(() => {
    if (!open && !standalone) return;
    const t = window.setTimeout(() => (expanded ? followUpRef.current : inputRef.current)?.focus(), 40);
    return () => window.clearTimeout(t);
  }, [open, expanded, standalone]);

  useEffect(() => {
    try {
      window.localStorage.setItem(BAR_MODE_KEY, mode);
    } catch {
      // ignore
    }
  }, [mode]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    void listen<{ kind?: string; payload?: { stage?: string; summary?: string; reason?: string } }>(
      "alpha://vision-event",
      (ev) => {
        const kind = ev.payload?.kind ?? "";
        const detail = ev.payload?.payload?.stage ?? ev.payload?.payload?.summary ?? ev.payload?.payload?.reason;
        if (kind === "observing") {
          setTone("active");
          setStatusText("Observing");
          pushStep(detail || "Observing desktop", "active");
        } else if (kind === "mode_started") {
          setTone("active");
          setStatusText("Working");
          pushStep("Understanding request", "active");
        } else if (kind === "grounding") {
          setTone("active");
          setStatusText("Locating");
          pushStep(detail || "Identifying elements", "active");
        } else if (kind === "thinking") {
          setTone("active");
          setStatusText("Thinking");
          pushStep(detail || "Analyzing screen", "active");
        } else if (kind === "emergency_stop") {
          setRunning(false);
          setPaused(false);
          setTone("error");
          setStatusText("Stopped");
          pushStep(detail || "Emergency stop activated", "error");
        } else if (kind === "mode_finished" || kind === "completed") {
          setTone("success");
          setStatusText("Done");
          pushStep("Completed", "done");
        } else if (kind === "error") {
          setTone("error");
          setStatusText("Error");
          pushStep(detail || "Execution error", "error");
        }
      }
    ).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, [pushStep]);

  const handleStop = useCallback(async () => {
    setRunning(false);
    setPaused(false);
    setListening(false);
    setTone("error");
    setStatusText("Stopped");
    if (isTauriRuntime()) {
      try {
        await alphaIpc.voiceInterruptAll();
        await alphaIpc.visionEmbeddedAction("stop", "Stopped from floating command pill");
        pushStep("Stopped immediately", "error");
      } catch (err) {
        pushStep(`Stop failed: ${String(err)}`, "error");
      }
    }
  }, [pushStep]);

  const handleDismiss = useCallback(async () => {
    if (standalone && isTauriRuntime()) {
      try {
        await getCurrentWindow().hide();
      } catch {
        // ignore
      }
    } else {
      onClose?.();
    }
  }, [onClose, standalone]);

  useEffect(() => {
    if (!open && !standalone) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        if (running) void handleStop();
        else if (expanded) setExpanded(false);
        else void handleDismiss();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [expanded, handleDismiss, handleStop, open, running, standalone]);

  const handlePauseResume = async () => {
    if (!isTauriRuntime()) return;
    const nextAction = paused ? "resume" : "pause";
    try {
      await alphaIpc.visionEmbeddedAction(nextAction);
      setPaused(!paused);
      setTone(!paused ? "warning" : "active");
      setStatusText(!paused ? "Paused" : "Working");
      pushStep(!paused ? "Paused by user" : "Resumed", !paused ? "waiting" : "active");
    } catch (err) {
      pushStep(String(err), "error");
    }
  };

  const handleVoiceToggle = async () => {
    if (!isTauriRuntime()) {
      setTone("warning");
      setStatusText("Voice offline");
      return;
    }
    if (listening) {
      setListening(false);
      setStatusText("Processing");
      try {
        const stopped = await alphaIpc.voiceStopRecording();
        if (stopped.transcript) {
          setInput(stopped.transcript);
          setTone("neutral");
          setStatusText("Ready");
          setExpanded(true);
          window.setTimeout(() => followUpRef.current?.focus(), 40);
        } else {
          setTone("warning");
          setStatusText(stopped.error ? "Mic unavailable" : "No speech");
        }
      } catch {
        setTone("error");
        setStatusText("Voice error");
      }
      return;
    }
    try {
      await alphaIpc.voiceStartRecording();
      setListening(true);
      setTone("active");
      setStatusText("Listening");
    } catch {
      setTone("warning");
      setStatusText("Mic unavailable");
    }
  };

  const handleSubmit = async (e?: React.FormEvent) => {
    e?.preventDefault();
    const text = input.trim();
    if (!text || running) return;
    setTaskTitle((prev) => prev || text);
    setMessages((prev) => [...prev, { id: `u-${Date.now()}`, role: "user", text }]);
    setInput("");
    setExpanded(true);

    if (!isTauriRuntime()) {
      setTone("warning");
      setStatusText("Offline");
      setMessages((prev) => [
        ...prev,
        { id: `a-${Date.now()}`, role: "assistant", text: "Desktop runtime is offline in browser preview." },
      ]);
      return;
    }

    setRunning(true);
    setPaused(false);
    setTone("active");
    setStatusText(mode === "dry_run" ? "Planning" : mode === "act" ? "Working" : "Observing");
    pushStep(`Understanding: ${text.slice(0, 48)}`, "active");
    try {
      const outcome = await alphaIpc.voiceProcessTranscript(text, mode, false);
      if (outcome.handled) {
        setMessages((prev) => [...prev, { id: `a-${Date.now()}`, role: "assistant", text: outcome.message }]);
        setTone("success");
        setStatusText("Done");
        pushStep("Completed", "done");
        if (outcome.navigate_to && standalone) {
          await emit("alpha://open-route", { route: outcome.navigate_to });
        }
      } else {
        const res = await alphaIpc.visionRunMode(mode, text, "primary");
        setLastResult(res);
        setMessages((prev) => [...prev, { id: `a-${Date.now()}`, role: "assistant", text: res.summary }]);
        setTone(
          res.status === "completed" || res.status === "plan_ready"
            ? "success"
            : res.status === "needs_approval" || res.status === "background_unavailable"
              ? "warning"
              : "error"
        );
        setStatusText(
          res.status === "plan_ready"
            ? "Review plan"
            : res.status === "needs_approval"
              ? "Waiting"
              : res.status === "completed"
                ? "Done"
                : "Stopped"
        );
        pushStep(
          res.status === "plan_ready"
            ? "Plan ready for approval"
            : res.status === "background_unavailable"
              ? "Background mode unavailable"
              : res.summary.slice(0, 64),
          res.status === "completed" || res.status === "plan_ready" ? "done" : "waiting"
        );
        if (standalone) {
          await emit("alpha://open-route", { route: "vision", result: res });
        }
      }
    } catch (err) {
      setTone("error");
      setStatusText("Error");
      setMessages((prev) => [...prev, { id: `a-${Date.now()}`, role: "assistant", text: String(err) }]);
      pushStep(String(err), "error");
    } finally {
      setRunning(false);
    }
  };

  const handleOpenFull = async () => {
    if (standalone && isTauriRuntime()) {
      await emit("alpha://open-route", { route: "vision" });
      await getCurrentWindow().hide();
    } else {
      onExpandToDesktop?.();
    }
  };

  const handleNativeDragStart = async () => {
    if (!standalone || !isTauriRuntime()) return;
    try {
      const win = getCurrentWindow();
      await win.startDragging();
      const p = await win.outerPosition();
      await alphaIpc.setCommandBarPosition(p.x, p.y);
    } catch {
      // ignore
    }
  };

  const handlePointerDownDrag = (e: React.PointerEvent) => {
    if (standalone) {
      void handleNativeDragStart();
      return;
    }
    dragOriginRef.current = { startX: e.clientX, startY: e.clientY, origX: pos.x, origY: pos.y };
    const onMove = (ev: PointerEvent) => {
      if (!dragOriginRef.current) return;
      const dx = ev.clientX - dragOriginRef.current.startX;
      const dy = ev.clientY - dragOriginRef.current.startY;
      setPos({
        x: Math.max(-320, Math.min(320, dragOriginRef.current.origX + dx)),
        y: Math.max(-16, Math.min(240, dragOriginRef.current.origY + dy)),
      });
    };
    const onUp = () => {
      dragOriginRef.current = null;
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      try {
        window.localStorage.setItem(BAR_POS_KEY, JSON.stringify(pos));
      } catch {
        // ignore
      }
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  };

  if (!open && !standalone) return null;

  const dotClass =
    tone === "error"
      ? "bg-[var(--error)]"
      : tone === "warning"
        ? "bg-[var(--warning)]"
        : tone === "success"
          ? "bg-[var(--success)]"
          : tone === "active"
            ? "bg-[var(--text-primary)] animate-pulse"
            : "bg-[var(--text-tertiary)]";

  return (
    <div
      className={cn(
        standalone ? "w-full h-full bg-transparent p-0" : "relative z-30 mx-auto w-full max-w-[640px]"
      )}
      style={!standalone && (pos.x !== 0 || pos.y !== 0) ? { transform: `translate(${pos.x}px, ${pos.y}px)` } : undefined}
    >
      <div
        role="region"
        aria-label="ALPHA VISION command pill"
        className="w-full overflow-hidden rounded-[24px] border border-[var(--border-strong)] bg-[#14161B] text-[var(--text-primary)]"
        style={{ boxShadow: "var(--shadow-lg)" }}
      >
        {/* STATE A: Compact Single-Row Floating Pill (48px tall, OpenSkydive proportions) */}
        <div className="flex h-[48px] items-center gap-2.5 pl-3 pr-2">
          <button
            type="button"
            onPointerDown={handlePointerDownDrag}
            aria-label="Drag command pill"
            title="Drag to reposition"
            className="flex h-6 w-3 shrink-0 items-center justify-center cursor-grab active:cursor-grabbing opacity-60 hover:opacity-100"
          >
            <span
              aria-hidden="true"
              className="block h-3.5 w-2"
              style={{
                backgroundImage: "radial-gradient(circle, currentColor 1.1px, transparent 1.6px)",
                backgroundSize: "4px 5px",
              }}
            />
          </button>

          <span className={cn("h-2 w-2 shrink-0 rounded-full", dotClass)} aria-hidden="true" />
          <AlphaVisionMark size={16} className="shrink-0 opacity-90" />

          <form onSubmit={(e) => void handleSubmit(e)} className="flex min-w-0 flex-1 items-center gap-2">
            {expanded ? (
              <span className="min-w-0 flex-1 truncate text-[13.5px] font-medium text-[var(--text-primary)]">
                {taskTitle || "ALPHA VISION"}
              </span>
            ) : (
              <input
                ref={inputRef}
                type="text"
                value={input}
                onChange={(e) => setInput(e.target.value)}
                placeholder={
                  listening
                    ? "Listening…"
                    : running
                      ? `${statusText} — type follow-up…`
                      : taskTitle
                        ? taskTitle
                        : "Ask ALPHA VISION or press mic…"
                }
                aria-label="ALPHA VISION command input"
                className="alpha-composer-input min-w-0 flex-1 bg-transparent text-[13.5px] font-normal text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)]"
              />
            )}
          </form>

          <span className="hidden shrink-0 font-mono text-[10.5px] text-[var(--text-tertiary)] sm:inline">
            {running || listening || tone !== "neutral" ? statusText : defaultModel ? defaultModel.slice(0, 14) : ""}
          </span>

          <div className="flex shrink-0 items-center gap-1">
            {running && (
              <>
                <button
                  type="button"
                  onClick={() => void handlePauseResume()}
                  aria-label={paused ? "Resume task" : "Pause task"}
                  className="inline-flex h-7 items-center gap-1 rounded-full border border-[var(--border)] px-2 text-[11px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                >
                  {paused ? <Play className="h-3 w-3" aria-hidden="true" /> : <Pause className="h-3 w-3" aria-hidden="true" />}
                </button>
                <button
                  type="button"
                  onClick={() => void handleStop()}
                  aria-label="Stop execution"
                  className="inline-flex h-7 items-center gap-1 rounded-full bg-[var(--error)] px-2.5 text-[11px] font-medium text-[var(--error-ink)] hover:opacity-90 cursor-pointer"
                >
                  <Square className="h-2.5 w-2.5 fill-current" aria-hidden="true" />
                  Stop
                </button>
              </>
            )}

            <button
              type="button"
              onClick={() => void handleVoiceToggle()}
              aria-label={listening ? "Stop listening" : "Voice input"}
              className={cn(
                "flex h-7 w-7 items-center justify-center rounded-full transition-colors cursor-pointer",
                listening
                  ? "bg-[var(--accent)] text-[var(--accent-ink)]"
                  : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              )}
            >
              {listening ? <MicOff className="h-3.5 w-3.5" aria-hidden="true" /> : <Mic className="h-3.5 w-3.5" aria-hidden="true" />}
            </button>

            <button
              type="button"
              onClick={() => setExpanded((v) => !v)}
              aria-expanded={expanded}
              aria-label={expanded ? "Collapse task panel" : "Expand task panel"}
              className="flex h-7 w-7 items-center justify-center rounded-full text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              {expanded ? <ChevronUp className="h-3.5 w-3.5" aria-hidden="true" /> : <ChevronDown className="h-3.5 w-3.5" aria-hidden="true" />}
            </button>

            {standalone && (
              <button
                type="button"
                onClick={() => void handleDismiss()}
                aria-label="Hide command bar"
                className="flex h-7 w-7 items-center justify-center rounded-full text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <X className="h-3.5 w-3.5" aria-hidden="true" />
              </button>
            )}
          </div>
        </div>

        {/* STATE B: Expanded Task Panel (compact, progressive disclosure) */}
        <AnimatePresence initial={false}>
          {expanded && (
            <motion.div
              initial={reduced ? false : { height: 0, opacity: 0 }}
              animate={{ height: "auto", opacity: 1 }}
              exit={reduced ? undefined : { height: 0, opacity: 0 }}
              transition={{ duration: 0.18, ease: [0.22, 1, 0.36, 1] }}
              className="overflow-hidden border-t border-[var(--border)] bg-[#101216]"
            >
              <div className="max-h-[380px] space-y-3 overflow-y-auto px-4 py-3 text-[12.5px]">
                {steps.length > 0 && (
                  <ol className="space-y-1.5 border-b border-[var(--border-subtle)] pb-2.5">
                    {steps.map((st) => (
                      <li key={st.id} className="flex items-center justify-between gap-2 text-[11.5px]">
                        <span className="flex items-center gap-2 min-w-0">
                          <span
                            aria-hidden="true"
                            className={cn(
                              "h-1.5 w-1.5 shrink-0 rounded-full",
                              st.status === "done"
                                ? "bg-[var(--success)]"
                                : st.status === "error"
                                  ? "bg-[var(--error)]"
                                  : st.status === "waiting"
                                    ? "bg-[var(--warning)]"
                                    : "bg-[var(--text-primary)] animate-pulse"
                            )}
                          />
                          <span className="truncate text-[var(--text-body)]">{st.label}</span>
                        </span>
                        <span className="shrink-0 font-mono text-[10px] text-[var(--text-tertiary)]">{st.ts}</span>
                      </li>
                    ))}
                  </ol>
                )}

                {messages.length === 0 ? (
                  <p className="py-2 text-[12px] text-[var(--text-tertiary)]">
                    Type or speak a task above. Responses, plan steps, and approvals appear right here.
                  </p>
                ) : (
                  <div className="space-y-2">
                    {messages.slice(-6).map((m) => (
                      <div key={m.id} className={cn("text-[12.5px] leading-[1.45]", m.role === "user" ? "text-[var(--text-primary)] font-medium" : "text-[var(--text-secondary)]")}>
                        <span className="mr-1.5 font-mono text-[10px] uppercase text-[var(--text-tertiary)]">
                          {m.role === "user" ? "You" : "Alpha"}
                        </span>
                        {m.text}
                      </div>
                    ))}
                  </div>
                )}

                {lastResult?.status === "plan_ready" && lastResult.plan && (
                  <div className="space-y-1.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] p-2.5 text-[11.5px]">
                    <p className="font-medium text-[var(--text-primary)]">Dry-run plan ready</p>
                    <ol className="space-y-1 text-[var(--text-secondary)]">
                      {lastResult.plan.steps.slice(0, 5).map((s) => (
                        <li key={s.index}>
                          {s.index}. {s.description}
                        </li>
                      ))}
                    </ol>
                  </div>
                )}

                <form onSubmit={(e) => void handleSubmit(e)} className="flex items-center gap-2 border-t border-[var(--border-subtle)] pt-2.5">
                  <div className="relative shrink-0">
                    <select
                      aria-label="Task mode"
                      value={mode}
                      onChange={(e) => setMode(e.target.value as VisionExecutionMode)}
                      className="h-7 rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-input)] pl-2 pr-6 text-[11px] text-[var(--text-primary)] cursor-pointer"
                    >
                      {MODE_LABELS.map((m) => (
                        <option key={m.id} value={m.id}>
                          {m.label}
                        </option>
                      ))}
                    </select>
                    <ChevronDown className="pointer-events-none absolute right-1.5 top-1/2 h-3 w-3 -translate-y-1/2 text-[var(--text-tertiary)]" aria-hidden="true" />
                  </div>
                  <input
                    ref={followUpRef}
                    type="text"
                    value={input}
                    onChange={(e) => setInput(e.target.value)}
                    placeholder="Send a follow-up…"
                    aria-label="Follow-up instruction"
                    className="alpha-composer-input h-7 min-w-0 flex-1 rounded-[var(--radius-xs)] border border-[var(--border-subtle)] bg-[var(--bg-input)] px-2.5 text-[12px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] focus:border-[var(--border-strong)]"
                  />
                  <button
                    type="submit"
                    disabled={running || !input.trim()}
                    aria-label="Send command"
                    className="flex h-7 w-7 shrink-0 items-center justify-center rounded-full bg-[var(--accent)] text-[var(--accent-ink)] disabled:opacity-40 cursor-pointer"
                  >
                    <ArrowUp className="h-3.5 w-3.5" aria-hidden="true" />
                  </button>
                  {standalone && (
                    <button
                      type="button"
                      onClick={() => void handleOpenFull()}
                      title="Open in ALPHA VISION"
                      aria-label="Open full view"
                      className="flex h-7 w-7 shrink-0 items-center justify-center rounded-full text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                    >
                      <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
                    </button>
                  )}
                </form>
              </div>
            </motion.div>
          )}
        </AnimatePresence>
      </div>
    </div>
  );
}
