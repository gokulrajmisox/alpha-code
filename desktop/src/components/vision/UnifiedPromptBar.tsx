import { useRef } from "react";
import { ArrowUp, Camera, Eye, Mic, MicOff, Paperclip, Square, X } from "lucide-react";
import { cn } from "../../lib/utils";
import { ProviderSelector } from "./ProviderSelector";

export interface PromptAttachment {
  path: string;
  name: string;
}

interface UnifiedPromptBarProps {
  value: string;
  onChange: (next: string) => void;
  onSubmit: () => void;
  onStop: () => void;
  busy: boolean;
  listening: boolean;
  micDenied: boolean;
  onToggleMic: () => void;
  overlayActive: boolean;
  onToggleOverlay: () => void;
  attachments: PromptAttachment[];
  onAttachFile: () => void;
  onAttachScreenshot: () => void;
  onRemoveAttachment: (path: string) => void;
  selectedProviderId: string | null;
  selectedModel: string | null;
  onSelectProvider: (providerId: string | null, modelId: string | null) => void;
  onOpenSettings: () => void;
}

/**
 * Single floating unified prompt bar for Alpha Vision 2.0.
 * Handles desktop questions, multi-step tasks, continuous vision overlay,
 * voice input/interruption, screenshots/attachments, and CLI/API model selection.
 */
export function UnifiedPromptBar({
  value,
  onChange,
  onSubmit,
  onStop,
  busy,
  listening,
  micDenied,
  onToggleMic,
  overlayActive,
  onToggleOverlay,
  attachments,
  onAttachFile,
  onAttachScreenshot,
  onRemoveAttachment,
  selectedProviderId,
  selectedModel,
  onSelectProvider,
  onOpenSettings,
}: UnifiedPromptBarProps) {
  const inputRef = useRef<HTMLTextAreaElement | null>(null);

  return (
    <div className="w-full max-w-[680px] rounded-2xl border border-[var(--border)] bg-[var(--bg-surface)] px-3.5 py-2.5 shadow-[0_12px_36px_rgba(17,17,17,0.08)]">
      {attachments.length > 0 && (
        <div className="mb-2 flex flex-wrap gap-1.5">
          {attachments.map((att) => (
            <span
              key={att.path}
              className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-0.5 text-[11px] text-[var(--text-primary)]"
            >
              <span className="max-w-[160px] truncate">{att.name}</span>
              <button
                type="button"
                aria-label={`Remove ${att.name}`}
                onClick={() => onRemoveAttachment(att.path)}
                className="text-[var(--text-tertiary)] hover:text-[#DC2626] cursor-pointer"
              >
                <X className="h-3 w-3" />
              </button>
            </span>
          ))}
        </div>
      )}

      <textarea
        ref={inputRef}
        rows={1}
        value={value}
        onChange={(e) => {
          onChange(e.target.value);
          e.currentTarget.style.height = "auto";
          e.currentTarget.style.height = `${Math.min(132, Math.max(36, e.currentTarget.scrollHeight))}px`;
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey) {
            e.preventDefault();
            if (!busy && (value.trim() || attachments.length > 0)) onSubmit();
          } else if (e.key === "Escape" && (busy || listening)) {
            e.preventDefault();
            onStop();
          }
        }}
        placeholder={
          listening
            ? "Listening…"
            : "Ask about your screen or tell Alpha what to do…"
        }
        disabled={listening}
        className="w-full resize-none bg-transparent px-1 py-1 text-[14px] leading-[1.5] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] focus:outline-none"
        style={{ minHeight: 36 }}
      />

      <div className="mt-1.5 flex flex-wrap items-center justify-between gap-2 pt-1">
        <div className="flex min-w-0 items-center gap-1">
          <ProviderSelector
            selectedProviderId={selectedProviderId}
            selectedModel={selectedModel}
            onSelect={onSelectProvider}
            onOpenSettings={onOpenSettings}
          />
          <button
            type="button"
            onClick={onAttachFile}
            title="Attach file"
            aria-label="Attach file"
            className="flex h-8 w-8 items-center justify-center rounded-full text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            <Paperclip className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={onAttachScreenshot}
            title="Attach screenshot"
            aria-label="Attach screenshot"
            className="flex h-8 w-8 items-center justify-center rounded-full text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            <Camera className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            onClick={onToggleOverlay}
            title={overlayActive ? "Stop screen vision overlay" : "Start full-screen vision overlay"}
            aria-label={overlayActive ? "Stop screen vision overlay" : "Start full-screen vision overlay"}
            aria-pressed={overlayActive}
            className={cn(
              "inline-flex h-8 items-center gap-1 rounded-full px-2.5 text-[11px] font-medium transition-colors cursor-pointer",
              overlayActive
                ? "bg-[#2563EB]/12 text-[#2563EB]"
                : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            )}
          >
            <Eye className="h-3.5 w-3.5" />
            <span>{overlayActive ? "Live" : "Vision"}</span>
          </button>
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={onToggleMic}
            title={listening ? "Finish speaking" : "Speak"}
            aria-label={listening ? "Finish speaking" : "Speak"}
            className={cn(
              "flex h-8 w-8 items-center justify-center rounded-full transition-colors cursor-pointer",
              listening
                ? "bg-[#2563EB] text-white"
                : micDenied
                  ? "text-[#DC2626] hover:bg-[#DC2626]/10"
                  : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
            )}
          >
            {micDenied ? <MicOff className="h-3.5 w-3.5" /> : <Mic className="h-3.5 w-3.5" />}
          </button>

          {busy || listening ? (
            <button
              type="button"
              onClick={onStop}
              aria-label="Stop"
              title="Stop (Esc)"
              className="inline-flex h-8 items-center gap-1 rounded-full bg-[#DC2626] px-3 text-[11.5px] font-medium text-white hover:opacity-90 cursor-pointer"
            >
              <Square className="h-2.5 w-2.5 fill-current" />
              Stop
            </button>
          ) : (
            <button
              type="button"
              disabled={!value.trim() && attachments.length === 0}
              onClick={onSubmit}
              aria-label="Send"
              className="flex h-8 w-8 items-center justify-center rounded-full bg-[#2563EB] text-white hover:bg-[#1D4ED8] disabled:opacity-35 disabled:cursor-not-allowed cursor-pointer"
            >
              <ArrowUp className="h-4 w-4" />
            </button>
          )}
        </div>
      </div>
    </div>
  );
}
