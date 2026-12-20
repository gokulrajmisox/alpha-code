import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  ChevronDown,
  ChevronUp,
  ExternalLink,
  Eye,
  RefreshCw,
  Shield,
  Volume2,
  VolumeX,
} from "lucide-react";
import { useAppStore } from "../../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type {
  GatedCaptureReply,
  JarvisSnapshot,
  ResponseModality,
  VisionWindowSnapshot,
  VoiceStatus,
} from "../../lib/types";
import { cn } from "../../lib/utils";
import { ModelSelector } from "../model-selector";
import { JarvisCircle, jarvisStateLabel } from "./JarvisCircle";
import { JarvisPanel } from "./JarvisPanel";

const MODALITIES: { id: ResponseModality; label: string }[] = [
  { id: "auto", label: "Auto" },
  { id: "voice_subtitles", label: "Voice + subtitles" },
  { id: "text_only", label: "Text only" },
];

/**
 * Minimal JARVIS companion view for `#/vision`.
 * Replaces the old multi-panel dashboard with ONE centered circular ALPHA identity,
 * ONE unified Voice + Text conversation surface, floating-window popout (`Ctrl+Shift+Space`),
 * and strictly opt-in diagnostics hidden by default.
 */
export function AlphaVisionWorkspace() {
  const { settings, toggleCommandBar, openSettingsSection } = useAppStore();
  const visionBtnRef = useRef<HTMLButtonElement | null>(null);
  const [snap, setSnap] = useState<JarvisSnapshot | null>(null);
  const [voiceStatus, setVoiceStatus] = useState<VoiceStatus | null>(null);
  const [micLevel, setMicLevel] = useState(0);
  const [panelOpen, setPanelOpen] = useState(true);
  const [diagOpen, setDiagOpen] = useState(false);
  const [visionPickerOpen, setVisionPickerOpen] = useState(false);
  const [capture, setCapture] = useState<GatedCaptureReply | null>(null);
  const [windows, setWindows] = useState<VisionWindowSnapshot[]>([]);
  const [diagBusy, setDiagBusy] = useState(false);

  const refresh = useCallback(async () => {
    if (!isTauriRuntime()) return;
    const [j, v] = await Promise.all([
      alphaIpc.jarvisGetState().catch(() => null),
      alphaIpc.voiceGetStatus().catch(() => null),
    ]);
    if (j) setSnap(j);
    if (v) setVoiceStatus(v);
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let active = true;
    const unlisteners: (() => void)[] = [];
    void listen<JarvisSnapshot>("alpha://jarvis-event", (ev) => {
      if (active && ev.payload) setSnap(ev.payload);
    }).then((fn) => unlisteners.push(fn));
    void listen<{ level?: number }>("alpha://voice-event", (ev) => {
      if (active && typeof ev.payload?.level === "number") setMicLevel(ev.payload.level);
    }).then((fn) => unlisteners.push(fn));
    return () => {
      active = false;
      for (const fn of unlisteners) fn();
    };
  }, []);

  const handlePopOut = async () => {
    if (isTauriRuntime()) {
      await alphaIpc.showCommandBar().catch(() => toggleCommandBar());
    } else {
      toggleCommandBar();
    }
  };

  const handleModality = async (m: ResponseModality) => {
    if (!isTauriRuntime()) return;
    const next = await alphaIpc.jarvisSetModality(m).catch(() => null);
    if (next) setSnap(next);
  };

  const handleCaptureDiag = async () => {
    if (!isTauriRuntime() || diagBusy) return;
    setDiagBusy(true);
    try {
      const [cap, wins] = await Promise.all([
        alphaIpc.visionCaptureGated("primary", true),
        alphaIpc.visionListWindows(),
      ]);
      setCapture(cap);
      setWindows(wins);
    } finally {
      setDiagBusy(false);
    }
  };

  const state = snap?.state ?? "IDLE";
  const modality = snap?.response_modality ?? "auto";

  return (
    <div className="mx-auto flex h-full max-w-[960px] flex-col items-center px-6 py-8 md:px-10">
      {/* Centered minimal ALPHA identity */}
      <div className="flex flex-col items-center text-center">
        <JarvisCircle
          size="lg"
          state={state}
          micLevel={micLevel}
          speaking={state === "SPEAKING"}
          expanded={panelOpen}
          onClick={() => setPanelOpen((v) => !v)}
        />
        <h1
          className="mt-2 text-[22px] font-medium tracking-[0.16em] text-[var(--text-primary)]"
          style={{ fontFamily: "var(--font-display)" }}
        >
          ALPHA
        </h1>
        <p className="mt-1 text-[13px] text-[var(--text-secondary)]">
          {jarvisStateLabel(state)} · One voice and conversation across your desktop.
        </p>

        {/* Primary minimal controls */}
        <div className="mt-5 flex flex-wrap items-center justify-center gap-2">
          <button
            type="button"
            onClick={() => void handlePopOut()}
            className="inline-flex h-8 items-center gap-1.5 rounded-[var(--radius-sm)] bg-[var(--text-primary)] px-3.5 text-[12px] font-medium text-[var(--bg-app)] cursor-pointer hover:opacity-90"
          >
            <ExternalLink className="h-3.5 w-3.5" aria-hidden="true" />
            Float circle
            <span className="ml-0.5 font-mono text-[10px] opacity-70">Ctrl+Shift+Space</span>
          </button>

          <div
            role="group"
            aria-label="Response modality"
            className="inline-flex h-8 items-center rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] p-0.5"
          >
            {MODALITIES.map((m) => (
              <button
                key={m.id}
                type="button"
                aria-pressed={modality === m.id}
                onClick={() => void handleModality(m.id)}
                className={cn(
                  "inline-flex h-full items-center gap-1 rounded-[var(--radius-xs)] px-2.5 text-[11.5px] transition-colors cursor-pointer",
                  modality === m.id
                    ? "bg-[var(--bg-elevated)] font-medium text-[var(--text-primary)]"
                    : "text-[var(--text-tertiary)] hover:text-[var(--text-primary)]"
                )}
              >
                {m.id === "text_only" ? (
                  <VolumeX className="h-3 w-3" aria-hidden="true" />
                ) : m.id === "voice_subtitles" ? (
                  <Volume2 className="h-3 w-3" aria-hidden="true" />
                ) : null}
                {m.label}
              </button>
            ))}
          </div>

          <button
            ref={visionBtnRef}
            type="button"
            onClick={() => setVisionPickerOpen((v) => !v)}
            aria-label="Choose independent ALPHA VISION model"
            aria-expanded={visionPickerOpen}
            aria-haspopup="dialog"
            className="inline-flex h-8 items-center gap-1.5 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] px-3 font-mono text-[11px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer max-w-[240px]"
          >
            <Eye className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" aria-hidden="true" />
            <span className="truncate">
              {snap?.vision_model_id
                ? `${snap.vision_provider_id ? `${snap.vision_provider_id}/` : ""}${snap.vision_model_id}`
                : "Vision model"}
            </span>
          </button>
        </div>

        <ModelSelector
          open={visionPickerOpen}
          anchorRef={visionBtnRef}
          selectedProviderId={snap?.vision_provider_id ?? null}
          selectedModel={snap?.vision_model_id ?? ""}
          providersFallback={settings?.providers ?? []}
          title="ALPHA VISION model"
          visionOnly={true}
          persistGlobalHistory={false}
          placement="bottom"
          align="center"
          width={560}
          maxHeight={420}
          onSelect={(sel) => {
            if (!isTauriRuntime()) return;
            void alphaIpc
              .jarvisSetVisionModel(sel?.providerId ?? null, sel?.model ?? null)
              .then((next) => setSnap(next))
              .catch(() => {});
          }}
          onClose={() => setVisionPickerOpen(false)}
          onOpenSettings={() => openSettingsSection("providers")}
        />
      </div>

      {/* Unified inline conversation surface (same SQLite v4 session as floating circle) */}
      {panelOpen && (
        <div className="mt-6 w-full max-w-[600px] min-h-[340px] max-h-[480px] flex-1">
          <JarvisPanel
            defaultModel={settings?.default_model}
            onMinimize={() => setPanelOpen(false)}
            className="h-full"
          />
        </div>
      )}

      {/* Strictly opt-in collapsed diagnostics drawer */}
      <div className="mt-6 w-full max-w-[600px] border-t border-[var(--border-subtle)] pt-3">
        <button
          type="button"
          onClick={() => setDiagOpen((v) => !v)}
          aria-expanded={diagOpen}
          className="flex w-full items-center justify-between text-[11.5px] text-[var(--text-tertiary)] hover:text-[var(--text-primary)] cursor-pointer"
        >
          <span className="inline-flex items-center gap-1.5">
            <Shield className="h-3.5 w-3.5" aria-hidden="true" />
            Advanced diagnostics &amp; desktop inspection
          </span>
          {diagOpen ? <ChevronUp className="h-3.5 w-3.5" aria-hidden="true" /> : <ChevronDown className="h-3.5 w-3.5" aria-hidden="true" />}
        </button>

        {diagOpen && (
          <div className="mt-3 space-y-3 rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 text-[12px]">
            <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[11px] text-[var(--text-secondary)]">
              <span>Mic: {voiceStatus?.native_mic_available ? "detected" : "not found"}</span>
              <span>STT: {voiceStatus?.local_whisper_available ? "whisper-cli" : voiceStatus?.settings.stt_engine ?? "web_speech"}</span>
              <span>TTS: {voiceStatus?.windows_sapi_available ? "Windows SAPI" : voiceStatus?.local_piper_available ? "Piper" : "web"}</span>
              <button
                type="button"
                disabled={diagBusy}
                onClick={() => void handleCaptureDiag()}
                className="inline-flex items-center gap-1 rounded border border-[var(--border)] px-2 py-1 text-[10.5px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-50 cursor-pointer"
              >
                <RefreshCw className={cn("h-3 w-3", diagBusy && "animate-spin")} aria-hidden="true" />
                Inspect screen
              </button>
            </div>

            {capture?.data_url && (
              <div className="overflow-hidden rounded-[var(--radius-sm)] border border-[var(--border)]">
                <img src={capture.data_url} alt="Latest desktop capture" className="max-h-56 w-full object-contain bg-[var(--bg-app)]" />
                <p className="border-t border-[var(--border-subtle)] px-2.5 py-1 font-mono text-[10px] text-[var(--text-tertiary)]">
                  Frame #{capture.frame_id} · {capture.orig_width}×{capture.orig_height} · HUD excluded: {String(capture.hud_excluded)}
                </p>
              </div>
            )}

            {windows.length > 0 && (
              <div>
                <p className="mb-1 font-mono text-[10px] uppercase tracking-[0.08em] text-[var(--text-tertiary)]">
                  Visible windows ({windows.length})
                </p>
                <ul className="max-h-32 divide-y divide-[var(--border-subtle)] overflow-y-auto text-[11.5px] text-[var(--text-secondary)]">
                  {windows.map((w) => (
                    <li key={w.id} className="truncate py-1">
                      {w.is_foreground ? "● " : ""}
                      {w.title}
                    </li>
                  ))}
                </ul>
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
