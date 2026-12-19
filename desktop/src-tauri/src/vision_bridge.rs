//! Embedded ALPHA VISION runtime bridge & floating command bar window controller.
//!
//! Keeps a single `Arc<AlphaVisionRuntime>` inside `desktop/src-tauri` `AppState`
//! (no competing Python/Electron engines). Keeps `#![forbid(unsafe_code)]` intact;
//! all Win32 FFI (`RegisterHotKey`, `WDA_EXCLUDEFROMCAPTURE`, `SendInput`) stays
//! strictly inside `crates/alpha-sys`.

use alpha_vision::computer_use::{
    ExtendedDesktopAction, PermissionProfile, VisionExecutionMode, VisionModeResult,
    VisionTaskRequest,
};
use alpha_vision::config::AlphaVisionConfig;
use alpha_vision::platform::{CaptureTarget, MonitorInfo};
use alpha_vision::AlphaVisionRuntime;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};
use uuid::Uuid;

use crate::mcp_config::{strip_utf8_bom, write_json_atomic};

pub const COMMAND_BAR_LABEL: &str = "command-bar";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CommandBarPosition {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, Serialize)]
pub struct GatedCaptureReply {
    pub frame_id: u64,
    pub captured_at_ms: u64,
    pub width: u32,
    pub height: u32,
    pub orig_width: u32,
    pub orig_height: u32,
    pub scale_x: f64,
    pub scale_y: f64,
    pub monitor_id: Option<String>,
    pub active_window_title: Option<String>,
    pub hud_excluded: bool,
    pub redacted_count: usize,
    pub byte_len: usize,
    pub changed: bool,
    pub data_url: Option<String>,
}

pub struct EmbeddedVisionState {
    pub runtime: Arc<AlphaVisionRuntime>,
    pub esc_active: Arc<AtomicBool>,
    pub hotkey_stop: Arc<AtomicBool>,
    pub pending_plans: Mutex<HashMap<String, VisionTaskRequest>>,
}

impl Default for EmbeddedVisionState {
    fn default() -> Self {
        Self {
            runtime: Arc::new(AlphaVisionRuntime::new_native(AlphaVisionConfig::default())),
            esc_active: Arc::new(AtomicBool::new(false)),
            hotkey_stop: Arc::new(AtomicBool::new(false)),
            pending_plans: Mutex::new(HashMap::new()),
        }
    }
}

pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn command_bar_pos_path(alpha_home: &Path) -> PathBuf {
    alpha_home.join("desktop-command-bar.json")
}

pub fn load_command_bar_pos(alpha_home: &Path) -> Option<CommandBarPosition> {
    let raw = fs::read_to_string(command_bar_pos_path(alpha_home)).ok()?;
    serde_json::from_str(strip_utf8_bom(&raw)).ok()
}

pub fn save_command_bar_pos(alpha_home: &Path, x: i32, y: i32) -> Result<CommandBarPosition, String> {
    let pos = CommandBarPosition { x, y };
    write_json_atomic(&command_bar_pos_path(alpha_home), &pos)?;
    Ok(pos)
}

fn parse_capture_target(monitor_id: Option<&str>) -> CaptureTarget {
    match monitor_id.map(str::trim).filter(|s| !s.is_empty()) {
        None | Some("primary") => CaptureTarget::PrimaryMonitor,
        Some("virtual") | Some("all") => CaptureTarget::VirtualDesktop,
        Some(id) => CaptureTarget::Monitor(id.to_string()),
    }
}

fn parse_mode(raw: &str) -> VisionExecutionMode {
    match raw.trim().to_ascii_lowercase().as_str() {
        "dry_run" | "dryrun" | "dry-run" => VisionExecutionMode::DryRun,
        "act" => VisionExecutionMode::Act,
        "background" => VisionExecutionMode::Background,
        _ => VisionExecutionMode::Guide,
    }
}

pub fn emit_vision_event(app: &AppHandle, kind: &str, payload: Value) {
    let _ = app.emit(
        "alpha://vision-event",
        json!({
            "kind": kind,
            "payload": payload,
            "timestamp_ms": chrono::Utc::now().timestamp_millis(),
        }),
    );
}

#[cfg(target_os = "windows")]
fn try_exclude_window_from_capture(win: &tauri::WebviewWindow) {
    if let Ok(hwnd) = win.hwnd() {
        let _ = alpha_sys::windows::desktop::exclude_window_from_capture(hwnd.0 as usize as u64);
    }
}

#[cfg(not(target_os = "windows"))]
fn try_exclude_window_from_capture(_win: &tauri::WebviewWindow) {}

pub fn toggle_command_bar_window(app: &AppHandle, alpha_home: &Path) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window(COMMAND_BAR_LABEL) {
        let visible = win.is_visible().unwrap_or(false);
        if visible {
            win.hide().map_err(|e| e.to_string())?;
            let _ = app.emit("alpha://command-bar-toggled", json!({ "visible": false }));
            return Ok(false);
        }
        if let Some(pos) = load_command_bar_pos(alpha_home) {
            let _ = win.set_position(PhysicalPosition::new(pos.x, pos.y));
        }
        try_exclude_window_from_capture(&win);
        win.show().map_err(|e| e.to_string())?;
        let _ = win.set_focus();
        let _ = app.emit("alpha://command-bar-toggled", json!({ "visible": true }));
        return Ok(true);
    }

    let mut builder = WebviewWindowBuilder::new(
        app,
        COMMAND_BAR_LABEL,
        WebviewUrl::App("index.html#command-bar".into()),
    )
    .title("ALPHA CODE Command Bar")
    .inner_size(640.0, 128.0)
    .min_inner_size(460.0, 96.0)
    .resizable(false)
    .decorations(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(true);

    if let Some(pos) = load_command_bar_pos(alpha_home) {
        builder = builder.position(pos.x as f64, pos.y as f64);
    } else {
        builder = builder.center();
    }

    let win = builder
        .build()
        .map_err(|e| format!("Failed to create command bar window: {e}"))?;
    try_exclude_window_from_capture(&win);
    let _ = app.emit("alpha://command-bar-toggled", json!({ "visible": true }));
    Ok(true)
}

pub fn list_monitors_impl(state: &EmbeddedVisionState) -> Result<Vec<MonitorInfo>, String> {
    state.runtime.list_monitors().map_err(|e| e.to_string())
}

pub fn capture_gated_impl(
    state: &EmbeddedVisionState,
    monitor_id: Option<&str>,
    force: bool,
) -> Result<GatedCaptureReply, String> {
    let target = parse_capture_target(monitor_id);
    let (frame, changed) = state
        .runtime
        .observe_gated("desktop-preview", target, None)
        .map_err(|e| e.to_string())?;
    let include_image = changed || force;
    let data_url = if include_image {
        Some(format!(
            "data:{};base64,{}",
            frame.mime_type,
            encode_base64(&frame.image_bytes)
        ))
    } else {
        None
    };
    Ok(GatedCaptureReply {
        frame_id: frame.frame_id,
        captured_at_ms: frame.captured_at_ms,
        width: frame.width,
        height: frame.height,
        orig_width: frame.orig_width,
        orig_height: frame.orig_height,
        scale_x: frame.scale_x,
        scale_y: frame.scale_y,
        monitor_id: frame.monitor_id,
        active_window_title: frame.active_window.map(|w| w.title),
        hud_excluded: frame.hud_excluded,
        redacted_count: frame.redacted_regions.len(),
        byte_len: frame.byte_len,
        changed,
        data_url,
    })
}

pub fn run_mode_impl(
    app: &AppHandle,
    state: &EmbeddedVisionState,
    mode_str: &str,
    objective: String,
    monitor_id: Option<String>,
    target_app: Option<String>,
    actions_json: Option<Vec<ExtendedDesktopAction>>,
) -> Result<VisionModeResult, String> {
    let mode = parse_mode(mode_str);
    let task_id = format!("vis-{}", Uuid::new_v4().simple());
    let req = VisionTaskRequest {
        task_id: task_id.clone(),
        objective: objective.trim().to_string(),
        target_app,
        preconditions: Vec::new(),
        permitted_actions: actions_json.unwrap_or_default(),
        expected_result: String::new(),
        timeout_ms: 30_000,
        verification_strategy: "pixel_and_window".to_string(),
        requester_agent_id: "alpha-desktop-ui".to_string(),
    };
    let target = parse_capture_target(monitor_id.as_deref());

    if mode == VisionExecutionMode::Act {
        state.esc_active.store(true, Ordering::Relaxed);
    }
    emit_vision_event(
        app,
        "mode_started",
        json!({
            "task_id": task_id,
            "mode": mode,
            "objective": req.objective,
        }),
    );

    let result = state.runtime.run_mode_task(mode, &req, target);
    if mode == VisionExecutionMode::Act {
        state.esc_active.store(false, Ordering::Relaxed);
    }

    if mode == VisionExecutionMode::DryRun && result.status == "plan_ready" {
        if let Ok(mut pending) = state.pending_plans.lock() {
            if pending.len() >= 16 {
                if let Some(first_key) = pending.keys().next().cloned() {
                    pending.remove(&first_key);
                }
            }
            pending.insert(task_id.clone(), req);
        }
    }

    emit_vision_event(
        app,
        "mode_finished",
        json!({
            "task_id": result.task_id,
            "mode": result.mode,
            "status": result.status,
            "summary": result.summary,
            "actions_executed": result.actions_executed,
        }),
    );
    Ok(result)
}

pub fn approve_plan_impl(
    app: &AppHandle,
    state: &EmbeddedVisionState,
    task_id: &str,
    monitor_id: Option<String>,
) -> Result<VisionModeResult, String> {
    let req = state
        .pending_plans
        .lock()
        .map_err(|_| "Pending plan store unavailable.".to_string())?
        .remove(task_id)
        .ok_or_else(|| format!("No pending dry-run plan found for '{task_id}'."))?;
    let target = parse_capture_target(monitor_id.as_deref());
    state.esc_active.store(true, Ordering::Relaxed);
    emit_vision_event(
        app,
        "plan_approved",
        json!({ "task_id": task_id, "objective": req.objective }),
    );
    let result = state
        .runtime
        .run_mode_task(VisionExecutionMode::Act, &req, target);
    state.esc_active.store(false, Ordering::Relaxed);
    emit_vision_event(
        app,
        "mode_finished",
        json!({
            "task_id": result.task_id,
            "mode": result.mode,
            "status": result.status,
            "summary": result.summary,
            "actions_executed": result.actions_executed,
        }),
    );
    Ok(result)
}

pub fn set_permission_profile_impl(
    state: &EmbeddedVisionState,
    profile_str: &str,
) -> Result<PermissionProfile, String> {
    let profile = match profile_str.trim().to_ascii_lowercase().as_str() {
        "read_only" | "readonly" => PermissionProfile::ReadOnly,
        "trusted" => PermissionProfile::Trusted,
        _ => PermissionProfile::ApprovalRequired,
    };
    state.runtime.set_permission_profile(profile);
    Ok(profile)
}

pub fn start_global_hotkey_thread(app: AppHandle, alpha_home: PathBuf, state: &EmbeddedVisionState) {
    #[cfg(target_os = "windows")]
    {
        let stop = Arc::clone(&state.hotkey_stop);
        let esc_active = Arc::clone(&state.esc_active);
        let runtime = Arc::clone(&state.runtime);
        let app_toggle = app.clone();
        let app_ptt = app.clone();
        let app_esc = app;
        let _ = alpha_sys::windows::desktop::spawn_global_hotkey_listener(
            stop,
            esc_active,
            move || {
                let _ = toggle_command_bar_window(&app_toggle, &alpha_home);
            },
            move || {
                let _ = app_ptt.emit(
                    "alpha://voice-ptt-triggered",
                    json!({ "timestamp_ms": chrono::Utc::now().timestamp_millis() }),
                );
            },
            move || {
                runtime.emergency_stop("physical_user", "Physical Escape emergency stop");
                emit_vision_event(
                    &app_esc,
                    "emergency_stop",
                    json!({ "reason": "Physical Escape emergency stop" }),
                );
            },
        );
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, alpha_home, state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpha_vision::platform::mock::MockDesktopBackend;

    #[test]
    fn base64_encoder_matches_rfc4648() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(b"ALPHA"), "QUxQSEE=");
    }

    #[test]
    fn command_bar_position_persists_cleanly() {
        let dir = std::env::temp_dir().join(format!("alpha-cmdbar-{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let saved = save_command_bar_pos(&dir, 420, 120).unwrap();
        assert_eq!(saved.x, 420);
        assert_eq!(saved.y, 120);
        let loaded = load_command_bar_pos(&dir).unwrap();
        assert_eq!(loaded.x, 420);
        assert_eq!(loaded.y, 120);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn gated_capture_reports_changed_then_unchanged() {
        let state = EmbeddedVisionState {
            runtime: Arc::new(AlphaVisionRuntime::with_backend(
                AlphaVisionConfig::default(),
                Arc::new(MockDesktopBackend::new()),
            )),
            esc_active: Arc::new(AtomicBool::new(false)),
            hotkey_stop: Arc::new(AtomicBool::new(false)),
            pending_plans: Mutex::new(HashMap::new()),
        };
        let first = capture_gated_impl(&state, Some("primary"), false).unwrap();
        assert!(first.changed);
        assert!(first.data_url.as_deref().unwrap().starts_with("data:image/"));

        let second = capture_gated_impl(&state, Some("primary"), false).unwrap();
        assert!(!second.changed);
        assert!(second.data_url.is_none());

        let forced = capture_gated_impl(&state, Some("primary"), true).unwrap();
        assert!(!forced.changed);
        assert!(forced.data_url.is_some());
    }
}
