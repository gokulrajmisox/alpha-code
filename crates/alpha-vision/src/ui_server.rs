use crate::AlphaVisionRuntime;
use crate::config::VisionProviderKind;
use crate::platform::{CaptureTarget, DesktopAction, Rect};
use crate::safety::ActionExecutionContext;
use anyhow::Result;
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

pub async fn serve_http(runtime: Arc<AlphaVisionRuntime>, bind_addr: &str) -> Result<()> {
    let listener = TcpListener::bind(bind_addr).await?;
    serve_with_listener(runtime, listener).await
}

pub async fn serve_with_listener(
    runtime: Arc<AlphaVisionRuntime>,
    listener: TcpListener,
) -> Result<()> {
    loop {
        let (stream, _) = listener.accept().await?;
        let rt = Arc::clone(&runtime);
        tokio::spawn(async move {
            let _ = handle_connection(rt, stream).await;
        });
    }
}

async fn handle_connection(runtime: Arc<AlphaVisionRuntime>, mut stream: TcpStream) -> Result<()> {
    let mut buf = vec![0u8; 65536];
    let n = stream.read(&mut buf).await?;
    if n == 0 {
        return Ok(());
    }
    let raw = &buf[..n];
    let header_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|p| p + 4)
        .unwrap_or(raw.len());
    let head = String::from_utf8_lossy(&raw[..header_end]);
    let mut lines = head.lines();
    let req_line = lines.next().unwrap_or("");
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let path = parts.next().unwrap_or("/");
    let body_str = String::from_utf8_lossy(&raw[header_end..]).to_string();

    let (status_code, content_type, body) = dispatch_request(&runtime, method, path, &body_str);
    let header = format!(
        "HTTP/1.1 {status_code}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes()).await?;
    stream.write_all(body.as_bytes()).await?;
    stream.flush().await?;
    Ok(())
}

pub fn dispatch_request(
    runtime: &AlphaVisionRuntime,
    method: &str,
    path: &str,
    body: &str,
) -> (&'static str, &'static str, String) {
    match (method, path) {
        ("GET", "/") => ("200 OK", "text/html; charset=utf-8", ALPHA_VISION_HTML.to_string()),
        ("GET", "/api/status") => {
            let status = runtime.status();
            let preview_b64 = status
                .last_frame
                .as_ref()
                .map(|f| format!("data:{};base64,{}", f.mime_type, STANDARD.encode(&f.image_bytes)));
            let payload = json!({
                "status": status,
                "preview_data_url": preview_b64
            });
            ("200 OK", "application/json", payload.to_string())
        }
        ("GET", "/api/windows") => {
            let monitors = runtime.list_monitors().unwrap_or_default();
            let windows = runtime.list_windows().unwrap_or_default();
            (
                "200 OK",
                "application/json",
                json!({ "monitors": monitors, "windows": windows }).to_string(),
            )
        }
        ("POST", "/api/observe") => {
            let v: Value = serde_json::from_str(body).unwrap_or_else(|_| json!({}));
            let target = match v.get("target").and_then(Value::as_str).unwrap_or("primary_monitor") {
                "virtual_desktop" => CaptureTarget::VirtualDesktop,
                "active_window" => CaptureTarget::ActiveWindow,
                "monitor" => v
                    .get("target_id")
                    .and_then(Value::as_str)
                    .map(|id| CaptureTarget::Monitor(id.to_string()))
                    .unwrap_or(CaptureTarget::PrimaryMonitor),
                "window" => v
                    .get("target_id")
                    .and_then(|x| x.as_u64().or_else(|| x.as_str().and_then(|s| s.parse().ok())))
                    .map(CaptureTarget::Window)
                    .unwrap_or(CaptureTarget::ActiveWindow),
                _ => CaptureTarget::PrimaryMonitor,
            };
            match runtime.observe("ui_operator", target, None) {
                Ok(frame) => {
                    let preview = format!(
                        "data:{};base64,{}",
                        frame.mime_type,
                        STANDARD.encode(&frame.image_bytes)
                    );
                    (
                        "200 OK",
                        "application/json",
                        json!({ "frame": frame, "preview_data_url": preview }).to_string(),
                    )
                }
                Err(e) => ("400 Bad Request", "application/json", json!({ "error": e.to_string() }).to_string()),
            }
        }
        ("GET", "/api/perception") => {
            match runtime.observe_perception("ui_operator", CaptureTarget::PrimaryMonitor) {
                Ok(obs) => ("200 OK", "application/json", serde_json::to_string(&obs).unwrap_or_default()),
                Err(e) => ("409 Conflict", "application/json", json!({ "error": e.to_string() }).to_string()),
            }
        }
        ("GET", "/api/frames") => {
            let frames = runtime.frame_history();
            ("200 OK", "application/json", json!({ "frames": frames }).to_string())
        }
        ("GET", "/api/audit") => {
            let status = runtime.status();
            ("200 OK", "application/json", json!({ "audit_tail": status.safety.audit_tail }).to_string())
        }
        ("POST", "/api/policy") => {
            let v: Value = serde_json::from_str(body).unwrap_or_else(|_| json!({}));
            if let Some(prof_raw) = v.get("permission_profile").and_then(Value::as_str) {
                let profile = match prof_raw.trim().to_ascii_lowercase().as_str() {
                    "read_only" => crate::computer_use::PermissionProfile::ReadOnly,
                    "trusted" => crate::computer_use::PermissionProfile::Trusted,
                    _ => crate::computer_use::PermissionProfile::ApprovalRequired,
                };
                runtime.set_permission_profile(profile);
            }
            let local_only = v.get("local_only").and_then(Value::as_bool);
            if local_only.is_some() {
                let cur = runtime.status().provider;
                runtime.set_provider(cur.provider, Some(cur.model), local_only);
            }
            (
                "200 OK",
                "application/json",
                json!({
                    "ok": true,
                    "permission_profile": runtime.permission_profile(),
                    "local_only": runtime.status().provider.local_only
                })
                .to_string(),
            )
        }
        ("POST", "/api/verify-task") => {
            match serde_json::from_str::<crate::computer_use::VisionTaskRequest>(body) {
                Ok(req) => {
                    let result = runtime.run_verified_task(&req);
                    let code = match result.status.as_str() {
                        "completed" => "200 OK",
                        "needs_approval" | "blocked" | "stopped" | "paused" => "409 Conflict",
                        _ => "422 Unprocessable Entity",
                    };
                    (code, "application/json", serde_json::to_string(&result).unwrap_or_default())
                }
                Err(e) => ("400 Bad Request", "application/json", json!({ "error": format!("Invalid task request: {e}") }).to_string()),
            }
        }
        ("POST", "/api/pause") => {
            runtime.pause("ui_operator", "Paused from ALPHA VISION console");
            ("200 OK", "application/json", json!({ "state": "PAUSED" }).to_string())
        }
        ("POST", "/api/resume") => match runtime.resume("ui_operator") {
            Ok(()) => ("200 OK", "application/json", json!({ "state": "IDLE" }).to_string()),
            Err(e) => ("409 Conflict", "application/json", json!({ "error": e.to_string() }).to_string()),
        },
        ("POST", "/api/stop") => {
            runtime.emergency_stop("ui_operator", "Emergency stop triggered from console");
            ("200 OK", "application/json", json!({ "state": "STOPPED" }).to_string())
        }
        ("POST", "/api/reset") => {
            runtime.reset_after_stop("ui_operator");
            ("200 OK", "application/json", json!({ "state": "IDLE" }).to_string())
        }
        ("POST", "/api/provider") => {
            let v: Value = serde_json::from_str(body).unwrap_or_else(|_| json!({}));
            let provider = v
                .get("provider")
                .and_then(|p| p.as_str())
                .map(VisionProviderKind::parse)
                .unwrap_or(VisionProviderKind::Ollama);
            let model = v.get("model").and_then(|m| m.as_str()).map(str::to_string);
            let local_only = v.get("local_only").and_then(|b| b.as_bool());
            runtime.set_provider(provider, model, local_only);
            ("200 OK", "application/json", json!({ "ok": true }).to_string())
        }
        ("POST", "/api/confirm") => {
            let v: Value = serde_json::from_str(body).unwrap_or_else(|_| json!({}));
            let ticket_id = v.get("ticket_id").and_then(|t| t.as_u64()).unwrap_or(0);
            match runtime.confirm_pending_physically(ticket_id, true) {
                Ok(state) => ("200 OK", "application/json", json!({ "state": state }).to_string()),
                Err(e) => ("409 Conflict", "application/json", json!({ "error": e.to_string() }).to_string()),
            }
        }
        ("POST", "/api/deny") => {
            runtime.deny_pending_confirmation("physical_user");
            ("200 OK", "application/json", json!({ "state": "PAUSED" }).to_string())
        }
        ("POST", "/api/command") => {
            let v: Value = serde_json::from_str(body).unwrap_or_else(|_| json!({}));
            let text = v.get("text").and_then(|t| t.as_str()).unwrap_or("").trim();
            let destructive = v.get("destructive").and_then(|b| b.as_bool()).unwrap_or(false);
            let action = runtime
                .parse_voice_or_text_command(text)
                .unwrap_or(DesktopAction::TypeText {
                    text: text.to_string(),
                });
            let fg = runtime.foreground_window();
            let last_frame = runtime.status().last_frame;
            let ctx = ActionExecutionContext {
                agent_id: "ui_operator".to_string(),
                reference_frame_id: last_frame.as_ref().map(|f| f.frame_id),
                expected_window_id: fg.as_ref().map(|w| w.id),
                expected_window_rect: fg.as_ref().map(|w| w.rect),
                explicit_destructive: destructive,
            };
            match runtime.act(action, ctx, None) {
                Ok(state) => ("200 OK", "application/json", json!({ "state": state }).to_string()),
                Err(e) => ("409 Conflict", "application/json", json!({ "error": e.to_string() }).to_string()),
            }
        }
        ("POST", "/api/annotate") => {
            let v: Value = serde_json::from_str(body).unwrap_or_else(|_| json!({}));
            let label = v.get("label").and_then(|s| s.as_str()).unwrap_or("target").to_string();
            let rect = Rect {
                x: v.get("x").and_then(|n| n.as_i64()).unwrap_or(20) as i32,
                y: v.get("y").and_then(|n| n.as_i64()).unwrap_or(20) as i32,
                width: v.get("width").and_then(|n| n.as_i64()).unwrap_or(160).max(1) as i32,
                height: v.get("height").and_then(|n| n.as_i64()).unwrap_or(48).max(1) as i32,
            };
            let ann = runtime.annotate(label, rect, None, "ui_operator".to_string());
            ("200 OK", "application/json", serde_json::to_string(&ann).unwrap_or_default())
        }
        ("POST", "/api/voice") => {
            let v: Value = serde_json::from_str(body).unwrap_or_else(|_| json!({}));
            let active = v.get("mic_streaming").and_then(|b| b.as_bool()).unwrap_or(false);
            runtime.set_mic_streaming(active);
            let actual = runtime.status().voice.mic_streaming;
            ("200 OK", "application/json", json!({ "mic_streaming": actual, "voice_mode": runtime.status().voice.mode.as_str() }).to_string())
        }
        _ => ("404 Not Found", "application/json", json!({ "error": "not found" }).to_string()),
    }
}

const ALPHA_VISION_HTML: &str = r##"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>ALPHA VISION — Desktop Control Console</title>
<style>
  :root {
    --obsidian: #090A0C;
    --panel: #15171B;
    --panel-alt: #1C2028;
    --ivory: #F3F3EF;
    --ivory-dim: #A6ADB8;
    --steel: #A6ADB8;
    --periwinkle: #A7B5FF;
    --danger: #FF7777;
    --warn: #F0C46C;
    --ok: #B9F27C;
    --font-display: 'Space Grotesk', 'General Sans', system-ui, -apple-system, sans-serif;
    --font-mono: 'JetBrains Mono', ui-monospace, SFMono-Regular, Menlo, monospace;
  }
  * { box-sizing: border-box; }
  body {
    margin: 0;
    background: var(--obsidian);
    color: var(--ivory);
    font-family: var(--font-display);
    line-height: 1.45;
  }
  @media (prefers-reduced-motion: reduce) {
    *, *::before, *::after { transition: none !important; animation: none !important; }
  }
  @media (forced-colors: active) {
    .panel, .btn, .badge { border: 1px solid CanvasText; }
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 14px 22px;
    border-bottom: 1px solid var(--steel);
    background: var(--panel);
  }
  .brand { display: flex; align-items: center; gap: 12px; }
  .brand h1 { margin: 0; font-size: 1.05rem; letter-spacing: 0.08em; font-weight: 600; }
  .mono { font-family: var(--font-mono); font-size: 0.8rem; }
  .badge {
    display: inline-flex; align-items: center; gap: 6px;
    padding: 4px 10px; border: 1px solid var(--steel); border-radius: 4px;
    background: var(--panel-alt); color: var(--ivory);
  }
  .badge.accent { border-color: var(--periwinkle); color: var(--periwinkle); }
  .privacy-bar {
    display: flex; flex-wrap: wrap; gap: 10px; align-items: center;
    padding: 10px 22px; border-bottom: 1px solid var(--steel);
    background: #0E121A; color: var(--ivory-dim);
  }
  .grid {
    display: grid;
    grid-template-columns: minmax(0, 1.6fr) minmax(320px, 1fr);
    gap: 16px;
    padding: 18px 22px;
    max-width: 1440px;
    margin: 0 auto;
  }
  @media (max-width: 980px) { .grid { grid-template-columns: 1fr; } }
  .panel {
    background: var(--panel);
    border: 1px solid var(--steel);
    border-radius: 6px;
    padding: 14px 16px;
    transition: border-color 140ms ease;
  }
  .panel h2 {
    margin: 0 0 10px 0;
    font-size: 0.85rem;
    text-transform: uppercase;
    letter-spacing: 0.09em;
    color: var(--ivory-dim);
  }
  .preview-box {
    position: relative;
    background: #07090D;
    border: 1px solid var(--steel);
    border-radius: 4px;
    min-height: 360px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }
  .preview-box img { max-width: 100%; height: auto; display: block; }
  .controls { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 12px; }
  .btn {
    background: var(--panel-alt);
    color: var(--ivory);
    border: 1px solid var(--steel);
    border-radius: 4px;
    padding: 7px 13px;
    font-family: var(--font-display);
    font-size: 0.85rem;
    cursor: pointer;
    transition: border-color 120ms ease, background 120ms ease;
  }
  .btn:hover { border-color: var(--periwinkle); }
  .btn.primary { border-color: var(--periwinkle); color: var(--periwinkle); }
  .btn.danger { border-color: var(--danger); color: var(--danger); }
  .field-row { display: flex; gap: 8px; margin-top: 8px; flex-wrap: wrap; }
  input, select {
    background: #090B10;
    color: var(--ivory);
    border: 1px solid var(--steel);
    border-radius: 4px;
    padding: 7px 10px;
    font-family: var(--font-mono);
    font-size: 0.82rem;
  }
  input[type="text"] { flex: 1; min-width: 180px; }
  .audit-list {
    max-height: 230px;
    overflow-y: auto;
    border-top: 1px solid var(--steel);
    margin-top: 8px;
    padding-top: 8px;
  }
  .audit-item {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    padding: 4px 0;
    border-bottom: 1px solid #1C2230;
    font-size: 0.78rem;
  }
  .overlay {
    position: fixed;
    inset: 0;
    background: rgba(7, 9, 13, 0.84);
    display: none;
    align-items: center;
    justify-content: center;
    z-index: 50;
  }
  .overlay.active { display: flex; }
  .modal {
    background: var(--panel);
    border: 1px solid var(--warn);
    border-radius: 6px;
    padding: 20px;
    max-width: 480px;
    width: 92%;
  }
</style>
</head>
<body>
<header>
  <div class="brand">
    <h1>ALPHA VISION</h1>
    <span id="state-badge" class="badge accent mono">STATE: IDLE</span>
    <span id="agent-badge" class="badge mono">AGENT: unassigned</span>
    <span id="window-badge" class="badge mono">ACTIVE APP: none</span>
  </div>
  <div class="controls" style="margin-top:0">
    <button id="btn-observe" class="btn primary" onclick="observeNow()">Observe Screen</button>
    <button id="btn-pause" class="btn" onclick="postAction('/api/pause')">Pause</button>
    <button id="btn-resume" class="btn" onclick="postAction('/api/resume')">Resume</button>
    <button id="btn-stop" class="btn danger" onclick="postAction('/api/stop')">Emergency Stop (Esc×2)</button>
  </div>
</header>

<div class="privacy-bar mono">
  <span id="priv-capture">CAPTURE: idle (on-demand only)</span>
  <span id="priv-mic">MIC: off</span>
  <span id="priv-provider">PROVIDER: ollama (local)</span>
  <span id="priv-hud">HUD EXCLUSION: active</span>
</div>

<main class="grid">
  <section class="panel">
    <h2>Live Screen Preview &amp; Active Surface</h2>
    <div id="preview-box" class="preview-box">
      <span class="mono" style="color:var(--ivory-dim)">No frame captured yet. Click Observe Screen to capture on demand.</span>
    </div>
    <div class="controls">
      <input id="cmd-input" type="text" placeholder="Enter desktop instruction (e.g. click 320,240 or type hello)" />
      <label class="mono" style="display:flex;align-items:center;gap:6px;color:var(--ivory-dim)">
        <input id="cmd-destructive" type="checkbox" /> Destructive
      </label>
      <button id="btn-send-cmd" class="btn primary" onclick="sendCommand()">Run Command</button>
      <button id="btn-voice-toggle" class="btn" onclick="toggleMic()">Mic: Off</button>
    </div>
  </section>

  <aside style="display:flex;flex-direction:column;gap:16px">
    <section class="panel">
      <h2>Model &amp; Provider Routing</h2>
      <div class="field-row">
        <select id="provider-select" aria-label="Provider">
          <option value="ollama">Ollama (Local)</option>
          <option value="deepseek">DeepSeek</option>
          <option value="gemini_live">Gemini Live</option>
          <option value="openai_compatible">OpenAI-Compatible</option>
        </select>
        <input id="model-input" type="text" value="qwen2.5-vl" aria-label="Model" />
      </div>
      <div class="field-row" style="align-items:center;justify-content:space-between">
        <label class="mono" style="display:flex;align-items:center;gap:6px;color:var(--ivory-dim)">
          <input id="local-only-check" type="checkbox" /> Local-only loopback mode
        </label>
        <button class="btn" onclick="saveProvider()">Apply Provider</button>
      </div>
    </section>

    <section class="panel">
      <h2>Action History &amp; Safety Audit</h2>
      <div id="audit-list" class="audit-list mono"></div>
    </section>
  </aside>
</main>

<div id="confirm-overlay" class="overlay" role="dialog" aria-modal="true" aria-labelledby="confirm-title">
  <div class="modal">
    <h2 id="confirm-title" style="color:var(--warn);margin-top:0">Physical Human Confirmation Required</h2>
    <p id="confirm-summary" class="mono" style="color:var(--ivory)"></p>
    <p class="mono" style="color:var(--ivory-dim)">This destructive action entered REVIEWING and cannot be bypassed via MCP or synthetic input.</p>
    <div class="controls">
      <button id="btn-confirm-yes" class="btn primary" onclick="confirmPending()">Confirm Physically</button>
      <button id="btn-confirm-no" class="btn danger" onclick="denyPending()">Deny &amp; Pause</button>
    </div>
  </div>
</div>

<script>
let currentTicketId = null;
let micActive = false;
let lastEscAt = 0;

document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape') {
    const now = Date.now();
    if (now - lastEscAt <= 600) {
      postAction('/api/stop');
    }
    lastEscAt = now;
  }
});

async function refreshStatus() {
  const res = await fetch('/api/status');
  const data = await res.json();
  const s = data.status;
  document.getElementById('state-badge').textContent = 'STATE: ' + s.safety.state;
  const owner = s.safety.active_lease ? s.safety.active_lease.owner_agent_id : 'unassigned';
  document.getElementById('agent-badge').textContent = 'AGENT: ' + owner;
  const winTitle = s.active_window ? s.active_window.title : 'none';
  document.getElementById('window-badge').textContent = 'ACTIVE APP: ' + winTitle;
  document.getElementById('priv-capture').textContent = 'CAPTURE: ' + (s.screen_capture_active ? 'ACTIVE' : 'idle (on-demand)');
  document.getElementById('priv-mic').textContent = 'MIC: ' + (s.voice.mic_streaming ? 'STREAMING' : 'off (' + s.voice.mode + ')');
  document.getElementById('priv-provider').textContent = 'PROVIDER: ' + s.provider.provider + ' (' + s.provider.model + (s.provider.local_only ? ', LOCAL-ONLY' : '') + ')';
  document.getElementById('priv-hud').textContent = 'HUD EXCLUSION: ' + (s.hud_exclusion_active ? 'active' : 'off');

  if (data.preview_data_url) {
    document.getElementById('preview-box').innerHTML = '<img alt="Desktop preview" src="' + data.preview_data_url + '" />';
  }

  const auditEl = document.getElementById('audit-list');
  auditEl.innerHTML = (s.safety.audit_tail || []).slice().reverse().map(a =>
    '<div class="audit-item"><span>[' + a.state + '] ' + a.actor + ': ' + a.event + '</span><span>' + a.detail + '</span></div>'
  ).join('');

  const overlay = document.getElementById('confirm-overlay');
  if (s.safety.pending_confirmation) {
    currentTicketId = s.safety.pending_confirmation.ticket_id;
    document.getElementById('confirm-summary').textContent = s.safety.pending_confirmation.summary;
    overlay.classList.add('active');
  } else {
    currentTicketId = null;
    overlay.classList.remove('active');
  }
}

async function observeNow() {
  await fetch('/api/observe', { method: 'POST' });
  await refreshStatus();
}

async function postAction(url) {
  await fetch(url, { method: 'POST' });
  await refreshStatus();
}

async function saveProvider() {
  const provider = document.getElementById('provider-select').value;
  const model = document.getElementById('model-input').value;
  const local_only = document.getElementById('local-only-check').checked;
  await fetch('/api/provider', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ provider, model, local_only })
  });
  await refreshStatus();
}

async function sendCommand() {
  const text = document.getElementById('cmd-input').value;
  const destructive = document.getElementById('cmd-destructive').checked;
  await fetch('/api/command', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ text, destructive })
  });
  await refreshStatus();
}

async function confirmPending() {
  if (currentTicketId === null) return;
  await fetch('/api/confirm', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ ticket_id: currentTicketId })
  });
  await refreshStatus();
}

async function denyPending() {
  await fetch('/api/deny', { method: 'POST' });
  await refreshStatus();
}

async function toggleMic() {
  micActive = !micActive;
  await fetch('/api/voice', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ mic_streaming: micActive })
  });
  document.getElementById('btn-voice-toggle').textContent = micActive ? 'Mic: Streaming' : 'Mic: Off';
  await refreshStatus();
}

refreshStatus();
</script>
</body>
</html>
"##;
