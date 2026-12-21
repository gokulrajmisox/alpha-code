import type { ArcadeGameController } from "./endlessRunner";

const BEST_KEY = "alpha-arcade-best-shooter-v1";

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

interface Bullet {
  x: number;
  y: number;
}

interface Enemy {
  x: number;
  y: number;
  vx: number;
  w: number;
  h: number;
  hp: number;
}

interface Spark {
  x: number;
  y: number;
  vx: number;
  vy: number;
  life: number;
}

export function createSpaceShooter(onSfx: (kind: "jump" | "hit" | "score") => void): ArcadeGameController {
  let px = 320;
  let moveL = false;
  let moveR = false;
  let firing = false;
  let cooldown = 0;
  let spawnTimer = 0.6;
  let score = 0;
  let highScore = loadBest();
  let lives = 3;
  let gameOver = false;
  let bullets: Bullet[] = [];
  let enemies: Enemy[] = [];
  let sparks: Spark[] = [];

  const reset = () => {
    px = 320;
    moveL = false;
    moveR = false;
    firing = false;
    cooldown = 0;
    spawnTimer = 0.5;
    score = 0;
    lives = 3;
    gameOver = false;
    bullets = [];
    enemies = [];
    sparks = [];
  };

  const spawnBurst = (x: number, y: number) => {
    for (let i = 0; i < 6; i++) {
      const a = (Math.PI * 2 * i) / 6 + Math.random() * 0.4;
      const spd = 45 + Math.random() * 80;
      sparks.push({ x, y, vx: Math.cos(a) * spd, vy: Math.sin(a) * spd, life: 0.35 });
    }
  };

  const step = (dt: number) => {
    if (gameOver) return;
    const c = Math.min(dt, 0.05);
    const dir = (moveR ? 1 : 0) - (moveL ? 1 : 0);
    px = Math.max(24, Math.min(616, px + dir * 290 * c));

    cooldown -= c;
    if ((firing || cooldown <= -0.18) && cooldown <= 0) {
      bullets.push({ x: px, y: 102 });
      cooldown = firing ? 0.14 : 0.28;
      if (firing) onSfx("jump");
    }

    bullets.forEach((b) => {
      b.y -= 360 * c;
    });
    bullets = bullets.filter((b) => b.y > -10);

    spawnTimer -= c;
    if (spawnTimer <= 0) {
      const count = 1 + (score >= 120 ? 1 : 0);
      for (let i = 0; i < count; i++) {
        enemies.push({
          x: 40 + Math.random() * 560,
          y: -12 - i * 16,
          vx: (Math.random() - 0.5) * 60,
          w: 22,
          h: 14,
          hp: 1,
        });
      }
      spawnTimer = Math.max(0.45, 1.15 - score / 600);
    }

    for (const e of enemies) {
      e.y += (36 + Math.min(48, score * 0.1)) * c;
      e.x += e.vx * c;
      if (e.x < 16 || e.x > 624) e.vx *= -1;
    }

    // Bullet vs enemy
    const keptBullets: Bullet[] = [];
    for (const b of bullets) {
      let hit = false;
      for (const e of enemies) {
        if (e.hp > 0 && Math.abs(b.x - e.x) < e.w * 0.6 && Math.abs(b.y - e.y) < e.h * 0.8) {
          e.hp -= 1;
          hit = true;
          score += 10;
          if (score > highScore) {
            highScore = score;
            saveBest(highScore);
          }
          spawnBurst(e.x, e.y);
          onSfx("score");
          break;
        }
      }
      if (!hit) keptBullets.push(b);
    }
    bullets = keptBullets;
    enemies = enemies.filter((e) => e.hp > 0);

    // Enemy reaching bottom
    const remaining: Enemy[] = [];
    for (const e of enemies) {
      if (e.y > 120) {
        lives -= 1;
        onSfx("hit");
        if (lives <= 0) gameOver = true;
      } else {
        remaining.push(e);
      }
    }
    enemies = remaining;

    sparks.forEach((s) => {
      s.x += s.vx * c;
      s.y += s.vy * c;
      s.life -= c;
    });
    sparks = sparks.filter((s) => s.life > 0);
  };

  const render = (ctx: CanvasRenderingContext2D, w: number, h: number, accent: string, textColor: string) => {
    const sx = w / 640;
    const sy = h / 128;
    ctx.clearRect(0, 0, w, h);

    // Stars
    ctx.fillStyle = "rgba(255,255,255,0.22)";
    for (let i = 0; i < 18; i++) {
      ctx.fillRect(((i * 97 + score * 2) % 640) * sx, ((i * 53) % 120) * sy, 1.5, 1.5);
    }

    // Ship
    ctx.fillStyle = accent;
    ctx.beginPath();
    ctx.moveTo(px * sx, 98 * sy);
    ctx.lineTo((px - 12) * sx, 118 * sy);
    ctx.lineTo((px + 12) * sx, 118 * sy);
    ctx.closePath();
    ctx.fill();

    // Bullets
    ctx.fillStyle = "#38BDF8";
    for (const b of bullets) {
      ctx.fillRect(b.x * sx - 1.5, b.y * sy - 4, 3, 8);
    }

    // Enemies
    ctx.fillStyle = textColor;
    for (const e of enemies) {
      ctx.beginPath();
      ctx.roundRect((e.x - e.w / 2) * sx, (e.y - e.h / 2) * sy, e.w * sx, e.h * sy, 4);
      ctx.fill();
      ctx.fillStyle = accent;
      ctx.fillRect((e.x - 4) * sx, e.y * sy - 1, 8 * sx, 2.5);
      ctx.fillStyle = textColor;
    }

    // Sparks
    ctx.fillStyle = "#FBBF24";
    for (const s of sparks) {
      ctx.globalAlpha = Math.max(0, s.life * 2.5);
      ctx.fillRect(s.x * sx, s.y * sy, 3, 3);
    }
    ctx.globalAlpha = 1;

    // Lives pips
    for (let i = 0; i < lives; i++) {
      ctx.fillStyle = "#F87171";
      ctx.beginPath();
      ctx.arc(14 + i * 11, 12, 3.5, 0, Math.PI * 2);
      ctx.fill();
    }

    if (gameOver) {
      ctx.fillStyle = "rgba(8,9,12,0.6)";
      ctx.fillRect(0, 0, w, h);
      ctx.fillStyle = "#FFFFFF";
      ctx.font = "600 13px 'Geist Mono', monospace";
      ctx.textAlign = "center";
      ctx.fillText("WAVE BREACHED  ·  PRESS SPACE / R TO RETRY", w / 2, h / 2 + 4);
      ctx.textAlign = "left";
    }
  };

  const onKeyDown = (code: string) => {
    if (gameOver && (code === "Space" || code === "KeyR" || code === "Enter")) {
      reset();
      return true;
    }
    if (code === "ArrowLeft" || code === "KeyA") {
      moveL = true;
      return true;
    }
    if (code === "ArrowRight" || code === "KeyD") {
      moveR = true;
      return true;
    }
    if (code === "Space" || code === "ArrowUp" || code === "KeyW") {
      firing = true;
      return true;
    }
    return false;
  };

  const onKeyUp = (code: string) => {
    if (code === "ArrowLeft" || code === "KeyA") moveL = false;
    if (code === "ArrowRight" || code === "KeyD") moveR = false;
    if (code === "Space" || code === "ArrowUp" || code === "KeyW") firing = false;
  };

  return {
    step,
    render,
    onKeyDown,
    onKeyUp,
    reset,
    getScore: () => score,
    getHighScore: () => highScore,
    isGameOver: () => gameOver,
  };
}
