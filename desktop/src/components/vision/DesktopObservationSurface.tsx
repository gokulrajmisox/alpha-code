import { useMemo, useState } from "react";
import {
  Columns2,
  Eye,
  Maximize2,
  Minimize2,
  Monitor,
  RefreshCw,
  Trash2,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import { isTauriRuntime } from "../../lib/ipc";
import type {
  FrameSnapshotEntry,
  GatedCaptureReply,
  GroundedCandidate,
  VisionDetectedElement,
  VisionMonitorInfo,
  VisionWindowSnapshot,
} from "../../lib/types";
import { cn } from "../../lib/utils";
import { Button, Select } from "../ui";

interface DesktopObservationSurfaceProps {
  monitors: VisionMonitorInfo[];
  windows: VisionWindowSnapshot[];
  selectedTarget: string;
  onTargetChange: (target: string) => void;
  capture: GatedCaptureReply | null;
  previewUrl: string | null;
  snapshots: FrameSnapshotEntry[];
  selectedSnapshotId: number | null;
  onSelectSnapshot: (frame: FrameSnapshotEntry) => void;
  onClearSnapshots: () => void;
  annotations: VisionDetectedElement[];
  groundedCandidates: GroundedCandidate[];
  highlightedCandidateId: string | null;
  onSelectCandidate: (candidate: GroundedCandidate) => void;
  autoObserve: boolean;
  onToggleAutoObserve: () => void;
  onCapture: () => void;
  captureError: string | null;
  activeAppTitle: string | null;
}

/**
 * Immersive monochrome live observation canvas supporting:
 * - Multi-monitor & window-focused capture targets
 * - Zoom / Fit / Fullscreen viewing
 * - Real OCR & UI Automation SVG annotations + grounded candidate highlights
 * - Retained screenshot history filmstrip & real before/after comparison slider
 */
export function DesktopObservationSurface({
  monitors,
  windows,
  selectedTarget,
  onTargetChange,
  capture,
  previewUrl,
  snapshots,
  selectedSnapshotId,
  onSelectSnapshot,
  onClearSnapshots,
  annotations,
  groundedCandidates,
  highlightedCandidateId,
  onSelectCandidate,
  autoObserve,
  onToggleAutoObserve,
  onCapture,
  captureError,
  activeAppTitle,
}: DesktopObservationSurfaceProps) {
  const [zoom, setZoom] = useState(1);
  const [showOverlay, setShowOverlay] = useState(true);
  const [expanded, setExpanded] = useState(false);
  const [compareMode, setCompareMode] = useState(false);
  const [splitPct, setSplitPct] = useState(50);

  const primaryFrame = useMemo(() => {
    if (selectedSnapshotId != null) {
      return snapshots.find((s) => s.frame_id === selectedSnapshotId) ?? null;
    }
    return snapshots[0] ?? null;
  }, [selectedSnapshotId, snapshots]);

  const compareBeforeFrame = useMemo(() => {
    if (snapshots.length < 2) return null;
    const activeIdx = primaryFrame
      ? snapshots.findIndex((s) => s.frame_id === primaryFrame.frame_id)
      : 0;
    return snapshots[activeIdx + 1] ?? snapshots[snapshots.length - 1] ?? null;
  }, [primaryFrame, snapshots]);

  const shownUrl = primaryFrame?.data_url ?? previewUrl;
  const origW = primaryFrame?.orig_width ?? capture?.orig_width ?? 1;
  const origH = primaryFrame?.orig_height ?? capture?.orig_height ?? 1;

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-hidden bg-[var(--bg-app)]">
      {/* Slim Capture Toolbar */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-sidebar)] px-3 py-2">
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <Monitor className="h-3.5 w-3.5 shrink-0 text-[var(--text-tertiary)]" aria-hidden="true" />
          <Select
            aria-label="Capture target"
            value={selectedTarget}
            onChange={(e) => onTargetChange(e.target.value)}
            className="h-7 max-w-[260px] text-[11.5px]"
          >
            <option value="primary">Primary display</option>
            {monitors.map((m) => (
              <option key={m.id} value={m.id}>
                {m.name} ({m.rect.width}×{m.rect.height} @ {m.scale_factor.toFixed(1)}x)
              </option>
            ))}
            <option value="active_window">Active window</option>
            <option value="virtual">All displays (virtual desktop)</option>
            {windows.slice(0, 12).map((w) => (
              <option key={`win-${w.id}`} value={`window:${w.id}`}>
                Window: {w.title.slice(0, 42)}
              </option>
            ))}
          </Select>
          {activeAppTitle && (
            <span className="hidden truncate font-mono text-[10.5px] text-[var(--text-tertiary)] xl:inline max-w-[240px]">
              {activeAppTitle}
            </span>
          )}
        </div>

        <div className="flex flex-wrap items-center gap-1">
          <Button variant="secondary" size="sm" disabled={!isTauriRuntime()} onClick={onCapture}>
            <RefreshCw className="h-3 w-3" aria-hidden="true" />
            Capture
          </Button>
          <Button
            variant={autoObserve ? "primary" : "ghost"}
            size="sm"
            disabled={!isTauriRuntime()}
            onClick={onToggleAutoObserve}
          >
            <Eye className="h-3 w-3" aria-hidden="true" />
            {autoObserve ? "Live" : "Auto"}
          </Button>
          <Button
            variant={showOverlay ? "secondary" : "ghost"}
            size="sm"
            onClick={() => setShowOverlay((v) => !v)}
            title="Toggle UI element annotations"
          >
            Targets ({groundedCandidates.length + annotations.length})
          </Button>
          {snapshots.length >= 2 && (
            <Button
              variant={compareMode ? "primary" : "ghost"}
              size="sm"
              onClick={() => setCompareMode((v) => !v)}
              title="Compare before and after snapshots"
            >
              <Columns2 className="h-3 w-3" aria-hidden="true" />
              Compare
            </Button>
          )}
          <div className="ml-1 hidden items-center gap-0.5 border-l border-[var(--border-subtle)] pl-1.5 sm:flex">
            <button
              type="button"
              aria-label="Zoom out"
              disabled={zoom <= 1}
              onClick={() => setZoom((z) => Math.max(1, Number((z - 0.25).toFixed(2))))}
              className="rounded p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] disabled:opacity-35 cursor-pointer"
            >
              <ZoomOut className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
            <button
              type="button"
              onClick={() => setZoom(1)}
              className="min-w-[40px] rounded px-1 py-0.5 font-mono text-[10px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] cursor-pointer"
            >
              {Math.round(zoom * 100)}%
            </button>
            <button
              type="button"
              aria-label="Zoom in"
              disabled={zoom >= 2.5}
              onClick={() => setZoom((z) => Math.min(2.5, Number((z + 0.25).toFixed(2))))}
              className="rounded p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] disabled:opacity-35 cursor-pointer"
            >
              <ZoomIn className="h-3.5 w-3.5" aria-hidden="true" />
            </button>
            {shownUrl && (
              <button
                type="button"
                aria-label="Expand preview fullscreen"
                onClick={() => setExpanded(true)}
                className="rounded p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] cursor-pointer"
              >
                <Maximize2 className="h-3.5 w-3.5" aria-hidden="true" />
              </button>
            )}
          </div>
        </div>
      </div>

      {/* Main Immersive Observation Stage */}
      <div className="relative min-h-[260px] flex-1 overflow-auto bg-[#060708] flex items-center justify-center p-3">
        {shownUrl ? (
          compareMode && compareBeforeFrame ? (
            <div className="relative h-full w-full max-w-[1280px] select-none overflow-hidden rounded-[var(--radius-sm)] border border-[var(--border)]">
              <img
                src={shownUrl}
                alt="Latest desktop capture"
                className="h-full w-full object-contain"
              />
              <div
                className="pointer-events-none absolute inset-0 overflow-hidden"
                style={{ clipPath: `inset(0 ${100 - splitPct}% 0 0)` }}
              >
                <img
                  src={compareBeforeFrame.data_url}
                  alt="Previous desktop capture"
                  className="h-full w-full object-contain"
                />
              </div>
              <div
                className="pointer-events-none absolute inset-y-0 w-[1px] bg-white/80"
                style={{ left: `${splitPct}%` }}
                aria-hidden="true"
              />
              <span className="pointer-events-none absolute left-2 top-2 rounded bg-black/75 px-2 py-0.5 font-mono text-[10px] text-white">
                Before #{compareBeforeFrame.frame_id}
              </span>
              <span className="pointer-events-none absolute right-2 top-2 rounded bg-black/75 px-2 py-0.5 font-mono text-[10px] text-white">
                After #{primaryFrame?.frame_id ?? capture?.frame_id ?? "live"}
              </span>
              <input
                type="range"
                min={0}
                max={100}
                value={splitPct}
                onChange={(e) => setSplitPct(Number(e.target.value))}
                aria-label="Before and after comparison slider"
                className="absolute inset-x-4 bottom-3 cursor-pointer accent-white"
              />
            </div>
          ) : (
            <div
              className="relative inline-block max-h-full max-w-full transition-transform duration-150 origin-center"
              style={{ transform: zoom === 1 ? undefined : `scale(${zoom})` }}
            >
              <img
                src={shownUrl}
                alt="Live desktop capture surface"
                className="block max-h-[380px] max-w-full object-contain rounded-[var(--radius-xs)] border border-[var(--border)]"
              />

              {/* Visual Target & Annotation Overlay Layer (strict monochrome + subtle white reticle) */}
              {showOverlay && (annotations.length > 0 || groundedCandidates.length > 0) && (
                <div className="pointer-events-none absolute inset-0" aria-label="Detected UI element annotations">
                  {annotations.map((el) => {
                    const left = (el.bbox.x / Math.max(origW, 1)) * 100;
                    const top = (el.bbox.y / Math.max(origH, 1)) * 100;
                    const width = (el.bbox.width / Math.max(origW, 1)) * 100;
                    const height = (el.bbox.height / Math.max(origH, 1)) * 100;
                    return (
                      <div
                        key={`ann-${el.id}`}
                        style={{
                          left: `${Math.max(0, Math.min(left, 98))}%`,
                          top: `${Math.max(0, Math.min(top, 98))}%`,
                          width: `${Math.max(1, Math.min(width, 100 - left))}%`,
                          height: `${Math.max(1, Math.min(height, 100 - top))}%`,
                        }}
                        className="absolute rounded-[2px] border border-white/55 bg-white/5"
                      >
                        <span className="absolute -top-4 left-0 max-w-[140px] truncate rounded-[2px] bg-[#14161B]/90 px-1 py-px font-mono text-[9px] text-[#F4F4F2] border border-white/25">
                          {el.label}
                        </span>
                      </div>
                    );
                  })}

                  {groundedCandidates.map((cand, idx) => {
                    const isHi = cand.id === highlightedCandidateId || (highlightedCandidateId == null && idx === 0);
                    const left = (cand.bbox.x / Math.max(origW, 1)) * 100;
                    const top = (cand.bbox.y / Math.max(origH, 1)) * 100;
                    const width = (cand.bbox.width / Math.max(origW, 1)) * 100;
                    const height = (cand.bbox.height / Math.max(origH, 1)) * 100;
                    return (
                      <button
                        key={`cand-${cand.id}`}
                        type="button"
                        onClick={() => onSelectCandidate(cand)}
                        style={{
                          left: `${Math.max(0, Math.min(left, 98))}%`,
                          top: `${Math.max(0, Math.min(top, 98))}%`,
                          width: `${Math.max(1.5, Math.min(width, 100 - left))}%`,
                          height: `${Math.max(1.5, Math.min(height, 100 - top))}%`,
                        }}
                        className={cn(
                          "pointer-events-auto absolute rounded-[2px] cursor-pointer transition-colors",
                          isHi
                            ? "border-2 border-[#F4F4F2] bg-white/15"
                            : "border border-dashed border-white/60 bg-white/5 hover:border-white"
                        )}
                        title={`${cand.label} (${Math.round(cand.score * 100)}% · ${cand.source})`}
                      >
                        <span className="absolute -top-5 left-0 whitespace-nowrap rounded-[2px] bg-[#F4F4F2] px-1.5 py-px font-mono text-[9px] font-medium text-[#08090B]">
                          #{idx + 1} {cand.label.slice(0, 18)} · {Math.round(cand.score * 100)}%
                        </span>
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          )
        ) : (
          <div className="flex max-w-[440px] flex-col items-center gap-3 px-6 text-center">
            <div className="flex h-12 w-12 items-center justify-center rounded-full border border-[var(--border)] bg-[var(--bg-surface)]">
              <Monitor className="h-5 w-5 text-[var(--text-secondary)]" aria-hidden="true" />
            </div>
            <p className="text-[14px] font-medium text-[var(--text-primary)]">
              {isTauriRuntime() ? "Ready to observe your desktop" : "Desktop preview offline in browser"}
            </p>
            <p className="text-[12.5px] leading-[1.5] text-[var(--text-secondary)]">
              {isTauriRuntime()
                ? "Click Capture or enter a command below. ALPHA VISION uses real Win32 capture, HUD exclusion, OCR, and UI Automation — never placeholder images."
                : "Launch ALPHA CODE Desktop via Tauri to capture your live display and run computer-use workflows."}
            </p>
            {isTauriRuntime() && (
              <Button variant="secondary" size="sm" onClick={onCapture}>
                <RefreshCw className="h-3 w-3" aria-hidden="true" />
                Capture current screen
              </Button>
            )}
          </div>
        )}

        {captureError && (
          <div
            role="alert"
            className="absolute bottom-3 left-3 right-3 rounded-[var(--radius-sm)] border border-[var(--error-border)] bg-[var(--bg-composer)] px-3 py-2 text-[12px] text-[var(--error)]"
          >
            {captureError}
          </div>
        )}
      </div>

      {/* Retained Screenshot History Filmstrip */}
      {snapshots.length > 0 && (
        <div className="flex items-center gap-2 border-t border-[var(--border-subtle)] bg-[var(--bg-sidebar)] px-3 py-2 overflow-x-auto">
          <div className="flex shrink-0 flex-col gap-0.5 pr-2 border-r border-[var(--border-subtle)]">
            <span className="font-mono text-[9.5px] uppercase tracking-[0.1em] text-[var(--text-tertiary)]">
              History ({snapshots.length})
            </span>
            <button
              type="button"
              onClick={onClearSnapshots}
              className="inline-flex items-center gap-1 text-[10px] text-[var(--text-secondary)] hover:text-[var(--error)] cursor-pointer"
            >
              <Trash2 className="h-2.5 w-2.5" aria-hidden="true" />
              Clear
            </button>
          </div>
          {snapshots.map((snap) => {
            const active = (primaryFrame?.frame_id ?? null) === snap.frame_id;
            return (
              <button
                key={snap.frame_id}
                type="button"
                onClick={() => onSelectSnapshot(snap)}
                className={cn(
                  "group relative h-12 w-20 shrink-0 overflow-hidden rounded-[var(--radius-xs)] border transition-colors cursor-pointer",
                  active
                    ? "border-[var(--text-primary)]"
                    : "border-[var(--border-subtle)] opacity-70 hover:opacity-100 hover:border-[var(--border)]"
                )}
                title={`#${snap.frame_id} · ${snap.active_window_title ?? "display"} · ${new Date(snap.captured_at_ms).toLocaleTimeString()}`}
              >
                <img src={snap.data_url} alt={`Capture ${snap.frame_id}`} className="h-full w-full object-cover" />
                <span className="absolute bottom-0 inset-x-0 bg-black/70 px-1 py-px font-mono text-[8.5px] text-white truncate">
                  #{snap.frame_id}
                </span>
              </button>
            );
          })}
        </div>
      )}

      {/* Fullscreen Preview Modal */}
      {expanded && shownUrl && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label="Fullscreen desktop observation"
          className="fixed inset-0 z-50 flex flex-col bg-black/95 p-4"
          onClick={() => setExpanded(false)}
        >
          <div className="mb-2 flex items-center justify-between text-white/80" onClick={(e) => e.stopPropagation()}>
            <span className="font-mono text-[11px]">
              Frame #{primaryFrame?.frame_id ?? capture?.frame_id ?? "live"} · {origW}×{origH}
            </span>
            <button
              type="button"
              onClick={() => setExpanded(false)}
              aria-label="Exit fullscreen preview"
              className="inline-flex h-8 items-center gap-1 rounded-[var(--radius-sm)] border border-white/20 px-2.5 text-[11.5px] text-white hover:bg-white/10 cursor-pointer"
            >
              <Minimize2 className="h-3.5 w-3.5" aria-hidden="true" />
              Close
              <X className="h-3.5 w-3.5 ml-0.5" aria-hidden="true" />
            </button>
          </div>
          <div className="flex min-h-0 flex-1 items-center justify-center" onClick={(e) => e.stopPropagation()}>
            <img src={shownUrl} alt="Fullscreen desktop capture" className="max-h-full max-w-full object-contain" />
          </div>
        </div>
      )}
    </div>
  );
}
