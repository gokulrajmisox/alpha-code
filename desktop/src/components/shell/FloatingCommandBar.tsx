import { useEffect, useRef, useState } from "react";
import { emit } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  ArrowUp,
  GripHorizontal,
  Maximize2,
  Mic,
  MicOff,
  Square,
  X,
} from "lucide-react";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type { VisionExecutionMode } from "../../lib/types";
import { cn } from "../../lib/utils";
import { AlphaVisionMark } from "../brand/AlphaMark";

const MODE_META: { id: VisionExecutionMode; label: string; hint: string }[] = [
  { id: "guide", label: "Guide", hint: "Observe and explain without moving your mouse" },
  { id: "dry_run", label: "Dry Run", hint: "Prepare a plan for review before acting" },
  { id: "act", label: "Act", hint: "Operate the desktop with safety confirmations" },
  { id: "background", label: "Background", hint: "Honest check for isolated non-foreground control" },
];

const BAR_POS_KEY = "alpha-command-bar-pos";
const BAR_MODE_KEY = "alpha-command-bar-mode";

interface FloatingCommandBarProps {
  standalone?: boolean;
  open?: boolean;
  onClose?: () => void;
  onExpandToDesktop?: () => void;
  defaultModel?: string;
}

type SpeechRecCtor = new () => {
  lang: string;
  interimResults: boolean;
  maxAlternatives: number;
  onresult: ((ev: { results: ArrayLike<ArrayLike<{ transcript: string }>> }) => void) | null;
  onerror: ((ev: { error?: string }) => void) | null;
  onend: (() => void) | null;
  start: () => void;
  stop: () => void;
};

function getSpeechCtor(): SpeechRecCtor | null {
  if (typeof window === "undefined") return null;
  const w = window as unknown as { SpeechRecognition?: SpeechRecCtor; webkitSpeechRecognition?: SpeechRecCtor };
  return w.SpeechRecognition ?? w.webkitSpeechRecognition ?? null;
}

export function FloatingCommandBar({
  standalone = false,
  open = true,
  onClose,
  onExpandToDesktop,
  defaultModel,
}: FloatingCommandBarProps) {
  const [input, setInput] = useState("");
  const [mode, setMode] = useState<VisionExecutionMode>(() => {
    try {
      const saved = window.localStorage.getItem(BAR_MODE_KEY) as VisionExecutionMode | null;
      if (saved && MODE_META.some((m) => m.id === saved)) return saved;
    } catch {
      // ignore
    }
    return "guide";
  });
  const [model, setModel] = useState(defaultModel || "default");
  const [running, setRunning] = useState(false);
  const [activityText, setActivityText] = useState("Ready — Ctrl+Shift+Space toggles this bar.");
  const [listening, setListening] = useState(false);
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
  const speechRef = useRef<InstanceType<SpeechRecCtor> | null>(null);
  const dragOriginRef = useRef<{ startX: number; startY: number; origX: number; origY: number } | null>(null);

  useEffect(() => {
    if (defaultModel) setModel(defaultModel);
  }, [defaultModel]);

  useEffect(() => {
    if (open) {
      window.setTimeout(() => inputRef.current?.focus(), 20);
    }
  }, [open]);

  useEffect(() => {
    try {
      window.localStorage.setItem(BAR_MODE_KEY, mode);
    } catch {
      // ignore
    }
  }, [mode]);

  const keyActionRef = useRef<{ running: boolean; stop: () => Promise<void>; dismiss: () => Promise<void> }>({
    running: false,
    stop: async () => {},
    dismiss: async () => {},
  });

  useEffect(() => {
    if (!open && !standalone) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        if (keyActionRef.current.running) {
          void keyActionRef.current.stop();
        } else {
          void keyActionRef.current.dismiss();
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, standalone]);

  const handleDismiss = async () => {
    speechRef.current?.stop();
    setListening(false);
    if (standalone && isTauriRuntime()) {
      try {
        await getCurrentWindow().hide();
      } catch {
        // ignore
      }
    } else {
      onClose?.();
    }
  };

  const handleStop = async () => {
    setRunning(false);
    setListening(false);
    speechRef.current?.stop();
    if (isTauriRuntime()) {
      try {
        await alphaIpc.voiceInterruptAll();
        setActivityText("Stopped immediately — voice, tasks, and desktop control halted.");
      } catch (err) {
        setActivityText(`Stop request failed: ${String(err)}`);
      }
    } else {
      setActivityText("Desktop bridge offline — no action running.");
    }
  };

  keyActionRef.current = { running, stop: handleStop, dismiss: handleDismiss };

  const handleExpand = async () => {
    if (standalone && isTauriRuntime()) {
      try {
        await emit("alpha://open-route", { route: "vision" });
        await getCurrentWindow().hide();
      } catch {
        // ignore
      }
    } else {
      onExpandToDesktop?.();
      onClose?.();
    }
  };

  const handleVoiceToggle = () => {
    if (listening) {
      speechRef.current?.stop();
      setListening(false);
      return;
    }
    const Ctor = getSpeechCtor();
    if (!Ctor) {
      setActivityText("Voice dictation unavailable in this runtime — type your command instead.");
      return;
    }
    try {
      const rec = new Ctor();
      rec.lang = navigator.language || "en-US";
      rec.interimResults = false;
      rec.maxAlternatives = 1;
      rec.onresult = (ev) => {
        const text = ev.results?.[0]?.[0]?.transcript?.trim();
        if (text) {
          setInput((prev) => (prev ? `${prev} ${text}` : text));
          setActivityText("Voice captured — review and press Enter.");
        }
      };
      rec.onerror = (ev) => {
        setActivityText(`Voice input unavailable (${ev.error ?? "permission denied"}).`);
        setListening(false);
      };
      rec.onend = () => setListening(false);
      speechRef.current = rec;
      setListening(true);
      setActivityText("Listening… speak your request now.");
      rec.start();
    } catch {
      setActivityText("Could not start microphone dictation.");
      setListening(false);
    }
  };

  const handleSubmit = async (e?: React.FormEvent) => {
    e?.preventDefault();
    const objective = input.trim();
    if (!objective || running) return;
    if (!isTauriRuntime()) {
      setActivityText("Offline preview: launch ALPHA CODE Desktop to run live voice & desktop commands.");
      return;
    }
    setRunning(true);
    setActivityText("Understanding command…");
    try {
      const outcome = await alphaIpc.voiceProcessTranscript(objective, mode, false);
      setActivityText(outcome.message);
      if (outcome.navigate_to && standalone) {
        await emit("alpha://open-route", { route: outcome.navigate_to });
      }
      if (!outcome.handled) {
        const res = await alphaIpc.visionRunMode(mode, objective, "primary");
        setActivityText(res.summary);
        if (standalone) {
          await emit("alpha://open-route", { route: "vision", result: res });
        }
      }
      setInput("");
    } catch (err) {
      setActivityText(`Could not complete request: ${String(err)}`);
    } finally {
      setRunning(false);
    }
  };

  const handleNativeDragStart = async () => {
    if (!standalone || !isTauriRuntime()) return;
    try {
      const win = getCurrentWindow();
      await win.startDragging();
      const outer = await win.outerPosition();
      await alphaIpc.setCommandBarPosition(outer.x, outer.y);
    } catch {
      // ignore
    }
  };

  const handleOverlayPointerDown = (e: React.PointerEvent) => {
    if (standalone) {
      void handleNativeDragStart();
      return;
    }
    dragOriginRef.current = {
      startX: e.clientX,
      startY: e.clientY,
      origX: pos.x,
      origY: pos.y,
    };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  };

  const handleOverlayPointerMove = (e: React.PointerEvent) => {
    if (standalone || !dragOriginRef.current) return;
    const dx = e.clientX - dragOriginRef.current.startX;
    const dy = e.clientY - dragOriginRef.current.startY;
    setPos({
      x: dragOriginRef.current.origX + dx,
      y: dragOriginRef.current.origY + dy,
    });
  };

  const handleOverlayPointerUp = () => {
    if (standalone || !dragOriginRef.current) return;
    dragOriginRef.current = null;
    try {
      window.localStorage.setItem(BAR_POS_KEY, JSON.stringify(pos));
    } catch {
      // ignore
    }
  };

  if (!open && !standalone) return null;

  const barContent = (
    <div
      role="dialog"
      aria-label="ALPHA VISION floating command bar"
      className={cn(
        "w-full border border-[var(--border)] bg-[var(--bg-composer)] text-[var(--text-body)]",
        standalone
          ? "flex h-screen flex-col justify-between px-4 py-3"
          : "max-w-[660px] rounded-[var(--radius-lg)] p-3.5"
      )}
      style={standalone ? undefined : { boxShadow: "var(--shadow-lg)" }}
    >
      {/* Top strip: Brand, drag handle, 4 mode pills, expand/close */}
      <div className="flex items-center justify-between gap-2 pb-2">
        <div
          className="flex min-w-0 items-center gap-2 cursor-grab active:cursor-grabbing select-none"
          onPointerDown={handleOverlayPointerDown}
          onPointerMove={handleOverlayPointerMove}
          onPointerUp={handleOverlayPointerUp}
          title="Drag to reposition command bar"
        >
          <GripHorizontal className="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
          <AlphaVisionMark size={16} />
          <span className="truncate font-mono text-[10.5px] text-[var(--text-secondary)]">
            {model}
          </span>
        </div>

        <div className="flex items-center gap-1" role="radiogroup" aria-label="Desktop execution mode">
          {MODE_META.map((m) => {
            const active = mode === m.id;
            return (
              <button
                key={m.id}
                type="button"
                role="radio"
                aria-checked={active}
                title={m.hint}
                onClick={() => setMode(m.id)}
                className={cn(
                  "rounded-[var(--radius-xs)] px-2 py-0.5 text-[11px] font-medium transition-colors cursor-pointer",
                  active
                    ? "bg-[var(--accent)] text-[var(--accent-ink)]"
                    : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                )}
              >
                {m.label}
              </button>
            );
          })}
        </div>

        <div className="flex items-center gap-0.5">
          <button
            type="button"
            onClick={() => void handleExpand()}
            aria-label="Open Desktop view"
            title="Expand to Desktop panel"
            className="flex h-6 w-6 items-center justify-center rounded-[var(--radius-xs)] text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            <Maximize2 className="h-3 w-3" aria-hidden="true" />
          </button>
          <button
            type="button"
            onClick={() => void handleDismiss()}
            aria-label="Hide command bar"
            title="Close (Esc)"
            className="flex h-6 w-6 items-center justify-center rounded-[var(--radius-xs)] text-[var(--text-tertiary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            <X className="h-3.5 w-3.5" aria-hidden="true" />
          </button>
        </div>
      </div>

      {/* Input row */}
      <form onSubmit={(e) => void handleSubmit(e)} className="flex items-center gap-2">
        <input
          ref={inputRef}
          value={input}
          onChange={(e) => setInput(e.target.value)}
          placeholder="Tell ALPHA what to look at or do on your desktop…"
          aria-label="Command bar instruction"
          className="h-9 flex-1 rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 text-[13px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] focus:border-[var(--accent)] focus:outline-none"
        />
        <button
          type="button"
          onClick={handleVoiceToggle}
          aria-label={listening ? "Stop voice input" : "Start voice input"}
          title={listening ? "Stop listening" : "Voice input"}
          className={cn(
            "flex h-9 w-9 shrink-0 items-center justify-center rounded-[var(--radius-sm)] border transition-colors cursor-pointer",
            listening
              ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]"
              : "border-[var(--border-subtle)] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
          )}
        >
          {listening ? <MicOff className="h-3.5 w-3.5" aria-hidden="true" /> : <Mic className="h-3.5 w-3.5" aria-hidden="true" />}
        </button>
        {running ? (
          <button
            type="button"
            onClick={() => void handleStop()}
            aria-label="Emergency stop"
            className="inline-flex h-9 shrink-0 items-center gap-1.5 rounded-[var(--radius-sm)] bg-[var(--bg-elevated)] border border-[var(--border)] px-3 text-[12px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
          >
            <Square className="h-3 w-3 fill-current text-[var(--error)]" aria-hidden="true" />
            Stop
          </button>
        ) : (
          <button
            type="submit"
            disabled={!input.trim()}
            aria-label="Run command"
            className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[var(--radius-sm)] bg-[var(--accent)] text-[var(--accent-ink)] hover:bg-[var(--accent-hover)] disabled:opacity-40 cursor-pointer transition-colors"
          >
            <ArrowUp className="h-4 w-4" aria-hidden="true" />
          </button>
        )}
      </form>

      {/* Compact plain-English status line */}
      <div className="mt-2 flex items-center justify-between gap-3 text-[11px] text-[var(--text-secondary)]">
        <span className="truncate">{activityText}</span>
        <span className="shrink-0 font-mono text-[10px] text-[var(--text-tertiary)]">
          Esc stops · Ctrl+Shift+Space
        </span>
      </div>
    </div>
  );

  if (standalone) return barContent;

  return (
    <div
      className="fixed inset-x-0 top-14 z-50 flex justify-center px-4 pointer-events-none"
      style={{ transform: `translate(${pos.x}px, ${pos.y}px)` }}
    >
      <div className="pointer-events-auto w-full max-w-[660px]">{barContent}</div>
    </div>
  );
}
