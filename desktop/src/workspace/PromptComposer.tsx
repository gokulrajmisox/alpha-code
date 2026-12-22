import { useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open as openNativeDialog } from "@tauri-apps/plugin-dialog";
import {
  FileText,
  Gamepad2,
  Image as ImageIcon,
  Mic,
  MicOff,
  Paperclip,
  Play,
  Plus,
  Slash,
  Square,
  Terminal,
  X,
  Zap,
} from "lucide-react";
import { FileActionMenu } from "../components/chat/FileActionMenu";
import { useAppStore } from "../lib/app-store";
import { useDaemonStore } from "../lib/daemon-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import { useLayout } from "../lib/layout-store";
import type { VoiceCaptionEvent, VoiceEventPayload } from "../lib/types";
import { PerChatModelPicker } from "./PerChatModelPicker";

interface PromptComposerProps {
  isRunning: boolean;
  onStartPrompt: (text: string, attachments?: string[]) => Promise<void>;
  onStop: () => Promise<void>;
}

interface AttachedChip {
  path: string;
  name: string;
  isImage: boolean;
}

export function PromptComposer({ isRunning, onStartPrompt, onStop }: PromptComposerProps) {
  const { composerPrefill, setComposerPrefill, pushToast, activeProjectId } = useAppStore();
  const daemon = useDaemonStore();
  const { arcadeManualOpen, setArcadeManualOpen, openSettings } = useLayout();

  const [text, setText] = useState("");
  const [attachments, setAttachments] = useState<AttachedChip[]>([]);
  const [submitting, setSubmitting] = useState(false);
  const [toolsMenuOpen, setToolsMenuOpen] = useState(false);
  const [micActive, setMicActive] = useState(false);
  const [micLevel, setMicLevel] = useState(0);
  const [micError, setMicError] = useState<string | null>(null);
  const [partialCaption, setPartialCaption] = useState<string | null>(null);
  const [attMenu, setAttMenu] = useState<{ path: string; point: { x: number; y: number } } | null>(null);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const toolsWrapRef = useRef<HTMLDivElement | null>(null);
  const micActiveRef = useRef(micActive);
  micActiveRef.current = micActive;

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let active = true;
    const unlisteners: (() => void)[] = [];

    void listen<VoiceEventPayload & { live_mic?: boolean; stt_notice?: string }>(
      "alpha://voice-event",
      (ev) => {
        if (!active || !ev.payload) return;
        if (typeof ev.payload.level === "number") setMicLevel(ev.payload.level);
        if (ev.payload.state === "idle" && ev.payload.live_mic === false) {
          setMicActive(false);
          setMicLevel(0);
          setPartialCaption(null);
        } else if (ev.payload.state === "error" && ev.payload.error) {
          setMicActive(false);
          setMicLevel(0);
          setPartialCaption(null);
          setMicError(ev.payload.error);
        } else if (ev.payload.stt_notice && micActiveRef.current) {
          setPartialCaption(ev.payload.stt_notice);
        }
      }
    ).then((fn) => unlisteners.push(fn));

    void listen<VoiceCaptionEvent>("voice://caption", (ev) => {
      if (!active || !ev.payload || ev.payload.speaker !== "user" || !micActiveRef.current) return;
      const chunk = ev.payload.text.trim();
      if (!chunk) return;
      if (ev.payload.is_final) {
        setPartialCaption(null);
        setText((prev) => (prev.trim() ? `${prev.trim()} ${chunk}` : chunk));
      } else {
        setPartialCaption(chunk);
      }
    }).then((fn) => unlisteners.push(fn));

    return () => {
      active = false;
      for (const fn of unlisteners) fn();
      if (micActiveRef.current) {
        void alphaIpc.stopMic().catch(() => {});
      }
    };
  }, []);

  const handleToggleMic = async () => {
    if (!isTauriRuntime()) {
      pushToast({ tone: "info", title: "Live microphone requires the desktop app." });
      return;
    }
    if (micActive) {
      setMicActive(false);
      setMicLevel(0);
      setPartialCaption(null);
      await alphaIpc.stopMic().catch(() => {});
      return;
    }
    setMicError(null);
    try {
      await alphaIpc.startMic();
      setMicActive(true);
    } catch (err) {
      const msg = String(err);
      setMicActive(false);
      setMicError(msg);
      pushToast({ tone: "error", title: "Microphone unavailable", description: msg });
    }
  };

  // Auto-expand textarea naturally as the user types multi-line prompts (up to 200px).
  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(200, Math.max(48, el.scrollHeight))}px`;
  }, [text]);

  useEffect(() => {
    if (composerPrefill) {
      setText(composerPrefill);
      setComposerPrefill("");
      textareaRef.current?.focus();
    }
  }, [composerPrefill, setComposerPrefill]);

  useEffect(() => {
    if (!toolsMenuOpen) return;
    const onDown = (e: MouseEvent) => {
      if (toolsWrapRef.current && !toolsWrapRef.current.contains(e.target as Node)) {
        setToolsMenuOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setToolsMenuOpen(false);
    };
    window.addEventListener("mousedown", onDown);
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [toolsMenuOpen]);

  const slashMatches = useMemo(() => {
    const trimmed = text.trimStart();
    if (!trimmed.startsWith("/") || trimmed.includes(" ")) return [];
    const needle = trimmed.slice(1).toLowerCase();
    const defs = daemon.slashCommands.map((c) => ({
      cmd: `/${c.name}`,
      desc: c.description,
    }));
    const skills = daemon.skills.map((s) => ({
      cmd: `/skill ${s.name}`,
      desc: s.description || "Workspace/global skill",
    }));
    return [...defs, ...skills]
      .filter((item) => item.cmd.toLowerCase().includes(needle))
      .slice(0, 7);
  }, [text, daemon.slashCommands, daemon.skills]);

  const submit = async () => {
    const trimmed = text.trim();
    if ((!trimmed && attachments.length === 0) || submitting) return;
    setSubmitting(true);
    if (micActive) {
      setMicActive(false);
      setMicLevel(0);
      setPartialCaption(null);
      void alphaIpc.stopMic().catch(() => {});
    }
    const attachedPaths = attachments.map((a) => a.path);
    const payload =
      attachedPaths.length > 0 && trimmed
        ? `${trimmed}\n\n${attachedPaths.map((p) => `[attached: ${p}]`).join("\n")}`
        : trimmed || attachedPaths.map((p) => `[attached: ${p}]`).join("\n");
    setText("");
    setAttachments([]);
    try {
      await onStartPrompt(payload, attachedPaths);
    } finally {
      setSubmitting(false);
    }
  };

  const handleAttachFiles = async () => {
    if (!isTauriRuntime()) {
      pushToast({ tone: "info", title: "File picker requires the desktop app." });
      return;
    }
    try {
      const selected = await openNativeDialog({ multiple: true });
      const list = Array.isArray(selected) ? selected : typeof selected === "string" ? [selected] : [];
      if (list.length === 0) return;
      const stats = await alphaIpc.statAttachmentFiles(list).catch(() =>
        list.map((p) => ({
          path: p,
          name: p.split(/[/\\]/).pop() || p,
          is_image: /\.(png|jpe?g|webp|gif)$/i.test(p),
        }))
      );
      setAttachments((prev) => {
        const seen = new Set(prev.map((x) => x.path));
        const next = [...prev];
        for (const s of stats) {
          if (!seen.has(s.path)) {
            next.push({
              path: s.path,
              name: s.name,
              isImage: /\.(png|jpe?g|webp|gif|bmp|svg)$/i.test(s.path),
            });
          }
        }
        return next;
      });
    } catch (err) {
      pushToast({ tone: "error", title: "Attachment failed", description: String(err) });
    }
  };

  const handleCaptureImage = async () => {
    if (!isTauriRuntime()) {
      pushToast({ tone: "info", title: "Screenshot capture requires the desktop app." });
      return;
    }
    try {
      const cap = await alphaIpc.captureScreenshotAttachment();
      setAttachments((prev) => [...prev, { path: cap.path, name: cap.name, isImage: true }]);
      pushToast({ tone: "success", title: `Attached ${cap.name}` });
    } catch (err) {
      pushToast({ tone: "error", title: "Capture failed", description: String(err) });
    }
  };

  return (
    <div className="relative">
      {/* Live Slash Autocomplete */}
      {slashMatches.length > 0 && (
        <div className="swiss-popover absolute bottom-[calc(100%+6px)] left-0 right-0 z-30 max-h-56 overflow-y-auto p-1">
          {slashMatches.map((m) => (
            <button
              key={m.cmd}
              type="button"
              onClick={() => {
                setText(`${m.cmd} `);
                textareaRef.current?.focus();
              }}
              className="flex w-full items-center justify-between gap-3 px-3 py-1.5 text-left hover:bg-[var(--accent-soft)] cursor-pointer"
            >
              <span className="font-mono text-[12px] font-semibold text-[var(--accent)]">
                {m.cmd}
              </span>
              <span className="truncate text-[11.5px] text-[var(--text-secondary)]">{m.desc}</span>
            </button>
          ))}
        </div>
      )}

      {/* Clean Rectangular Architectural Composer */}
      <div className="rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-[0_2px_10px_rgba(17,17,17,0.05)] transition-colors hover:border-[var(--border-strong)] focus-within:border-[var(--accent)]">
        {attachments.length > 0 && (
          <div className="flex flex-wrap gap-1.5 border-b border-[var(--border-subtle)] px-4 py-2.5">
            {attachments.map((att) => (
              <span
                key={att.path}
                onContextMenu={(e) => {
                  e.preventDefault();
                  setAttMenu({ path: att.path, point: { x: e.clientX, y: e.clientY } });
                }}
                title={`${att.path} (right-click for file actions)`}
                className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-0.5 text-[11px] text-[var(--text-primary)]"
              >
                {att.isImage ? (
                  <ImageIcon className="h-3 w-3 text-[var(--accent)]" />
                ) : (
                  <FileText className="h-3 w-3 text-[var(--accent)]" />
                )}
                <button
                  type="button"
                  onClick={() => {
                    if (isTauriRuntime()) {
                      void alphaIpc.openFileInOs(activeProjectId, att.path).catch((err) =>
                        pushToast({ tone: "error", title: "Could not open file", description: String(err) })
                      );
                    }
                  }}
                  className="max-w-[150px] truncate font-mono hover:text-[var(--accent)] cursor-pointer"
                >
                  {att.name}
                </button>
                <button
                  type="button"
                  aria-label={`Remove ${att.name}`}
                  title={`Remove ${att.name}`}
                  onClick={() => setAttachments((prev) => prev.filter((x) => x.path !== att.path))}
                  className="text-[var(--text-secondary)] hover:text-[var(--error)] cursor-pointer"
                >
                  <X className="h-3 w-3" />
                </button>
              </span>
            ))}
            <FileActionMenu
              open={Boolean(attMenu)}
              anchorPoint={attMenu?.point ?? null}
              filePath={attMenu?.path ?? ""}
              projectId={activeProjectId}
              onClose={() => setAttMenu(null)}
              onNotify={(tone, title, description) => pushToast({ tone, title, description })}
            />
          </div>
        )}

        {(micActive || partialCaption) && (
          <div className="flex items-center gap-2 border-b border-[var(--border-subtle)] bg-[var(--accent-soft)]/50 px-4 py-1.5 text-[11.5px] text-[var(--accent)]">
            <span className="h-2 w-2 shrink-0 animate-pulse rounded-full bg-[var(--accent)]" />
            <span className="truncate font-medium">
              {partialCaption || "Listening for speech…"}
            </span>
          </div>
        )}

        <div className="px-4 pt-3.5 pb-2">
          <textarea
            ref={textareaRef}
            rows={2}
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !e.shiftKey) {
                e.preventDefault();
                void submit();
              }
            }}
            placeholder={
              isRunning
                ? "Queue a follow-up instruction…"
                : "Describe a task, inspect diffs, or type / for commands…"
            }
            className="max-h-44 min-h-[48px] w-full resize-none bg-transparent text-[13.5px] leading-[1.55] text-[var(--text-primary)] placeholder:text-[var(--text-secondary)] focus:outline-none"
          />
        </div>

        <div className="flex items-center justify-between gap-2 border-t border-[var(--border-subtle)] px-3 py-2.5">
          {/* Left: Attach + Compact '+' Tools Menu + Model Metadata */}
          <div className="flex min-w-0 items-center gap-1">
            <button
              type="button"
              onClick={() => void handleAttachFiles()}
              title="Attach files"
              aria-label="Attach files"
              className="btn-tertiary btn-icon shrink-0"
            >
              <Paperclip className="h-3.5 w-3.5" />
            </button>

            <div ref={toolsWrapRef} className="relative">
              <button
                type="button"
                onClick={() => setToolsMenuOpen((v) => !v)}
                aria-expanded={toolsMenuOpen}
                aria-label="Advanced prompt tools"
                title="Screenshot, slash commands, CLI connections, arcade"
                data-active={toolsMenuOpen}
                className="btn-tertiary btn-icon shrink-0"
              >
                <Plus className="h-3.5 w-3.5" />
              </button>

              {toolsMenuOpen && (
                <div className="swiss-popover absolute bottom-[calc(100%+6px)] left-0 z-40 w-64 p-1 text-[12px]">
                  <button
                    type="button"
                    onClick={() => {
                      setToolsMenuOpen(false);
                      void handleCaptureImage();
                    }}
                    className="flex w-full items-center gap-2.5 px-2.5 py-2 text-left text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                  >
                    <ImageIcon className="h-3.5 w-3.5 text-[var(--accent)]" />
                    <span>Attach Screenshot</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setToolsMenuOpen(false);
                      setText("/");
                      textareaRef.current?.focus();
                    }}
                    className="flex w-full items-center gap-2.5 px-2.5 py-2 text-left text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                  >
                    <Slash className="h-3.5 w-3.5 text-[var(--accent)]" />
                    <span>Slash Commands & Skills</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => {
                      setToolsMenuOpen(false);
                      openSettings("models");
                    }}
                    className="flex w-full items-center gap-2.5 px-2.5 py-2 text-left text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                  >
                    <Terminal className="h-3.5 w-3.5 text-[var(--accent)]" />
                    <span>CLI Connections (ChatGPT / agy / Claude / Copilot)</span>
                  </button>
                  <div className="my-1 border-t border-[var(--border-subtle)]" />
                  <button
                    type="button"
                    onClick={() => {
                      setToolsMenuOpen(false);
                      setArcadeManualOpen(!arcadeManualOpen);
                    }}
                    className="flex w-full items-center justify-between gap-2 px-2.5 py-2 text-left text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                  >
                    <span className="flex items-center gap-2.5">
                      <Gamepad2 className="h-3.5 w-3.5 text-[var(--accent)]" />
                      <span>Mini-Game Arcade</span>
                    </span>
                    <span className="font-mono text-[10px] uppercase text-[var(--text-secondary)]">
                      {arcadeManualOpen ? "On" : "Off"}
                    </span>
                  </button>
                </div>
              )}
            </div>

            <span aria-hidden="true" className="mx-0.5 h-4 w-px bg-[var(--border-subtle)]" />
            <PerChatModelPicker placement="up" anchorToParent />
          </div>

          {/* Right: Live Mic Toggle + Single Primary Action (Start / Stop) */}
          <div className="flex shrink-0 items-center gap-1.5">
            <button
              type="button"
              onClick={() => void handleToggleMic()}
              title={
                micError
                  ? `Microphone error: ${micError}`
                  : micActive
                    ? "Stop microphone"
                    : "Start live microphone"
              }
              aria-label={micActive ? "Stop microphone" : "Start microphone"}
              aria-pressed={micActive}
              className={`inline-flex h-8 items-center justify-center gap-1.5 rounded-full border px-2.5 transition-all cursor-pointer ${
                micError
                  ? "border-[var(--error)]/40 bg-[var(--error)]/10 text-[var(--error)]"
                  : micActive
                    ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)] ring-2 ring-[var(--accent)]/25"
                    : "border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--text-secondary)] hover:border-[var(--border-strong)] hover:text-[var(--text-primary)]"
              }`}
            >
              {micError ? <MicOff className="h-3.5 w-3.5" /> : <Mic className="h-3.5 w-3.5" />}
              {micActive && !micError && (
                <span className="flex h-3 items-center gap-[1.5px]" aria-hidden="true">
                  {[0.7, 1, 0.6].map((w, i) => (
                    <span
                      key={i}
                      className="w-[2px] rounded-full bg-[var(--accent)] transition-[height] duration-75"
                      style={{
                        height: `${Math.round(4 + Math.max(0.15, Math.min(1, micLevel)) * 9 * w)}px`,
                      }}
                    />
                  ))}
                </span>
              )}
            </button>

            {isRunning && daemon.activeDaemonSessionId && (
              <button
                type="button"
                onClick={() => void daemon.backgroundRunningTool()}
                className="btn-secondary btn-sm"
              >
                <Zap className="h-3.5 w-3.5" />
                Background
              </button>
            )}

            {isRunning ? (
              <>
                {text.trim() && (
                  <button
                    type="button"
                    onClick={() => void submit()}
                    className="btn-secondary btn-sm"
                  >
                    Queue
                  </button>
                )}
                <button
                  type="button"
                  onClick={() => void onStop()}
                  className="btn-primary btn-danger rounded-full px-4 transition-transform active:scale-95"
                >
                  <Square className="h-3 w-3 fill-current" />
                  Stop
                </button>
              </>
            ) : (
              <button
                type="button"
                disabled={(!text.trim() && attachments.length === 0) || submitting}
                onClick={() => void submit()}
                className="btn-primary rounded-full px-4 transition-transform active:scale-95"
              >
                <Play className="h-3 w-3 fill-current" />
                <span>Start</span>
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
