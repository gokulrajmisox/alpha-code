import type { ArcadeGameController } from "./endlessRunner";

const BEST_KEY = "alpha-arcade-best-racing-v1";

function loadBest(): number {
  try {
    return Number(window.localStorage.getItem(BEST_KEY) || "0") || 0;
  } catch {
    return 0;
  }
}

function saveBest(val: number): void {
  try {
    window.localStorage.setItem(BEST_KEY, String(Math.floor(val)));
  } catch {
    // ignore
  }
}

interface TrafficCar {
  lane: number; // 0, 1, 2
  x: number; // logical 0..640 moving left
  color: string;
}

export function createPixelRacing(onSfx: (kind: "jump" | "hit" | "score") => void): ArcadeGameController {
  let lane = 1;
  let boost = false;
  let speed = 250;
  let distance = 0;
  let highScore = loadBest();
  let lastPass = 0;
  let roadScroll = 0;
  let spawnTimer = 0.8;
  let gameOver = false;
  let traffic: TrafficCar[] = [];

  const reset = () => {
    lane = 1;
    boost = false;
    speed = 250;
    distance = 0;
    lastPass = 0;
    roadScroll = 0;
    spawnTimer = 0.8;
    gameOver = false;
    traffic = [];
  };

  const step = (dt: number) => {
    if (gameOver) return;
    const c = Math.min(dt, 0.05);
    const activeSpeed = (boost ? 1.55 : 1) * speed;
    speed = Math.min(460, speed + c * 9);
    distance += c * activeSpeed * 0.06;
    roadScroll = (roadScroll + activeSpeed * c) % 44;

    const passMilestone = Math.floor(distance / 100);
    if (passMilestone > lastPass) {
      lastPass = passMilestone;
      onSfx("score");
    }

    if (distance > highScore) {
      highScore = Math.floor(distance);
      saveBest(highScore);
    }

    spawnTimer -= c;
    if (spawnTimer <= 0) {
      const nextLane = Math.floor(Math.random() * 3);
      const colors = ["#F87171", "#FBBF24", "#A78BFA", "#34D399"];
      traffic.push({
        lane: nextLane,
        x: 660,
        color: colors[Math.floor(Math.random() * colors.length)],
      });
      spawnTimer = Math.max(0.45, 1.05 - activeSpeed / 780) + Math.random() * 0.35;
    }

    traffic.forEach((car) => {
      car.x -= activeSpeed * c * 0.92;
    });
    traffic = traffic.filter((car) => car.x > -48);

    // Player car occupies x = 66..106 in current lane
    for (const car of traffic) {
      if (car.lane === lane && car.x < 102 && car.x + 34 > 68) {
        gameOver = true;
        onSfx("hit");
        break;
      }
    }
  };

  const render = (ctx: CanvasRenderingContext2D, w: number, h: number, accent: string) => {
    const sx = w / 640;
    const laneTop = 18;
    const laneH = (h - 36) / 3;

    ctx.clearRect(0, 0, w, h);

    // Road bed
    ctx.fillStyle = "rgba(15, 23, 42, 0.36)";
    ctx.fillRect(0, laneTop, w, h - 36);

    // Curbs
    ctx.fillStyle = "rgba(255,255,255,0.22)";
    ctx.fillRect(0, laneTop - 2, w, 2);
    ctx.fillRect(0, h - 18, w, 2);

    // Dashed lane dividers
    ctx.fillStyle = "rgba(255,255,255,0.28)";
    for (let l = 1; l <= 2; l++) {
      const ly = laneTop + l * laneH;
      for (let rx = -roadScroll; rx < 640; rx += 44) {
        ctx.fillRect(rx * sx, ly - 1, 22 * sx, 2);
      }
    }

    // Traffic cars
    for (const car of traffic) {
      const cy = laneTop + car.lane * laneH + laneH * 0.22;
      const ch = laneH * 0.56;
      const cx = car.x * sx;
      ctx.fillStyle = car.color;
      ctx.beginPath();
      ctx.roundRect(cx, cy, 34 * sx, ch, 4);
      ctx.fill();
      ctx.fillStyle = "rgba(0,0,0,0.45)";
      ctx.fillRect(cx + 6 * sx, cy + 3, 9 * sx, ch - 6);
    }

    // Player car
    const py = laneTop + lane * laneH + laneH * 0.2;
    const ph = laneH * 0.6;
    const px = 66 * sx;
    ctx.fillStyle = accent;
    ctx.beginPath();
    ctx.roundRect(px, py, 38 * sx, ph, 5);
    ctx.fill();
    ctx.fillStyle = "#FFFFFF";
    ctx.fillRect(px + 25 * sx, py + 3, 7 * sx, ph - 6);
    if (boost) {
      ctx.fillStyle = "#38BDF8";
      ctx.fillRect(px - 10 * sx, py + ph * 0.3, 10 * sx, ph * 0.4);
    }

    if (gameOver) {
      ctx.fillStyle = "rgba(8,9,12,0.6)";
      ctx.fillRect(0, 0, w, h);
      ctx.fillStyle = "#FFFFFF";
      ctx.font = "600 13px 'Geist Mono', monospace";
      ctx.textAlign = "center";
      ctx.fillText("CRASH  ·  PRESS SPACE / R TO RETRY", w / 2, h / 2 + 4);
      ctx.textAlign = "left";
    }
  };

  const onKeyDown = (code: string) => {
    if (gameOver && (code === "Space" || code === "KeyR" || code === "Enter")) {
      reset();
      return true;
    }
    if (code === "ArrowUp" || code === "KeyW") {
      lane = Math.max(0, lane - 1);
      onSfx("jump");
      return true;
    }
    if (code === "ArrowDown" || code === "KeyS") {
      lane = Math.min(2, lane + 1);
      onSfx("jump");
      return true;
    }
    if (code === "ArrowRight" || code === "KeyD" || code === "Space") {
      boost = true;
      return true;
    }
    return false;
  };

  const onKeyUp = (code: string) => {
    if (code === "ArrowRight" || code === "KeyD" || code === "Space") boost = false;
  };

  return {
    step,
    render,
    onKeyDown,
    onKeyUp,
    reset,
    getScore: () => Math.floor(distance),
    getHighScore: () => Math.floor(highScore),
    isGameOver: () => gameOver,
  };
}
