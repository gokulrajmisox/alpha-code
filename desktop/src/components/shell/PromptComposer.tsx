import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { listen } from "@tauri-apps/api/event";
import { open as openNativeDialog } from "@tauri-apps/plugin-dialog";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import {
  ArrowUp,
  ArrowUpRight,
  Bot,
  Check,
  ChevronDown,
  Cpu,
  FolderGit2,
  FolderPlus,
  Image as ImageIcon,
  Mic,
  MicOff,
  Paperclip,
  Plus,
  Search,
  ShieldAlert,
  SlidersHorizontal,
  Square,
  X,
} from "lucide-react";
import { useAppStore } from "../../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type { ExecutionMode } from "../../lib/types";
import { cn, formatBytes } from "../../lib/utils";
import { Input, Kbd } from "../ui";
import "./PromptComposer.css";

export interface ComposerAttachment {
  path?: string;
  name: string;
  size: number;
  previewUrl?: string;
  isImage?: boolean;
}

const IMAGE_EXT = /\.(png|jpe?g|gif|webp|bmp|svg)$/i;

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

type PopoverId = "workspace" | "model" | "agent" | "mode" | "limits";

const MAX_ATTACHMENT_BYTES = 25 * 1024 * 1024;
const BLOCKED_EXT = /\.(exe|dll|so|dylib|msi|dmg|iso)$/i;

const MODE_OPTIONS: {
  id: ExecutionMode;
  label: string;
  summary: string;
  permission?: string;
}[] = [
  {
    id: "assist",
    label: "Assist",
    summary: "Drafts changes and checks with you before making impactful edits.",
  },
  {
    id: "review",
    label: "Plan",
    summary: "Produces a structured execution plan first and waits for confirmation.",
  },
  {
    id: "autonomous",
    label: "Autonomous",
    summary: "Dispatches tasks directly using the local `alpha run` runtime.",
    permission: "Requires compiled `alpha` binary and active workspace permissions.",
  },
];

interface PortalPopoverProps {
  open: boolean;
  anchorRef: React.RefObject<HTMLElement | null>;
  width: number;
  align?: "left" | "right";
  label: string;
  onClose: (restoreFocus?: boolean) => void;
  children: React.ReactNode;
}

function ComposerPopover({
  open,
  anchorRef,
  width,
  align = "left",
  label,
  onClose,
  children,
}: PortalPopoverProps) {
  const reduced = useReducedMotion();
  const panelRef = useRef<HTMLDivElement | null>(null);
  const [coords, setCoords] = useState<{ left: number; bottom: number; maxHeight: number }>({
    left: 16,
    bottom: 80,
    maxHeight: 360,
  });

  const reposition = useCallback(() => {
    const el = anchorRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const pad = 12;
    const effectiveWidth = Math.min(width, window.innerWidth - pad * 2);
    let left = align === "right" ? rect.right - effectiveWidth : rect.left;
    left = Math.max(pad, Math.min(left, window.innerWidth - effectiveWidth - pad));
    const spaceAbove = rect.top - 64; // leave top header clear
    const bottom = Math.max(pad, window.innerHeight - rect.top + 8);
    setCoords({
      left,
      bottom,
      maxHeight: Math.max(180, Math.min(380, spaceAbove)),
    });
  }, [anchorRef, width, align]);

  useLayoutEffect(() => {
    if (!open) return;
    reposition();
  }, [open, reposition]);

  useEffect(() => {
    if (!open) return;
    const onResize = () => reposition();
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
        const items = Array.from(
          panel.querySelectorAll<HTMLElement>(
            'button:not(:disabled), input:not(:disabled), [tabindex="0"]'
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
    window.addEventListener("scroll", onResize, true);
    window.addEventListener("keydown", onKey, true);
    return () => {
      window.removeEventListener("resize", onResize);
      window.removeEventListener("scroll", onResize, true);
      window.removeEventListener("keydown", onKey, true);
    };
  }, [open, onClose, reposition]);

  if (typeof document === "undefined") return null;

  return createPortal(
    <AnimatePresence>
      {open && (
        <>
          <div
            className="alpha-composer-popover-backdrop"
            onClick={() => onClose(false)}
            aria-hidden="true"
          />
          <motion.div
            ref={panelRef}
            role="dialog"
            aria-label={label}
            initial={reduced ? false : { opacity: 0, y: 6, scale: 0.985 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={reduced ? undefined : { opacity: 0, y: 4, scale: 0.985 }}
            transition={{ duration: 0.15, ease: [0.22, 1, 0.36, 1] }}
            className="alpha-composer-popover"
            style={{
              left: coords.left,
              bottom: coords.bottom,
              width: `min(${width}px, calc(100vw - 24px))`,
              maxHeight: coords.maxHeight,
              overflowY: "auto",
            }}
          >
            {children}
          </motion.div>
        </>
      )}
    </AnimatePresence>,
    document.body
  );
}

interface PromptComposerProps {
  prompt: string;
  onPromptChange: (value: string) => void;
  selectedProjectId: string;
  onProjectChange: (id: string) => void;
  selectedModel: string;
  onModelChange: (model: string) => void;
  mode: ExecutionMode;
  onModeChange: (mode: ExecutionMode) => void;
  attachments: ComposerAttachment[];
  onAttachmentsChange: React.Dispatch<React.SetStateAction<ComposerAttachment[]>>;
  submitting: boolean;
  activeTaskId: string | null;
  onSubmit: () => void;
  onStop: () => void;
  textareaRef: React.RefObject<HTMLTextAreaElement | null>;
}

export function PromptComposer({
  prompt,
  onPromptChange,
  selectedProjectId,
  onProjectChange,
  selectedModel,
  onModelChange,
  mode,
  onModeChange,
  attachments,
  onAttachmentsChange,
  submitting,
  activeTaskId,
  onSubmit,
  onStop,
  textareaRef,
}: PromptComposerProps) {
  const {
    projects,
    agents,
    selectedAgentId,
    setSelectedAgentId,
    overview,
    settings,
    refreshSettings,
    requestProjectsModal,
    openSettingsSection,
    setRoute,
    pushToast,
  } = useAppStore();

  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const workspaceBtnRef = useRef<HTMLButtonElement | null>(null);
  const modelBtnRef = useRef<HTMLButtonElement | null>(null);
  const agentBtnRef = useRef<HTMLButtonElement | null>(null);
  const modeBtnRef = useRef<HTMLButtonElement | null>(null);
  const limitsBtnRef = useRef<HTMLButtonElement | null>(null);

  const [focused, setFocused] = useState(false);
  const [dragging, setDragging] = useState(false);
  const [attachError, setAttachError] = useState<string | null>(null);
  const [openPopover, setOpenPopover] = useState<PopoverId | null>(null);
  const [modelQuery, setModelQuery] = useState("");
  const [listening, setListening] = useState(false);
  const [voiceLevel, setVoiceLevel] = useState(0);
  const [voiceCloudActive, setVoiceCloudActive] = useState(false);
  const [voiceStateLabel, setVoiceStateLabel] = useState<string | null>(null);
  const speechRef = useRef<InstanceType<SpeechRecCtor> | null>(null);
  const [maxAgents, setMaxAgents] = useState(settings?.swarm_max_concurrent_agents ?? 8);
  const [maxDepth, setMaxDepth] = useState(settings?.swarm_max_delegation_depth ?? 2);
  const [tokenBudget, setTokenBudget] = useState(settings?.swarm_default_token_budget ?? 200000);

  useEffect(() => {
    setMaxAgents(settings?.swarm_max_concurrent_agents ?? 8);
    setMaxDepth(settings?.swarm_max_delegation_depth ?? 2);
    setTokenBudget(settings?.swarm_default_token_budget ?? 200000);
  }, [
    settings?.swarm_max_concurrent_agents,
    settings?.swarm_max_delegation_depth,
    settings?.swarm_default_token_budget,
  ]);

  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(200, Math.max(52, el.scrollHeight))}px`;
  }, [prompt, textareaRef]);

  const closePopover = useCallback(
    (id: PopoverId, restoreFocus = false) => {
      setOpenPopover((curr) => (curr === id ? null : curr));
      if (restoreFocus) {
        const refMap: Record<PopoverId, React.RefObject<HTMLButtonElement | null>> = {
          workspace: workspaceBtnRef,
          model: modelBtnRef,
          agent: agentBtnRef,
          mode: modeBtnRef,
          limits: limitsBtnRef,
        };
        window.requestAnimationFrame(() => refMap[id].current?.focus({ preventScroll: true }));
      }
    },
    []
  );

  const togglePopover = (id: PopoverId) => {
    setModelQuery("");
    setOpenPopover((curr) => (curr === id ? null : id));
  };

  const activeProjects = useMemo(() => projects.filter((p) => !p.archived), [projects]);
  const selectedProject = activeProjects.find((p) => p.id === selectedProjectId) ?? null;

  const providerOptions = useMemo(() => {
    const list = settings?.providers ?? [];
    const q = modelQuery.trim().toLowerCase();
    if (!q) return list;
    return list.filter(
      (p) =>
        p.name.toLowerCase().includes(q) ||
        p.default_model.toLowerCase().includes(q) ||
        p.id.toLowerCase().includes(q)
    );
  }, [settings?.providers, modelQuery]);

  const selectedProvider = (settings?.providers ?? []).find(
    (p) => p.default_model === selectedModel || p.id === selectedModel
  );
  const modelLabel = selectedProvider
    ? selectedProvider.default_model || selectedProvider.name
    : selectedModel || "Default model";

  const liveAgents = agents?.agents ?? [];
  const selectedAgent = liveAgents.find((a) => a.id === selectedAgentId) ?? null;
  const agentLabel = selectedAgent ? selectedAgent.label : "Auto";

  const activeMode = MODE_OPTIONS.find((m) => m.id === mode) ?? MODE_OPTIONS[0];
  const hasAnyProvider = (settings?.providers ?? []).some((p) => p.configured || p.local);
  const runtimeReady = isTauriRuntime() && (Boolean(overview?.alpha_binary_path) || hasAnyProvider);
  const canSubmit = Boolean(prompt.trim()) && runtimeReady && !submitting;

  const disabledReason = !isTauriRuntime()
    ? "Desktop bridge offline — launch via Tauri to dispatch tasks."
    : !runtimeReady
      ? "Configure a provider key in Settings, start Ollama, or build `alpha` to dispatch tasks."
      : null;

  const handlePickAttachments = async () => {
    setAttachError(null);
    if (!isTauriRuntime()) {
      fileInputRef.current?.click();
      return;
    }
    try {
      const picked = await openNativeDialog({
        multiple: true,
        directory: false,
        title: "Attach files",
      });
      if (!picked) return; // User cancelled dialog — no error.
      const paths = Array.isArray(picked) ? picked : [picked];
      if (paths.length === 0) return;
      const validated = await alphaIpc.statAttachmentFiles(paths);
      if (validated.length > 0) {
        const enriched: ComposerAttachment[] = validated.map((v) => ({
          ...v,
          isImage: IMAGE_EXT.test(v.name),
        }));
        onAttachmentsChange((prev) => {
          const seen = new Set(prev.map((p) => p.path ?? p.name));
          return [
            ...prev,
            ...enriched.filter((n) => !seen.has(n.path ?? n.name)),
          ];
        });
        pushToast({
          title: `Attached ${validated.length} file${validated.length === 1 ? "" : "s"}`,
          description: validated.map((n) => n.name).join(", "),
          tone: "info",
        });
      }
    } catch (err) {
      setAttachError(String(err));
      pushToast({
        title: "Could not attach file",
        description: String(err),
        tone: "error",
      });
    }
  };

  const addFiles = (files: FileList | File[]) => {
    setAttachError(null);
    const list = Array.from(files);
    const next: ComposerAttachment[] = [];
    for (const f of list) {
      if (BLOCKED_EXT.test(f.name)) {
        setAttachError(`Unsupported binary file type: ${f.name}`);
        continue;
      }
      if (f.size > MAX_ATTACHMENT_BYTES) {
        setAttachError(`${f.name} exceeds 25 MB limit.`);
        continue;
      }
      const maybePath = (f as File & { path?: string }).path;
      const isImage = f.type.startsWith("image/") || IMAGE_EXT.test(f.name);
      const previewUrl = isImage ? URL.createObjectURL(f) : undefined;
      next.push({ path: maybePath, name: f.name, size: f.size, isImage, previewUrl });
    }
    if (next.length > 0) {
      onAttachmentsChange((prev) => {
        const seen = new Set(prev.map((p) => p.path ?? p.name));
        return [...prev, ...next.filter((n) => !seen.has(n.path ?? n.name))];
      });
      pushToast({
        title: `Attached ${next.length} file${next.length === 1 ? "" : "s"}`,
        description: next.map((n) => n.name).join(", "),
        tone: "info",
      });
    }
  };

  const handleDrop = (e: React.DragEvent<HTMLFormElement>) => {
    e.preventDefault();
    setDragging(false);
    if (e.dataTransfer.files?.length) addFiles(e.dataTransfer.files);
  };

  const handlePaste = (e: React.ClipboardEvent<HTMLTextAreaElement>) => {
    const items = e.clipboardData?.items;
    if (!items) return;
    const files: File[] = [];
    for (let i = 0; i < items.length; i += 1) {
      const it = items[i];
      if (it.kind === "file") {
        const f = it.getAsFile();
        if (f) files.push(f);
      }
    }
    if (files.length > 0) {
      addFiles(files);
    }
  };

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlistenVoice: (() => void) | null = null;
    let unlistenPtt: (() => void) | null = null;
    void listen<{ state?: string; level?: number; speech_ended?: boolean; error?: string }>(
      "alpha://voice-event",
      (ev) => {
        if (typeof ev.payload?.level === "number") setVoiceLevel(ev.payload.level);
        if (ev.payload?.error) {
          setListening(false);
          setVoiceStateLabel(null);
          pushToast({ title: "Voice error", description: ev.payload.error, tone: "warning" });
        }
      }
    ).then((fn) => {
      unlistenVoice = fn;
    });
    void listen("alpha://voice-ptt-triggered", () => {
      void handleVoiceToggle();
    }).then((fn) => {
      unlistenPtt = fn;
    });
    return () => {
      unlistenVoice?.();
      unlistenPtt?.();
    };
  });

  const handleCancelVoice = async () => {
    speechRef.current?.stop();
    setListening(false);
    setVoiceLevel(0);
    setVoiceStateLabel(null);
    if (isTauriRuntime()) {
      await alphaIpc.voiceCancelRecording().catch(() => {});
    }
  };

  const handleVoiceToggle = async () => {
    if (listening) {
      speechRef.current?.stop();
      setListening(false);
      setVoiceLevel(0);
      if (isTauriRuntime()) {
        setVoiceStateLabel("Transcribing…");
        try {
          const stopped = await alphaIpc.voiceStopRecording();
          setVoiceStateLabel(null);
          if (stopped.transcript) {
            onPromptChange(prompt ? `${prompt} ${stopped.transcript}` : stopped.transcript);
            textareaRef.current?.focus();
          } else if (stopped.error) {
            pushToast({ title: "Transcription unavailable", description: stopped.error, tone: "warning" });
          }
        } catch (err) {
          setVoiceStateLabel(null);
          pushToast({ title: "Voice error", description: String(err), tone: "error" });
        }
      }
      return;
    }

    if (isTauriRuntime()) {
      try {
        const vs = await alphaIpc.voiceGetStatus();
        setVoiceCloudActive(Boolean(vs?.cloud_stt_active));
        if (vs && vs.settings.stt_engine !== "web_speech") {
          await alphaIpc.voiceStartRecording();
          setListening(true);
          setVoiceStateLabel("Listening — click mic again or press Esc");
          return;
        }
      } catch (err) {
        pushToast({ title: "Microphone unavailable", description: String(err), tone: "warning" });
        return;
      }
    }

    const Ctor = getSpeechCtor();
    if (!Ctor) {
      pushToast({
        title: "Voice input unavailable",
        description: "Configure whisper-cli in Settings → Voice or use a Web Speech-enabled runtime.",
        tone: "warning",
      });
      return;
    }
    try {
      const rec = new Ctor();
      rec.lang = navigator.language || "en-US";
      rec.interimResults = false;
      rec.maxAlternatives = 1;
      rec.onresult = (ev) => {
        const transcript = ev.results?.[0]?.[0]?.transcript?.trim();
        if (transcript) {
          onPromptChange(prompt ? `${prompt} ${transcript}` : transcript);
          textareaRef.current?.focus();
        }
      };
      rec.onerror = (ev) => {
        pushToast({
          title: "Voice dictation stopped",
          description: ev.error ? `Reason: ${ev.error}` : "Microphone permission unavailable.",
          tone: "warning",
        });
        setListening(false);
        setVoiceStateLabel(null);
      };
      rec.onend = () => {
        setListening(false);
        setVoiceStateLabel(null);
      };
      speechRef.current = rec;
      setListening(true);
      setVoiceStateLabel("Dictating into composer…");
      rec.start();
    } catch {
      pushToast({ title: "Could not start microphone", tone: "warning" });
      setListening(false);
    }
  };

  const saveAgentConfig = async () => {
    try {
      await alphaIpc.saveSettings({
        swarm_max_concurrent_agents: Math.max(1, Math.min(64, maxAgents)),
        swarm_max_delegation_depth: Math.max(1, Math.min(5, maxDepth)),
        swarm_default_token_budget: Math.max(10000, tokenBudget),
      });
      await refreshSettings();
      closePopover("limits", true);
      pushToast({ title: "Agent & context limits saved", tone: "success" });
    } catch (err) {
      pushToast({
        title: "Cannot save limits offline",
        description: String(err),
        tone: "warning",
      });
    }
  };

  return (
    <div className="alpha-composer-shell">
      <div className="alpha-composer-container">
        <form
          onSubmit={(e) => {
            e.preventDefault();
            if (canSubmit) onSubmit();
          }}
          onDragOver={(e) => {
            e.preventDefault();
            if (!dragging) setDragging(true);
          }}
          onDragLeave={(e) => {
            if (!e.currentTarget.contains(e.relatedTarget as Node | null)) {
              setDragging(false);
            }
          }}
          onDrop={handleDrop}
          data-focused={focused ? "true" : "false"}
          data-dragging={dragging ? "true" : "false"}
          className="alpha-composer-card"
        >
          {dragging && (
            <div className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center rounded-[var(--radius-xl)] bg-[var(--accent-soft)]">
              <span className="font-mono text-[12px] text-[var(--text-primary)]">
                Drop files to attach (max 25 MB)
              </span>
            </div>
          )}

          {/* Region 1: Attachments & Validation */}
          {attachments.length > 0 && (
            <div className="alpha-composer-attachments">
              {attachments.map((file) => (
                <span
                  key={file.path ?? file.name}
                  title={file.path ?? file.name}
                  className="inline-flex items-center gap-1.5 rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-elevated)] px-2 py-0.5 font-mono text-[11px] text-[var(--text-body)]"
                >
                  {file.previewUrl ? (
                    <img
                      src={file.previewUrl}
                      alt=""
                      className="h-4 w-4 rounded-[2px] object-cover"
                    />
                  ) : file.isImage ? (
                    <ImageIcon className="h-3 w-3 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
                  ) : null}
                  <span className="max-w-[180px] truncate">{file.name}</span>
                  <span className="text-[10px] text-[var(--text-tertiary)]">
                    {formatBytes(file.size)}
                  </span>
                  <button
                    type="button"
                    aria-label={`Remove ${file.name}`}
                    onClick={() =>
                      onAttachmentsChange((prev) =>
                        prev.filter((f) => (f.path ?? f.name) !== (file.path ?? file.name))
                      )
                    }
                    className="text-[var(--text-tertiary)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    <X className="h-3 w-3" aria-hidden="true" />
                  </button>
                </span>
              ))}
            </div>
          )}

          {attachError && (
            <p role="alert" className="alpha-composer-error">
              {attachError}
            </p>
          )}

          {(listening || voiceStateLabel) && (
            <div className="alpha-composer-voice-strip" role="status" aria-live="polite">
              <div className="flex items-center gap-2.5 min-w-0">
                <span className="alpha-voice-bars" aria-hidden="true">
                  {[0.5, 0.9, 1.0, 0.75, 0.45].map((scale, i) => (
                    <span
                      key={i}
                      className="alpha-voice-bar"
                      style={{ height: `${Math.max(4, Math.round((listening ? Math.max(0.25, voiceLevel) : 0.2) * 14 * scale))}px` }}
                    />
                  ))}
                </span>
                <span className="truncate">{voiceStateLabel ?? "Listening…"}</span>
                {voiceCloudActive && (
                  <span className="shrink-0 rounded border border-[var(--border)] px-1.5 py-0.5 font-mono text-[10px] text-[var(--text-secondary)]">
                    Cloud STT
                  </span>
                )}
              </div>
              <button
                type="button"
                onClick={() => void handleCancelVoice()}
                className="shrink-0 rounded px-2 py-0.5 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                Cancel
              </button>
            </div>
          )}

          {/* Region 2: Dedicated Input Area (zero overlapping buttons) */}
          <div className="alpha-composer-input-region">
            <textarea
              ref={textareaRef}
              value={prompt}
              onFocus={() => setFocused(true)}
              onBlur={() => setFocused(false)}
              onPaste={handlePaste}
              onChange={(e) => onPromptChange(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
                  e.preventDefault();
                  if (canSubmit) onSubmit();
                } else if (e.key === "Escape") {
                  if (listening) {
                    e.preventDefault();
                    void handleCancelVoice();
                  } else if (openPopover) {
                    e.preventDefault();
                    closePopover(openPopover, false);
                  } else {
                    e.currentTarget.blur();
                  }
                }
              }}
              rows={2}
              placeholder="Describe a change, paste an issue, or ask about your workspace…"
              aria-label="Command prompt"
              className="alpha-composer-textarea"
            />
          </div>

          {/* Region 3: Separate Bottom Toolbar */}
          <div className="alpha-composer-toolbar" role="toolbar" aria-label="Prompt controls">
            {/* LEFT: Attachment, Workspace, Context/Limits */}
            <div className="alpha-composer-group alpha-composer-group--left">
              <input
                ref={fileInputRef}
                type="file"
                multiple
                className="hidden"
                onChange={(e) => {
                  if (e.target.files?.length) addFiles(e.target.files);
                  e.target.value = "";
                }}
              />
              <button
                type="button"
                onClick={() => void handlePickAttachments()}
                aria-label="Attach files or images"
                title={isTauriRuntime() ? "Attach files or images (native picker)" : "Attach files or images (or drag and drop)"}
                className="alpha-composer-trigger alpha-composer-trigger--icon"
              >
                <Paperclip className="h-3.5 w-3.5" aria-hidden="true" />
              </button>

              <button
                type="button"
                onClick={() => void handleVoiceToggle()}
                aria-label={listening ? "Stop voice input" : "Start voice input"}
                title={listening ? "Listening — click to stop" : "Voice dictation / Push-to-Talk (Ctrl+Alt+Space)"}
                data-active={listening ? "true" : "false"}
                className={cn(
                  "alpha-composer-trigger alpha-composer-trigger--icon",
                  listening && "bg-[var(--bg-active)] text-[var(--text-primary)]"
                )}
              >
                {listening ? (
                  <MicOff className="h-3.5 w-3.5" aria-hidden="true" />
                ) : (
                  <Mic className="h-3.5 w-3.5" aria-hidden="true" />
                )}
              </button>

              <button
                ref={workspaceBtnRef}
                type="button"
                onClick={() => togglePopover("workspace")}
                aria-label="Select workspace"
                aria-expanded={openPopover === "workspace"}
                aria-haspopup="dialog"
                className="alpha-composer-trigger"
              >
                <FolderGit2 className="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
                <span className="truncate">{selectedProject ? selectedProject.name : "No workspace"}</span>
                <ChevronDown className="h-3 w-3 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
              </button>

              <button
                ref={limitsBtnRef}
                type="button"
                onClick={() => togglePopover("limits")}
                aria-label="Agent and context limits"
                aria-expanded={openPopover === "limits"}
                aria-haspopup="dialog"
                title={`Max ${maxAgents} agents · depth ${maxDepth} · ${Math.round(tokenBudget / 1000)}k token budget`}
                className="alpha-composer-trigger alpha-composer-trigger--mono"
              >
                <SlidersHorizontal className="h-3 w-3 shrink-0" aria-hidden="true" />
                <span>{maxAgents}x</span>
              </button>
            </div>

            {/* RIGHT: Model, Agent, Mode, Primary Submit */}
            <div className="alpha-composer-group alpha-composer-group--right">
              <button
                ref={modelBtnRef}
                type="button"
                onClick={() => togglePopover("model")}
                aria-label="Select model"
                aria-expanded={openPopover === "model"}
                aria-haspopup="dialog"
                className="alpha-composer-trigger"
              >
                <Cpu className="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
                <span className="truncate">{modelLabel}</span>
                <ChevronDown className="h-3 w-3 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
              </button>

              {settings?.advanced_mode && (
                <button
                  ref={agentBtnRef}
                  type="button"
                  onClick={() => togglePopover("agent")}
                  aria-label="Select agent"
                  aria-expanded={openPopover === "agent"}
                  aria-haspopup="dialog"
                  className="alpha-composer-trigger"
                >
                  <Bot className="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
                  <span className="truncate">{agentLabel}</span>
                  <ChevronDown className="h-3 w-3 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
                </button>
              )}

              <button
                ref={modeBtnRef}
                type="button"
                onClick={() => togglePopover("mode")}
                aria-label="Execution mode"
                aria-expanded={openPopover === "mode"}
                aria-haspopup="dialog"
                className="alpha-composer-trigger"
              >
                <span>{activeMode.label}</span>
                <ChevronDown className="h-3 w-3 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
              </button>

              <span className="alpha-composer-divider hidden sm:block" aria-hidden="true" />

              {submitting || activeTaskId ? (
                <button
                  type="button"
                  onClick={onStop}
                  aria-label="Stop running task"
                  title="Stop"
                  className="alpha-composer-stop"
                >
                  <Square className="h-2.5 w-2.5 fill-current" aria-hidden="true" />
                  <span>Stop</span>
                </button>
              ) : (
                <button
                  type="submit"
                  disabled={!canSubmit}
                  aria-label="Submit prompt"
                  title={disabledReason ?? "Send (Enter)"}
                  className="alpha-composer-run"
                >
                  <ArrowUp className="h-4 w-4" aria-hidden="true" />
                </button>
              )}
            </div>
          </div>
        </form>

        {/* Quiet status / shortcut footer outside card (never overlaps controls) */}
        <div className="alpha-composer-hint-bar">
          <span className="min-w-0 truncate">
            {disabledReason ? disabledReason : selectedProject ? selectedProject.path : "Local-first execution · zero fake activity"}
          </span>
          <span className="hidden shrink-0 items-center gap-1 sm:inline-flex">
            <Kbd>↵</Kbd>
            <span>run</span>
            <span className="mx-0.5 opacity-50">·</span>
            <Kbd>⇧↵</Kbd>
            <span>line</span>
          </span>
        </div>
      </div>

      {/* PORTAL POPOVER: Workspace */}
      <ComposerPopover
        open={openPopover === "workspace"}
        anchorRef={workspaceBtnRef}
        width={280}
        align="left"
        label="Workspace selector"
        onClose={(restore) => closePopover("workspace", restore)}
      >
        <div className="p-2">
          <div className="mb-1.5 flex items-center justify-between border-b border-[var(--border-subtle)] px-2 pb-1.5">
            <span className="type-eyebrow">Workspace</span>
            <span className="font-mono text-[10.5px] text-[var(--text-tertiary)]">
              {activeProjects.length} indexed
            </span>
          </div>
          <button
            type="button"
            onClick={() => {
              onProjectChange("");
              closePopover("workspace", true);
            }}
            className={cn(
              "flex w-full items-center justify-between gap-2 rounded-[var(--radius-sm)] px-2 py-1.5 text-left text-[12px] hover:bg-[var(--bg-hover)] cursor-pointer",
              !selectedProjectId ? "bg-[var(--bg-elevated)] font-medium text-[var(--text-primary)]" : "text-[var(--text-secondary)]"
            )}
          >
            <span>No workspace</span>
            {!selectedProjectId && <Check className="h-3.5 w-3.5 text-[var(--accent)]" aria-hidden="true" />}
          </button>
          {activeProjects.map((p) => {
            const selected = p.id === selectedProjectId;
            return (
              <button
                key={p.id}
                type="button"
                onClick={() => {
                  onProjectChange(p.id);
                  closePopover("workspace", true);
                }}
                className={cn(
                  "flex w-full items-center justify-between gap-2 rounded-[var(--radius-sm)] px-2 py-1.5 text-left text-[12px] hover:bg-[var(--bg-hover)] cursor-pointer",
                  selected ? "bg-[var(--bg-elevated)] font-medium text-[var(--text-primary)]" : "text-[var(--text-secondary)]"
                )}
              >
                <span className="min-w-0">
                  <span className="block truncate text-[var(--text-primary)]">{p.name}</span>
                  {p.branch && (
                    <span className="block truncate font-mono text-[10.5px] text-[var(--text-tertiary)]">
                      {p.branch}
                    </span>
                  )}
                </span>
                {selected && <Check className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" aria-hidden="true" />}
              </button>
            );
          })}
          <div className="mt-1.5 border-t border-[var(--border-subtle)] pt-1.5 space-y-0.5">
            <button
              type="button"
              onClick={() => {
                closePopover("workspace", false);
                requestProjectsModal("create");
              }}
              className="flex w-full items-center gap-2 rounded-[var(--radius-sm)] px-2 py-1.5 text-left text-[12px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
            >
              <Plus className="h-3.5 w-3.5 text-[var(--accent)]" aria-hidden="true" />
              Create workspace
            </button>
            <button
              type="button"
              onClick={() => {
                closePopover("workspace", false);
                requestProjectsModal("import");
              }}
              className="flex w-full items-center gap-2 rounded-[var(--radius-sm)] px-2 py-1.5 text-left text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <FolderPlus className="h-3.5 w-3.5" aria-hidden="true" />
              Import repository
            </button>
          </div>
        </div>
      </ComposerPopover>

      {/* PORTAL POPOVER: Model Selector */}
      <ComposerPopover
        open={openPopover === "model"}
        anchorRef={modelBtnRef}
        width={320}
        align="right"
        label="Model selector"
        onClose={(restore) => closePopover("model", restore)}
      >
        <div className="p-2">
          <div className="relative mb-2">
            <Search className="pointer-events-none absolute left-2.5 top-[9px] h-3.5 w-3.5 text-[var(--text-tertiary)]" aria-hidden="true" />
            <Input
              value={modelQuery}
              onChange={(e) => setModelQuery(e.target.value)}
              placeholder="Search configured providers…"
              aria-label="Search models"
              className="h-8 pl-8 text-[12px]"
              autoFocus
            />
          </div>
          <div className="space-y-0.5">
            <button
              type="button"
              onClick={() => {
                onModelChange("");
                closePopover("model", true);
              }}
              className={cn(
                "flex w-full items-center justify-between gap-2 rounded-[var(--radius-sm)] px-2.5 py-2 text-left hover:bg-[var(--bg-hover)] cursor-pointer",
                !selectedModel && "bg-[var(--bg-elevated)]"
              )}
            >
              <span>
                <span className="block text-[12.5px] font-medium text-[var(--text-primary)]">
                  Default model
                </span>
                <span className="block font-mono text-[10.5px] text-[var(--text-tertiary)]">
                  Use CLI / config.toml default
                </span>
              </span>
              {!selectedModel && <Check className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" aria-hidden="true" />}
            </button>

            {providerOptions.length === 0 ? (
              <p className="px-2.5 py-3 text-[12px] text-[var(--text-tertiary)]">
                {isTauriRuntime()
                  ? "No matching providers."
                  : "Connect inside Tauri to detect configured providers and models."}
              </p>
            ) : (
              providerOptions.map((p) => {
                const value = p.default_model || p.id;
                const available = p.configured || p.local;
                const selected = selectedModel === value;
                return (
                  <button
                    key={p.id}
                    type="button"
                    disabled={!available}
                    onClick={() => {
                      onModelChange(value);
                      closePopover("model", true);
                    }}
                    className={cn(
                      "flex w-full items-center justify-between gap-2 rounded-[var(--radius-sm)] px-2.5 py-2 text-left transition-colors",
                      available
                        ? "hover:bg-[var(--bg-hover)] cursor-pointer"
                        : "opacity-50 cursor-not-allowed",
                      selected && "bg-[var(--bg-elevated)]"
                    )}
                  >
                    <span className="min-w-0">
                      <span className="block truncate text-[12.5px] font-medium text-[var(--text-primary)]">
                        {p.name}
                      </span>
                      <span className="block truncate font-mono text-[10.5px] text-[var(--text-tertiary)]">
                        {value} · {p.local ? "local" : p.configured ? "configured" : "unavailable"}
                      </span>
                    </span>
                    {selected && <Check className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" aria-hidden="true" />}
                  </button>
                );
              })
            )}
          </div>
          <div className="mt-2 border-t border-[var(--border-subtle)] pt-1.5">
            <button
              type="button"
              onClick={() => {
                closePopover("model", false);
                openSettingsSection("providers");
              }}
              className="flex w-full items-center justify-between gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <span>Configure providers</span>
              <ArrowUpRight className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          </div>
        </div>
      </ComposerPopover>

      {/* PORTAL POPOVER: Agent / Team Selector */}
      <ComposerPopover
        open={openPopover === "agent"}
        anchorRef={agentBtnRef}
        width={300}
        align="right"
        label="Agent selector"
        onClose={(restore) => closePopover("agent", restore)}
      >
        <div className="p-2">
          <div className="mb-1.5 flex items-center justify-between border-b border-[var(--border-subtle)] px-2 pb-1.5">
            <span className="type-eyebrow">Agents</span>
            <span className="font-mono text-[10.5px] text-[var(--text-tertiary)]">
              {liveAgents.length} live
            </span>
          </div>
          <button
            type="button"
            onClick={() => {
              setSelectedAgentId(null);
              closePopover("agent", true);
            }}
            className={cn(
              "flex w-full items-center justify-between gap-2 rounded-[var(--radius-sm)] px-2.5 py-2 text-left hover:bg-[var(--bg-hover)] cursor-pointer",
              !selectedAgentId && "bg-[var(--bg-elevated)]"
            )}
          >
            <span>
              <span className="block text-[12.5px] font-medium text-[var(--text-primary)]">
                Auto (orchestrator)
              </span>
              <span className="block text-[11px] text-[var(--text-tertiary)]">
                Let `alpha` assign roles dynamically
              </span>
            </span>
            {!selectedAgentId && <Check className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" aria-hidden="true" />}
          </button>

          {liveAgents.length === 0 ? (
            <p className="px-2.5 py-3 text-[12px] text-[var(--text-tertiary)]">
              No active swarm agents detected. No teams or agents are fabricated.
            </p>
          ) : (
            <div className="mt-0.5 space-y-0.5">
              {liveAgents.map((a) => {
                const selected = selectedAgentId === a.id;
                return (
                  <button
                    key={a.id}
                    type="button"
                    onClick={() => {
                      setSelectedAgentId(a.id);
                      closePopover("agent", true);
                    }}
                    className={cn(
                      "flex w-full items-center justify-between gap-2 rounded-[var(--radius-sm)] px-2.5 py-2 text-left hover:bg-[var(--bg-hover)] cursor-pointer",
                      selected && "bg-[var(--bg-elevated)]"
                    )}
                  >
                    <span className="min-w-0">
                      <span className="block truncate text-[12.5px] font-medium text-[var(--text-primary)]">
                        {a.label}
                      </span>
                      <span className="block truncate font-mono text-[10.5px] text-[var(--text-tertiary)]">
                        {a.role} · {a.status}{a.provider ? ` · ${a.provider}` : ""}
                      </span>
                    </span>
                    {selected && <Check className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" aria-hidden="true" />}
                  </button>
                );
              })}
            </div>
          )}

          <div className="mt-2 border-t border-[var(--border-subtle)] pt-1.5">
            <button
              type="button"
              onClick={() => {
                closePopover("agent", false);
                setRoute("agents");
              }}
              className="flex w-full items-center justify-between gap-2 rounded-[var(--radius-sm)] px-2.5 py-1.5 text-[12px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <span>Open Agents center</span>
              <ArrowUpRight className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          </div>
        </div>
      </ComposerPopover>

      {/* PORTAL POPOVER: Execution Mode */}
      <ComposerPopover
        open={openPopover === "mode"}
        anchorRef={modeBtnRef}
        width={296}
        align="right"
        label="Execution mode"
        onClose={(restore) => closePopover("mode", restore)}
      >
        <div className="p-2 space-y-0.5">
          <div className="mb-1 border-b border-[var(--border-subtle)] px-2 pb-1.5">
            <span className="type-eyebrow">Execution mode</span>
          </div>
          {MODE_OPTIONS.map((opt) => {
            const disabled = opt.id === "autonomous" && !runtimeReady;
            const selected = mode === opt.id;
            return (
              <button
                key={opt.id}
                type="button"
                disabled={disabled}
                onClick={() => {
                  onModeChange(opt.id);
                  closePopover("mode", true);
                }}
                className={cn(
                  "flex w-full items-start justify-between gap-2 rounded-[var(--radius-sm)] px-2.5 py-2 text-left transition-colors",
                  disabled ? "opacity-50 cursor-not-allowed" : "hover:bg-[var(--bg-hover)] cursor-pointer",
                  selected && "bg-[var(--bg-elevated)]"
                )}
              >
                <span className="min-w-0">
                  <span className="block text-[12.5px] font-medium text-[var(--text-primary)]">
                    {opt.label}{disabled ? " (offline)" : ""}
                  </span>
                  <span className="mt-0.5 block text-[11.5px] leading-[1.4] text-[var(--text-secondary)]">
                    {opt.summary}
                  </span>
                  {opt.permission && (
                    <span className="mt-1 flex items-center gap-1 font-mono text-[10px] text-[var(--text-tertiary)]">
                      <ShieldAlert className="h-3 w-3 shrink-0" aria-hidden="true" />
                      {opt.permission}
                    </span>
                  )}
                </span>
                {selected && <Check className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--accent)]" aria-hidden="true" />}
              </button>
            );
          })}
        </div>
      </ComposerPopover>

      {/* PORTAL POPOVER: Agent & Context Limits */}
      <ComposerPopover
        open={openPopover === "limits"}
        anchorRef={limitsBtnRef}
        width={300}
        align="left"
        label="Context and agent configuration"
        onClose={(restore) => closePopover("limits", restore)}
      >
        <div className="p-4">
          <div className="mb-3 flex items-center justify-between border-b border-[var(--border-subtle)] pb-2">
            <span className="text-[12.5px] font-medium text-[var(--text-primary)]">
              Agent & context limits
            </span>
            <button
              type="button"
              onClick={() => closePopover("limits", true)}
              aria-label="Close configuration"
              className="rounded p-0.5 text-[var(--text-tertiary)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <X className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
          </div>
          <div className="space-y-3">
            <div>
              <label className="mb-1 flex justify-between text-[11.5px] text-[var(--text-secondary)]">
                <span>Max concurrent agents</span>
                <span className="font-mono text-[var(--text-tertiary)]">1–64</span>
              </label>
              <Input
                type="number"
                min={1}
                max={64}
                value={maxAgents}
                onChange={(e) => setMaxAgents(Number(e.target.value) || 1)}
              />
            </div>
            <div>
              <label className="mb-1 flex justify-between text-[11.5px] text-[var(--text-secondary)]">
                <span>Delegation depth</span>
                <span className="font-mono text-[var(--text-tertiary)]">1–5</span>
              </label>
              <Input
                type="number"
                min={1}
                max={5}
                value={maxDepth}
                onChange={(e) => setMaxDepth(Number(e.target.value) || 1)}
              />
            </div>
            <div>
              <label className="mb-1 flex justify-between text-[11.5px] text-[var(--text-secondary)]">
                <span>Token budget per agent</span>
                <span className="font-mono text-[var(--text-tertiary)]">≥10k</span>
              </label>
              <Input
                type="number"
                min={10000}
                step={10000}
                value={tokenBudget}
                onChange={(e) => setTokenBudget(Number(e.target.value) || 10000)}
              />
            </div>
            <p className="text-[11px] leading-[1.45] text-[var(--text-tertiary)]">
              Saved to desktop preferences. No synthetic agents are created.
            </p>
            <div className="flex justify-end pt-1">
              <button
                type="button"
                disabled={!isTauriRuntime()}
                onClick={() => void saveAgentConfig()}
                className="h-7 rounded-[var(--radius-sm)] bg-[var(--accent)] px-3 text-[12px] font-medium text-[var(--accent-ink)] hover:bg-[var(--accent-hover)] disabled:bg-[var(--bg-active)] disabled:text-[var(--text-disabled)] cursor-pointer"
              >
                Apply
              </button>
            </div>
          </div>
        </div>
      </ComposerPopover>
    </div>
  );
}
