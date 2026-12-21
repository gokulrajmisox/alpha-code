import { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { Gamepad2, Pause, Play, RotateCcw, Volume2, VolumeX, X } from "lucide-react";
import { useLayout } from "../../lib/layout-store";
import { useTheme } from "../../lib/theme";
import { cn } from "../../lib/utils";
import { createEndlessRunner, type ArcadeGameController } from "./endlessRunner";
import { createPixelRacing } from "./pixelRacing";
import { createSpaceShooter } from "./spaceShooter";

interface ExecutionArcadeProps {
  isRunning: boolean;
}

const GAME_META = [
  { id: "runner" as const, label: "Runner", hint: "Click game · Space/↑ Jump · ↓ Duck" },
  { id: "shooter" as const, label: "Shooter", hint: "Click game · A/D or ←/→ Move · Space Fire" },
  { id: "racing" as const, label: "Racing", hint: "Click game · ↑/↓ Lane · →/Space Boost" },
];

export function ExecutionArcade({ isRunning }: ExecutionArcadeProps) {
  const { arcadeEnabled, arcadeGame, setArcadeGame, arcadeManualOpen, setArcadeManualOpen } =
    useLayout();
  const { palette } = useTheme();
  const reduced = useReducedMotion();

  const [paused, setPaused] = useState(false);
  const [muted, setMuted] = useState(false);
  const [focused, setFocused] = useState(false);
  const [score, setScore] = useState(0);
  const [highScore, setHighScore] = useState(0);

  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const controllerRef = useRef<ArcadeGameController | null>(null);
  const audioCtxRef = useRef<AudioContext | null>(null);
  const mutedRef = useRef(muted);
  mutedRef.current = muted;

  const visible = (arcadeEnabled && isRunning) || arcadeManualOpen;

  const playSfx = useCallback((kind: "jump" | "hit" | "score") => {
    if (mutedRef.current || typeof window === "undefined") return;
    try {
      const AC =
        window.AudioContext ||
        (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
      if (!AC) return;
      if (!audioCtxRef.current) audioCtxRef.current = new AC();
      const ctx = audioCtxRef.current;
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();
      osc.connect(gain);
      gain.connect(ctx.destination);
      osc.type = kind === "hit" ? "sawtooth" : "triangle";
      osc.frequency.value = kind === "jump" ? 420 : kind === "score" ? 660 : 150;
      gain.gain.setValueAtTime(0.04, ctx.currentTime);
      gain.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + 0.08);
      osc.start();
      osc.stop(ctx.currentTime + 0.09);
    } catch {
      // audio optional
    }
  }, []);

  useEffect(() => {
    if (!visible) return;
    const ctrl =
      arcadeGame === "runner"
        ? createEndlessRunner(playSfx)
        : arcadeGame === "shooter"
          ? createSpaceShooter(playSfx)
          : createPixelRacing(playSfx);
    controllerRef.current = ctrl;
    setScore(ctrl.getScore());
    setHighScore(ctrl.getHighScore());
    setPaused(false);
    return () => {
      controllerRef.current = null;
    };
  }, [visible, arcadeGame, playSfx]);

  useEffect(() => {
    if (!visible) return;
    let rafId = 0;
    let lastTs = performance.now();
    let scoreTick = 0;

    const frame = (ts: number) => {
      const dt = (ts - lastTs) / 1000;
      lastTs = ts;
      const canvas = canvasRef.current;
      const ctrl = controllerRef.current;
      if (canvas && ctrl) {
        if (!paused) ctrl.step(dt);
        const ctx = canvas.getContext("2d");
        if (ctx) {
          // Use high-contrast cool midnight canvas so sprites stay sharp on both Platinum & Dark themes
          ctrl.render(ctx, canvas.width, canvas.height, palette.accent, "#E8F0FF");
        }
        scoreTick += dt;
        if (scoreTick >= 0.1) {
          scoreTick = 0;
          setScore(ctrl.getScore());
          setHighScore(ctrl.getHighScore());
        }
      }
      rafId = window.requestAnimationFrame(frame);
    };

    rafId = window.requestAnimationFrame(frame);
    return () => window.cancelAnimationFrame(rafId);
  }, [visible, paused, palette.accent]);

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    const ctrl = controllerRef.current;
    if (!ctrl) return;
    if (ctrl.onKeyDown(e.code)) {
      e.preventDefault();
      e.stopPropagation();
    }
  };

  const handleKeyUp = (e: React.KeyboardEvent<HTMLDivElement>) => {
    controllerRef.current?.onKeyUp(e.code);
  };

  const activeMeta = GAME_META.find((g) => g.id === arcadeGame) ?? GAME_META[0];

  return (
    <AnimatePresence initial={false}>
      {visible && (
        <motion.div
          initial={reduced ? false : { opacity: 0, height: 0, y: 8 }}
          animate={{ opacity: 1, height: "auto", y: 0 }}
          exit={reduced ? undefined : { opacity: 0, height: 0, y: 8 }}
          transition={{ duration: 0.2, ease: [0.22, 1, 0.36, 1] }}
          className="mb-2.5 overflow-hidden"
        >
          <div className="swiss-panel px-3 py-2.5">
            <div className="mb-2 flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Gamepad2 className="h-3.5 w-3.5 text-[var(--accent)]" />
                <span className="type-eyebrow text-[var(--text-primary)]">Arcade</span>
                <div className="flex items-center border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
                  {GAME_META.map((g) => (
                    <button
                      key={g.id}
                      type="button"
                      onClick={() => setArcadeGame(g.id)}
                      className={cn(
                        "px-2.5 py-1 text-[11px] font-medium transition-colors cursor-pointer",
                        arcadeGame === g.id
                          ? "bg-[var(--accent)] text-[var(--accent-ink)]"
                          : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                      )}
                    >
                      {g.label}
                    </button>
                  ))}
                </div>
              </div>

              <div className="flex items-center gap-2.5">
                <span className="font-mono text-[11px] text-[var(--text-secondary)]">
                  Score <strong className="text-[var(--text-primary)]">{score}</strong> · Best{" "}
                  {highScore}
                </span>
                <div className="flex items-center gap-0.5">
                  <button
                    type="button"
                    aria-label={paused ? "Resume game" : "Pause game"}
                    onClick={() => setPaused((p) => !p)}
                    className="rounded-full p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    {paused ? <Play className="h-3.5 w-3.5" /> : <Pause className="h-3.5 w-3.5" />}
                  </button>
                  <button
                    type="button"
                    aria-label="Restart game"
                    onClick={() => controllerRef.current?.reset()}
                    className="rounded-full p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    <RotateCcw className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    aria-label={muted ? "Unmute arcade" : "Mute arcade"}
                    onClick={() => setMuted((m) => !m)}
                    className="rounded-full p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    {muted ? <VolumeX className="h-3.5 w-3.5" /> : <Volume2 className="h-3.5 w-3.5" />}
                  </button>
                  <button
                    type="button"
                    aria-label="Collapse arcade"
                    onClick={() => setArcadeManualOpen(false)}
                    className="rounded-full p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    <X className="h-3.5 w-3.5" />
                  </button>
                </div>
              </div>
            </div>

            <div
              tabIndex={0}
              role="region"
              aria-label={`${activeMeta.label} mini game`}
              onFocus={() => setFocused(true)}
              onBlur={() => setFocused(false)}
              onKeyDown={handleKeyDown}
              onKeyUp={handleKeyUp}
              className={cn(
                "relative overflow-hidden rounded-[var(--radius-sm)] border bg-[#0E1629] outline-none cursor-pointer",
                focused ? "border-[var(--accent)]" : "border-[var(--border-subtle)]"
              )}
              onClick={(e) => e.currentTarget.focus()}
            >
              <canvas
                ref={canvasRef}
                width={640}
                height={128}
                className="block h-[112px] w-full"
              />
              {!focused && (
                <div className="pointer-events-none absolute right-2 bottom-1.5 rounded-full bg-black/55 px-2 py-0.5 font-mono text-[10px] text-white/85">
                  {activeMeta.hint}
                </div>
              )}
            </div>
          </div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
