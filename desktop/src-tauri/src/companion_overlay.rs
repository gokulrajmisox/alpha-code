//! Native transparent always-on-top floating window controller for ALPHA CODE Desktop Companion.
//!
//! Completely separate from the main application window (`index.html#companion`),
//! `#![forbid(unsafe_code)]`, multi-monitor safe, excluded from screen capture via
//! `vision_bridge::try_exclude_window_from_capture`, and persists coordinates to
//! `<alpha_home>/desktop-companion.json`.

use crate::mcp_config::{strip_utf8_bom, write_json_atomic};
use crate::vision_bridge::try_exclude_window_from_capture;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

pub const COMPANION_LABEL: &str = "companion";
pub const COMPACT_W: f64 = 152.0;
pub const COMPACT_H: f64 = 152.0;
pub const EXPANDED_W: f64 = 356.0;
pub const EXPANDED_H: f64 = 336.0;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompanionPosition {
    pub x: i32,
    pub y: i32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MonitorBounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub fn companion_pos_path(alpha_home: &Path) -> PathBuf {
    alpha_home.join("desktop-companion.json")
}

pub fn load_companion_pos(alpha_home: &Path) -> Option<CompanionPosition> {
    let raw = fs::read_to_string(companion_pos_path(alpha_home)).ok()?;
    serde_json::from_str(strip_utf8_bom(&raw)).ok()
}

pub fn save_companion_pos(
    alpha_home: &Path,
    x: i32,
    y: i32,
) -> Result<CompanionPosition, String> {
    let pos = CompanionPosition { x, y };
    write_json_atomic(&companion_pos_path(alpha_home), &pos)?;
    Ok(pos)
}

/// Clamp a saved physical position so the companion is never stranded off-screen
/// when a secondary monitor is disconnected or display scaling changes.
pub fn clamp_position_to_monitors(
    pos: CompanionPosition,
    win_w: i32,
    win_h: i32,
    monitors: &[MonitorBounds],
) -> CompanionPosition {
    if monitors.is_empty() {
        return pos;
    }
    let min_margin = 16;
    let is_visible = monitors.iter().any(|m| {
        let cx = pos.x + win_w / 2;
        let cy = pos.y + win_h / 2;
        cx >= m.x && cx < m.x + m.width && cy >= m.y && cy < m.y + m.height
    });
    if is_visible {
        return pos;
    }
    let primary = &monitors[0];
    let x = (primary.x + primary.width - win_w - 32).max(primary.x + min_margin);
    let y = (primary.y + primary.height - win_h - 84).max(primary.y + min_margin);
    CompanionPosition { x, y }
}

fn collect_monitor_bounds(app: &AppHandle) -> Vec<MonitorBounds> {
    let mut out = Vec::new();
    if let Ok(Some(primary)) = app.primary_monitor() {
        let p = primary.position();
        let s = primary.size();
        out.push(MonitorBounds {
            x: p.x,
            y: p.y,
            width: s.width as i32,
            height: s.height as i32,
        });
    }
    if let Ok(all) = app.available_monitors() {
        for m in all {
            let p = m.position();
            let s = m.size();
            let b = MonitorBounds {
                x: p.x,
                y: p.y,
                width: s.width as i32,
                height: s.height as i32,
            };
            if !out.iter().any(|e| e.x == b.x && e.y == b.y && e.width == b.width) {
                out.push(b);
            }
        }
    }
    out
}

pub fn show_companion_window(app: &AppHandle, alpha_home: &Path) -> Result<bool, String> {
    let monitors = collect_monitor_bounds(app);
    if let Some(win) = app.get_webview_window(COMPANION_LABEL) {
        if let Some(saved) = load_companion_pos(alpha_home) {
            let scale = win.scale_factor().unwrap_or(1.0);
            let clamped = clamp_position_to_monitors(
                saved,
                (COMPACT_W * scale) as i32,
                (COMPACT_H * scale) as i32,
                &monitors,
            );
            let _ = win.set_position(PhysicalPosition::new(clamped.x, clamped.y));
        }
        let _ = try_exclude_window_from_capture(&win);
        win.show().map_err(|e| e.to_string())?;
        let _ = win.set_focus();
        let _ = app.emit("alpha://companion-toggled", json!({ "visible": true }));
        return Ok(true);
    }

    let mut builder = WebviewWindowBuilder::new(
        app,
        COMPANION_LABEL,
        WebviewUrl::App("index.html#companion".into()),
    )
    .title("Kip — ALPHA Companion")
    .inner_size(COMPACT_W, COMPACT_H)
    .min_inner_size(COMPACT_W, COMPACT_H)
    .resizable(false)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(true);

    if let Some(saved) = load_companion_pos(alpha_home) {
        let clamped = clamp_position_to_monitors(saved, COMPACT_W as i32, COMPACT_H as i32, &monitors);
        builder = builder.position(clamped.x as f64, clamped.y as f64);
    } else if let Some(mon) = app.primary_monitor().ok().flatten() {
        let scale = mon.scale_factor();
        let lw = mon.size().width as f64 / scale;
        let lh = mon.size().height as f64 / scale;
        let x = (lw - COMPACT_W - 28.0).max(16.0);
        let y = (lh - COMPACT_H - 88.0).max(24.0);
        builder = builder.position(x, y);
    } else {
        builder = builder.center();
    }

    let win = builder
        .build()
        .map_err(|e| format!("Failed creating ALPHA Companion window: {e}"))?;
    let _ = try_exclude_window_from_capture(&win);
    let _ = app.emit("alpha://companion-toggled", json!({ "visible": true }));
    Ok(true)
}

pub fn hide_companion_window(app: &AppHandle) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window(COMPANION_LABEL) {
        win.hide().map_err(|e| e.to_string())?;
        let _ = app.emit("alpha://companion-toggled", json!({ "visible": false }));
    }
    Ok(false)
}

pub fn toggle_companion_window(app: &AppHandle, alpha_home: &Path) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window(COMPANION_LABEL) {
        if win.is_visible().unwrap_or(false) {
            return hide_companion_window(app);
        }
    }
    show_companion_window(app, alpha_home)
}

pub fn set_companion_expanded_window(
    app: &AppHandle,
    alpha_home: &Path,
    expanded: bool,
) -> Result<bool, String> {
    let Some(win) = app.get_webview_window(COMPANION_LABEL) else {
        return Ok(false);
    };
    let scale = win.scale_factor().unwrap_or(1.0);
    let old_pos = win.outer_position().ok();
    let old_size = win.outer_size().ok();

    let (target_w, target_h) = if expanded {
        (EXPANDED_W, EXPANDED_H)
    } else {
        (COMPACT_W, COMPACT_H)
    };
    win.set_size(LogicalSize::new(target_w, target_h))
        .map_err(|e| e.to_string())?;

    // Anchor horizontally to center-x and vertically to top edge so Kip stays put while input drops below.
    if let (Some(pos), Some(sz)) = (old_pos, old_size) {
        let new_w_px = (target_w * scale) as i32;
        let new_h_px = (target_h * scale) as i32;
        let center_x = pos.x + sz.width as i32 / 2;
        let mut new_x = center_x - new_w_px / 2;
        let mut new_y = pos.y;

        let monitors = collect_monitor_bounds(app);
        if let Some(mon) = monitors.iter().find(|m| {
            center_x >= m.x && center_x < m.x + m.width && pos.y >= m.y && pos.y < m.y + m.height
        }) {
            new_x = new_x.clamp(mon.x + 8, (mon.x + mon.width - new_w_px - 8).max(mon.x + 8));
            if new_y + new_h_px > mon.y + mon.height - 48 {
                new_y = (mon.y + mon.height - new_h_px - 48).max(mon.y + 8);
            }
        }
        let _ = win.set_position(PhysicalPosition::new(new_x, new_y));
        let _ = save_companion_pos(alpha_home, new_x, new_y);
    }

    let _ = app.emit("alpha://companion-expanded", json!({ "expanded": expanded }));
    Ok(expanded)
}

pub fn emit_companion_cursor_hint(app: &AppHandle, tool_name: &str, args: &Value) {
    let payload = match tool_name {
        "desktop_click" => json!({
            "kind": "click",
            "x": args.get("x").and_then(Value::as_i64).unwrap_or(0),
            "y": args.get("y").and_then(Value::as_i64).unwrap_or(0),
            "label": args.get("button").and_then(Value::as_str).unwrap_or("left")
        }),
        "desktop_type" => json!({
            "kind": "type",
            "label": "Typing…"
        }),
        "desktop_keypress" => json!({
            "kind": "keypress",
            "label": args.get("keys").and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join("+"))
                .unwrap_or_default()
        }),
        "desktop_open_application" => json!({
            "kind": "launch",
            "label": args.get("target").and_then(Value::as_str).unwrap_or("app")
        }),
        "desktop_switch_window" => json!({
            "kind": "focus",
            "label": args.get("title_contains").and_then(Value::as_str).unwrap_or("window")
        }),
        _ => return,
    };
    let _ = app.emit("alpha://companion-cursor", payload);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_disconnected_monitor_position_back_to_primary() {
        let primary = MonitorBounds { x: 0, y: 0, width: 1920, height: 1080 };
        let on_primary = clamp_position_to_monitors(
            CompanionPosition { x: 1600, y: 800 },
            152,
            152,
            &[primary.clone()],
        );
        assert_eq!(on_primary, CompanionPosition { x: 1600, y: 800 });

        let stranded = clamp_position_to_monitors(
            CompanionPosition { x: 3200, y: 400 },
            152,
            152,
            &[primary],
        );
        assert!(stranded.x < 1920 && stranded.x >= 16);
        assert!(stranded.y < 1080 && stranded.y >= 16);
    }

    #[test]
    fn persists_companion_position_roundtrip() {
        let dir = std::env::temp_dir().join(format!("alpha-comp-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let saved = save_companion_pos(&dir, 420, 260).unwrap();
        assert_eq!(saved, CompanionPosition { x: 420, y: 260 });
        assert_eq!(load_companion_pos(&dir), Some(CompanionPosition { x: 420, y: 260 }));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
