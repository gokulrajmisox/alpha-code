import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  Check,
  ChevronDown,
  ChevronUp,
  Cpu,
  ExternalLink,
  Pause,
  Play,
  RefreshCw,
  Shield,
  Square,
} from "lucide-react";
import { useAppStore } from "../../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type {
  ComputerUseEvent,
  DiscoveredApp,
  GatedCaptureReply,
  JarvisSnapshot,
  OllamaRuntimeStatus,
  UnifiedObservation,
  VisionWindowSnapshot,
  VoiceStatus,
} from "../../lib/types";
import { cn } from "../../lib/utils";
import { JarvisCircle, jarvisStateLabel } from "./JarvisCircle";
import { JarvisPanel } from "./JarvisPanel";

/**
 * Calm centered ALPHA VISION companion view (`#/vision`).
 * One circular ALPHA assistant, one compact interaction surface (containing the single
 * independent Vision model trigger), live backend-driven autonomous task controls,
 * and strictly collapsed Local Models / Diagnostics drawer.
 */
export function AlphaVisionWorkspace() {
  const { settings, toggleCommandBar } = useAppStore();
  const [snap, setSnap] = useState<JarvisSnapshot | null>(null);
  const [voiceStatus, setVoiceStatus] = useState<VoiceStatus | null>(null);
  const [ollamaStatus, setOllamaStatus] = useState<OllamaRuntimeStatus | null>(null);
  const [apps, setApps] = useState<DiscoveredApp[]>([]);
  const [cuEvent, setCuEvent] = useState<ComputerUseEvent | null>(null);
  const [goalDraft, setGoalDraft] = useState("");
  const [dryRun, setDryRun] = useState(true);
  const [cuError, setCuError] = useState<string | null>(null);
  const [micLevel, setMicLevel] = useState(0);
  const [panelOpen, setPanelOpen] = useState(true);
  const [diagOpen, setDiagOpen] = useState(false);
  const [capture, setCapture] = useState<GatedCaptureReply | null>(null);
  const [obs, setObs] = useState<UnifiedObservation | null>(null);
  const [windows, setWindows] = useState<VisionWindowSnapshot[]>([]);
  const [diagBusy, setDiagBusy] = useState(false);
  const [modelBusy, setModelBusy] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (!isTauriRuntime()) return;
    const [j, v, o, appList] = await Promise.all([
      alphaIpc.jarvisGetState().catch(() => null),
      alphaIpc.voiceGetStatus().catch(() => null),
      alphaIpc.ollamaGetStatus().catch(() => null),
      alphaIpc.visionDiscoverApps().catch(() => []),
    ]);
    if (j) setSnap(j);
    if (v) setVoiceStatus(v);
    if (o) setOllamaStatus(o);
    setApps(appList);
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
    void listen<ComputerUseEvent>("alpha://computer-use-event", (ev) => {
      if (active && ev.payload) setCuEvent(ev.payload);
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

  const handleCaptureDiag = async () => {
    if (!isTauriRuntime() || diagBusy) return;
    setDiagBusy(true);
    try {
      const [cap, wins, unified] = await Promise.all([
        alphaIpc.visionCaptureGated("primary", true),
        alphaIpc.visionListWindows(),
        alphaIpc.visionGetUnifiedObservation("primary", false).catch(() => null),
      ]);
      setCapture(cap);
      setWindows(wins);
      setObs(unified);
    } finally {
      setDiagBusy(false);
    }
  };

  const handleModelSave = async (patch: Partial<NonNullable<OllamaRuntimeStatus["config"]>>) => {
    if (!ollamaStatus || !isTauriRuntime()) return;
    setModelBusy("save");
    try {
      const next = await alphaIpc.ollamaSaveConfig({ ...ollamaStatus.config, ...patch });
      setOllamaStatus(next);
    } finally {
      setModelBusy(null);
    }
  };

  const handleLoadUnload = async (model: string, loaded: boolean) => {
    if (!isTauriRuntime() || !model) return;
    setModelBusy(model);
    try {
      const next = loaded
        ? await alphaIpc.ollamaUnloadModel(model)
        : await alphaIpc.ollamaLoadModel(model);
      setOllamaStatus(next);
    } catch (err) {
      setCuError(String(err));
    } finally {
      setModelBusy(null);
    }
  };

  const handleStartTask = async (e: React.FormEvent) => {
    e.preventDefault();
    const g = goalDraft.trim();
    if (!g || !isTauriRuntime()) return;
    setCuError(null);
    try {
      await alphaIpc.visionStartAutonomousTask({ goal: g, dryRun });
      setGoalDraft("");
    } catch (err) {
      setCuError(String(err));
    }
  };

  const state = snap?.state ?? "IDLE";
  const cuActive = cuEvent && (cuEvent.status === "running" || cuEvent.status === "paused" || cuEvent.status === "waiting_approval");

  return (
    <div className="mx-auto flex h-full max-w-[720px] flex-col items-center px-6 py-8 overflow-y-auto">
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
          className="mt-2 text-[20px] font-medium tracking-[0.16em] text-[var(--text-primary)]"
          style={{ fontFamily: "var(--font-display)" }}
        >
          ALPHA
        </h1>
        <p className="mt-1 text-[12.5px] text-[var(--text-tertiary)]">
          {cuActive ? cuEvent.activity : jarvisStateLabel(state)}
        </p>

        <button
          type="button"
          onClick={() => void handlePopOut()}
          className="mt-4 inline-flex h-7 items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--bg-surface)] px-3 text-[11.5px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer transition-colors"
        >
          <ExternalLink className="h-3 w-3" aria-hidden="true" />
          Float assistant
          <span className="ml-0.5 font-mono text-[10px] text-[var(--text-tertiary)]">Ctrl+Shift+Space</span>
        </button>
      </div>

      {/* Live Autonomous Task Banner (only shown when actively running/approval required) */}
      {cuActive && (
        <div className="mt-4 w-full max-w-[560px] rounded-[var(--radius-md)] border border-[var(--border-strong)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-[12px] space-y-2">
          <div className="flex items-center justify-between gap-2">
            <span className="truncate font-medium text-[var(--text-primary)]">{cuEvent.activity}</span>
            <div className="flex shrink-0 items-center gap-1">
              {cuEvent.status === "paused" ? (
                <button
                  type="button"
                  onClick={() => void alphaIpc.visionResumeTask()}
                  className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border)] px-2 font-mono text-[10px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                >
                  <Play className="h-2.5 w-2.5" aria-hidden="true" /> Resume
                </button>
              ) : (
                <button
                  type="button"
                  onClick={() => void alphaIpc.visionPauseTask()}
                  className="inline-flex h-6 items-center gap-1 rounded border border-[var(--border)] px-2 font-mono text-[10px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                >
                  <Pause className="h-2.5 w-2.5" aria-hidden="true" /> Pause
                </button>
              )}
              <button
                type="button"
                onClick={() => void alphaIpc.visionCancelTask()}
                className="inline-flex h-6 items-center gap-1 rounded bg-[var(--text-primary)] px-2 font-mono text-[10px] text-[var(--bg-app)] cursor-pointer"
              >
                <Square className="h-2.5 w-2.5 fill-current" aria-hidden="true" /> Stop
              </button>
            </div>
          </div>

          {cuEvent.pending_approval && (
            <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2">
              <span className="text-[11.5px] text-[var(--text-secondary)]">{cuEvent.pending_approval.reason}</span>
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => void alphaIpc.visionApproveStep(cuEvent.pending_approval!.approval_id, true)}
                  className="inline-flex h-6 items-center gap-1 rounded bg-[var(--text-primary)] px-2.5 text-[11px] font-medium text-[var(--bg-app)] cursor-pointer"
                >
                  <Check className="h-3 w-3" aria-hidden="true" /> Allow
                </button>
                <button
                  type="button"
                  onClick={() => void alphaIpc.visionApproveStep(cuEvent.pending_approval!.approval_id, false)}
                  className="inline-flex h-6 items-center rounded border border-[var(--border)] px-2.5 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] cursor-pointer"
                >
                  Deny
                </button>
              </div>
            </div>
          )}
        </div>
      )}

      {panelOpen && (
        <div className="mt-6 w-full max-w-[560px] min-h-[340px] max-h-[460px] flex-1">
          <JarvisPanel
            defaultModel={settings?.default_model}
            onMinimize={() => setPanelOpen(false)}
            className="h-full"
          />
        </div>
      )}

      {/* Strictly Collapsed Progressive-Disclosure Drawer: Local Ollama Models + Computer-Use + Diagnostics */}
      <div className="mt-5 w-full max-w-[560px] border-t border-[var(--border-subtle)] pt-3">
        <button
          type="button"
          onClick={() => {
            const next = !diagOpen;
            setDiagOpen(next);
            if (next) void refresh();
          }}
          aria-expanded={diagOpen}
          className="flex w-full items-center justify-between text-[11.5px] text-[var(--text-tertiary)] hover:text-[var(--text-primary)] cursor-pointer"
        >
          <span className="inline-flex items-center gap-1.5">
            <Shield className="h-3.5 w-3.5" aria-hidden="true" />
            Local models, automation &amp; diagnostics
          </span>
          {diagOpen ? <ChevronUp className="h-3.5 w-3.5" aria-hidden="true" /> : <ChevronDown className="h-3.5 w-3.5" aria-hidden="true" />}
        </button>

        {diagOpen && (
          <div className="mt-3 space-y-4 rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 text-[12px]">
            {/* Local Ollama Dual-Model Runtime */}
            <section className="space-y-2.5">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <span className="inline-flex items-center gap-1.5 font-mono text-[10.5px] uppercase tracking-[0.06em] text-[var(--text-tertiary)]">
                  <Cpu className="h-3 w-3" aria-hidden="true" />
                  Ollama · {ollamaStatus?.reachable ? `v${ollamaStatus.version ?? "ok"}` : "Offline"}
                </span>
                <button
                  type="button"
                  onClick={() => void refresh()}
                  className="inline-flex items-center gap-1 font-mono text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                >
                  <RefreshCw className="h-2.5 w-2.5" aria-hidden="true" /> Refresh
                </button>
              </div>

              {ollamaStatus && (
                <>
                  {!ollamaStatus.reachable && ollamaStatus.error && (
                    <p className="text-[11px] leading-[1.45] text-[var(--text-secondary)]">
                      {ollamaStatus.error}
                    </p>
                  )}

                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                    <label className="space-y-1 text-[11px]">
                      <span className="text-[var(--text-tertiary)]">Vision model (local)</span>
                      <input
                        type="text"
                        list="alpha-ollama-tags"
                        value={ollamaStatus.config.vision_model}
                        onChange={(e) =>
                          setOllamaStatus({
                            ...ollamaStatus,
                            config: { ...ollamaStatus.config, vision_model: e.target.value },
                          })
                        }
                        onBlur={() => void handleModelSave({ vision_model: ollamaStatus.config.vision_model })}
                        className="w-full rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-composer)] px-2 py-1 font-mono text-[11px] text-[var(--text-primary)]"
                      />
                    </label>
                    <label className="space-y-1 text-[11px]">
                      <span className="text-[var(--text-tertiary)]">Reasoning model (local)</span>
                      <input
                        type="text"
                        list="alpha-ollama-tags"
                        value={ollamaStatus.config.reasoning_model}
                        onChange={(e) =>
                          setOllamaStatus({
                            ...ollamaStatus,
                            config: { ...ollamaStatus.config, reasoning_model: e.target.value },
                          })
                        }
                        onBlur={() => void handleModelSave({ reasoning_model: ollamaStatus.config.reasoning_model })}
                        className="w-full rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-composer)] px-2 py-1 font-mono text-[11px] text-[var(--text-primary)]"
                      />
                    </label>
                    <datalist id="alpha-ollama-tags">
                      {ollamaStatus.installed_models.map((m) => (
                        <option key={m.name} value={m.name} />
                      ))}
                    </datalist>
                  </div>

                  <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[10px] text-[var(--text-tertiary)]">
                    <span>
                      RAM: {ollamaStatus.resources.available_ram_mb}/{ollamaStatus.resources.total_ram_mb} MB
                      {ollamaStatus.resources.gpu
                        ? ` · GPU: ${ollamaStatus.resources.gpu.name} (${ollamaStatus.resources.gpu.free_mb}/${ollamaStatus.resources.gpu.total_mb} MB free)`
                        : " · GPU: unavailable"}
                    </span>
                    <label className="inline-flex items-center gap-1.5 cursor-pointer">
                      <input
                        type="checkbox"
                        checked={!ollamaStatus.config.dual_model_mode}
                        onChange={(e) => void handleModelSave({ dual_model_mode: !e.target.checked })}
                        className="accent-[var(--text-primary)]"
                      />
                      <span>Single-model (4GB safe)</span>
                    </label>
                  </div>

                  {ollamaStatus.reachable && ollamaStatus.running_models.length > 0 && (
                    <div className="flex flex-wrap items-center gap-1.5">
                      {ollamaStatus.running_models.map((rm) => (
                        <button
                          key={rm.name}
                          type="button"
                          disabled={modelBusy === rm.name}
                          onClick={() => void handleLoadUnload(rm.name, true)}
                          className="rounded border border-[var(--border)] px-2 py-0.5 font-mono text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                        >
                          Unload {rm.name}
                        </button>
                      ))}
                    </div>
                  )}
                </>
              )}
            </section>

            {/* Autonomous Desktop Task Runner */}
            <section className="space-y-2 border-t border-[var(--border-subtle)] pt-3">
              <form onSubmit={(e) => void handleStartTask(e)} className="flex gap-2">
                <input
                  type="text"
                  value={goalDraft}
                  onChange={(e) => setGoalDraft(e.target.value)}
                  placeholder="Autonomous desktop task (e.g. Open Notepad and type hello)…"
                  className="min-w-0 flex-1 rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-composer)] px-2.5 py-1.5 text-[11.5px] text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)]"
                />
                <button
                  type="submit"
                  disabled={!goalDraft.trim() || Boolean(cuActive)}
                  className="shrink-0 rounded-[var(--radius-xs)] bg-[var(--text-primary)] px-3 py-1.5 text-[11px] font-medium text-[var(--bg-app)] disabled:opacity-40 cursor-pointer"
                >
                  Run
                </button>
              </form>
              <label className="inline-flex items-center gap-1.5 font-mono text-[10px] text-[var(--text-tertiary)] cursor-pointer">
                <input
                  type="checkbox"
                  checked={dryRun}
                  onChange={(e) => setDryRun(e.target.checked)}
                  className="accent-[var(--text-primary)]"
                />
                <span>Dry run (validate plan &amp; grounding without sending OS input)</span>
              </label>
              {cuError && <p className="text-[11px] text-[var(--error)]">{cuError}</p>}
            </section>

            {/* Perception & Discovered Apps */}
            <section className="space-y-2 border-t border-[var(--border-subtle)] pt-3">
              <div className="flex flex-wrap items-center justify-between gap-2 font-mono text-[10.5px] text-[var(--text-secondary)]">
                <span>Mic: {voiceStatus?.native_mic_available ? "detected" : "not found"}</span>
                <span>STT: {voiceStatus?.local_whisper_available ? "whisper-cli" : voiceStatus?.settings.stt_engine ?? "web_speech"}</span>
                <span>TTS: {voiceStatus?.windows_sapi_available ? "SAPI" : voiceStatus?.local_piper_available ? "Piper" : "web"}</span>
                <button
                  type="button"
                  disabled={diagBusy}
                  onClick={() => void handleCaptureDiag()}
                  className="inline-flex items-center gap-1 rounded border border-[var(--border)] px-2 py-1 text-[10px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)] disabled:opacity-50 cursor-pointer"
                >
                  <RefreshCw className={cn("h-3 w-3", diagBusy && "animate-spin")} aria-hidden="true" />
                  Inspect screen
                </button>
              </div>

              {obs && (
                <p className="font-mono text-[10px] text-[var(--text-tertiary)]">
                  UIA: {obs.a11y_available ? "active" : "unavailable"} · OCR: {obs.ocr_engine} ({obs.ocr_available ? "ready" : "unavailable"}) · {obs.elements.length} unified elements
                </p>
              )}

              {apps.length > 0 && (
                <p className="font-mono text-[10px] text-[var(--text-tertiary)]">
                  Detected apps: {apps.filter((a) => a.installed).map((a) => a.name).join(", ") || "none"}
                </p>
              )}

              {capture?.data_url && (
                <div className="overflow-hidden rounded-[var(--radius-sm)] border border-[var(--border)]">
                  <img src={capture.data_url} alt="Latest desktop capture" className="max-h-52 w-full object-contain bg-[var(--bg-app)]" />
                  <p className="border-t border-[var(--border-subtle)] px-2.5 py-1 font-mono text-[10px] text-[var(--text-tertiary)]">
                    Frame #{capture.frame_id} · {capture.orig_width}×{capture.orig_height}
                  </p>
                </div>
              )}

              {windows.length > 0 && (
                <ul className="max-h-28 divide-y divide-[var(--border-subtle)] overflow-y-auto text-[11px] text-[var(--text-secondary)]">
                  {windows.map((w) => (
                    <li key={w.id} className="truncate py-1">
                      {w.is_foreground ? "● " : ""}
                      {w.title}
                    </li>
                  ))}
                </ul>
              )}
            </section>
          </div>
        )}
      </div>
    </div>
  );
}
