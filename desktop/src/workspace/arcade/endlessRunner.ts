export interface ArcadeGameController {
  step: (dt: number) => void;
  render: (ctx: CanvasRenderingContext2D, w: number, h: number, accent: string, textColor: string) => void;
  onKeyDown: (code: string) => boolean;
  onKeyUp: (code: string) => void;
  reset: () => void;
  getScore: () => number;
  getHighScore: () => number;
  isGameOver: () => boolean;
}

const BEST_KEY = "alpha-arcade-best-runner-v1";

function loadBest(key: string): number {
  try {
    return Number(window.localStorage.getItem(key) || "0") || 0;
  } catch {
    return 0;
  }
}

function saveBest(key: string, val: number): void {
  try {
    window.localStorage.setItem(key, String(Math.floor(val)));
  } catch {
    // ignore
  }
}

interface Obstacle {
  x: number;
  w: number;
  h: number;
  aerial: boolean;
}

export function createEndlessRunner(onSfx: (kind: "jump" | "hit" | "score") => void): ArcadeGameController {
  let y = 0;
  let vy = 0;
  let ducking = false;
  let speed = 220;
  let score = 0;
  let lastMilestone = 0;
  let highScore = loadBest(BEST_KEY);
  let gameOver = false;
  let spawnTimer = 0.9;
  let groundOffset = 0;
  let obstacles: Obstacle[] = [];

  const reset = () => {
    y = 0;
    vy = 0;
    ducking = false;
    speed = 220;
    score = 0;
    lastMilestone = 0;
    gameOver = false;
    spawnTimer = 0.9;
    groundOffset = 0;
    obstacles = [];
  };

  const step = (dt: number) => {
    if (gameOver) return;
    const clamped = Math.min(dt, 0.05);
    speed = Math.min(480, speed + clamped * 11);
    score += clamped * (speed * 0.09);
    groundOffset = (groundOffset + speed * clamped) % 28;

    const milestone = Math.floor(score / 100);
    if (milestone > lastMilestone) {
      lastMilestone = milestone;
      onSfx("score");
    }

    if (score > highScore) {
      highScore = Math.floor(score);
      saveBest(BEST_KEY, highScore);
    }

    // Physics (y >= 0 above ground)
    const gravity = ducking ? -2200 : -1480;
    vy += gravity * clamped;
    y += vy * clamped;
    if (y < 0) {
      y = 0;
      vy = 0;
    }

    spawnTimer -= clamped;
    if (spawnTimer <= 0) {
      const aerial = score > 30 && Math.random() < 0.34;
      obstacles.push({
        x: 680,
        w: aerial ? 26 : 14 + Math.random() * 14,
        h: aerial ? 16 : 20 + Math.random() * 20,
        aerial,
      });
      spawnTimer = Math.max(0.55, 1.35 - speed / 680) + Math.random() * 0.55;
    }

    obstacles.forEach((o) => {
      o.x -= speed * clamped;
    });
    obstacles = obstacles.filter((o) => o.x + o.w > -20);

    // Collision check in logical runner space (player at x=48..68)
    const pLeft = 50;
    const pRight = 68;
    const pH = ducking && y < 4 ? 15 : 28;
    const pBottom = y;
    const pTop = y + pH;

    for (const o of obstacles) {
      const oBottom = o.aerial ? 22 : 0;
      const oTop = oBottom + o.h;
      if (pRight > o.x + 2 && pLeft < o.x + o.w - 2 && pTop > oBottom + 2 && pBottom < oTop - 2) {
        gameOver = true;
        onSfx("hit");
        break;
      }
    }
  };

  const render = (ctx: CanvasRenderingContext2D, w: number, h: number, accent: string, textColor: string) => {
    const scaleX = w / 640;
    const groundY = h - 22;

    ctx.clearRect(0, 0, w, h);

    // Subtle speed horizon grid
    ctx.strokeStyle = "rgba(148,163,184,0.16)";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(0, groundY);
    ctx.lineTo(w, groundY);
    ctx.stroke();

    ctx.strokeStyle = "rgba(148,163,184,0.22)";
    for (let gx = -groundOffset; gx < 640; gx += 28) {
      const x = gx * scaleX;
      ctx.beginPath();
      ctx.moveTo(x, groundY + 6);
      ctx.lineTo(x + 12 * scaleX, groundY + 6);
      ctx.stroke();
    }

    // Player capsule
    const pH = ducking && y < 4 ? 15 : 28;
    const pW = ducking && y < 4 ? 26 : 18;
    const px = 48 * scaleX;
    const py = groundY - y - pH;
    ctx.fillStyle = accent;
    ctx.beginPath();
    ctx.roundRect(px, py, pW, pH, 5);
    ctx.fill();

    // Eye visor glint
    ctx.fillStyle = "#FFFFFF";
    ctx.fillRect(px + pW - 6, py + 5, 4, 3);

    // Obstacles
    for (const o of obstacles) {
      const ox = o.x * scaleX;
      const oBottom = o.aerial ? 22 : 0;
      const oy = groundY - oBottom - o.h;
      ctx.fillStyle = o.aerial ? "#F59E0B" : textColor;
      ctx.globalAlpha = o.aerial ? 0.92 : 0.8;
      ctx.beginPath();
      ctx.roundRect(ox, oy, o.w * scaleX, o.h, 3);
      ctx.fill();
      ctx.globalAlpha = 1;
    }

    if (gameOver) {
      ctx.fillStyle = "rgba(8, 9, 12, 0.56)";
      ctx.fillRect(0, 0, w, h);
      ctx.fillStyle = "#FFFFFF";
      ctx.font = "600 13px 'Geist Mono', monospace";
      ctx.textAlign = "center";
      ctx.fillText("COLLISION  ·  PRESS SPACE / R TO RETRY", w / 2, h / 2 + 4);
      ctx.textAlign = "left";
    }
  };

  const onKeyDown = (code: string) => {
    if (gameOver && (code === "Space" || code === "ArrowUp" || code === "KeyR" || code === "Enter")) {
      reset();
      return true;
    }
    if (code === "Space" || code === "ArrowUp" || code === "KeyW") {
      if (y <= 1) {
        vy = 520;
        onSfx("jump");
      }
      return true;
    }
    if (code === "ArrowDown" || code === "KeyS") {
      ducking = true;
      return true;
    }
    return false;
  };

  const onKeyUp = (code: string) => {
    if (code === "ArrowDown" || code === "KeyS") ducking = false;
  };

  return {
    step,
    render,
    onKeyDown,
    onKeyUp,
    reset,
    getScore: () => Math.floor(score),
    getHighScore: () => Math.floor(highScore),
    isGameOver: () => gameOver,
  };
}
