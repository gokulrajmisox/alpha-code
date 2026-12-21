import { useEffect, useMemo, useRef, useState } from "react";
import { open as openNativeDialog } from "@tauri-apps/plugin-dialog";
import {
  FileText,
  Gamepad2,
  Image as ImageIcon,
  Paperclip,
  Play,
  Plus,
  Slash,
  Square,
  Terminal,
  X,
  Zap,
} from "lucide-react";
import { useAppStore } from "../lib/app-store";
import { useDaemonStore } from "../lib/daemon-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import { useLayout } from "../lib/layout-store";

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
  const { composerPrefill, setComposerPrefill, settings, activeConversation, pushToast } =
    useAppStore();
  const daemon = useDaemonStore();
  const { arcadeManualOpen, setArcadeManualOpen, openSettings } = useLayout();

  const [text, setText] = useState("");
  const [attachments, setAttachments] = useState<AttachedChip[]>([]);
  const [submitting, setSubmitting] = useState(false);
  const [toolsMenuOpen, setToolsMenuOpen] = useState(false);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const toolsWrapRef = useRef<HTMLDivElement | null>(null);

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

  const activeModelName =
    (daemon.activeDaemonSessionId ? daemon.snapshot?.model : activeConversation?.model_id) ||
    settings?.default_model ||
    null;

  const submit = async () => {
    const trimmed = text.trim();
    if ((!trimmed && attachments.length === 0) || submitting) return;
    setSubmitting(true);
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
      <div className="swiss-input bg-[var(--bg-surface)]">
        {attachments.length > 0 && (
          <div className="flex flex-wrap gap-1.5 border-b border-[var(--border-subtle)] px-3.5 py-2">
            {attachments.map((att) => (
              <span
                key={att.path}
                className="inline-flex items-center gap-1.5 border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2 py-0.5 text-[11px] text-[var(--text-primary)]"
              >
                {att.isImage ? (
                  <ImageIcon className="h-3 w-3 text-[var(--accent)]" />
                ) : (
                  <FileText className="h-3 w-3 text-[var(--accent)]" />
                )}
                <span className="max-w-[150px] truncate font-mono">{att.name}</span>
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
          </div>
        )}

        <div className="px-3.5 pt-3 pb-1.5">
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

        <div className="flex items-center justify-between gap-2 border-t border-[var(--border-subtle)] px-2.5 py-2">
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

            {activeModelName && (
              <>
                <span aria-hidden="true" className="mx-1 h-4 w-px bg-[var(--border-subtle)]" />
                <span className="truncate font-mono text-[11px] text-[var(--text-secondary)]">
                  {activeModelName}
                </span>
              </>
            )}
          </div>

          {/* Right: Single Primary Action (Start / Stop) */}
          <div className="flex shrink-0 items-center gap-1.5">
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
                  className="btn-primary btn-danger"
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
                className="btn-primary"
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
