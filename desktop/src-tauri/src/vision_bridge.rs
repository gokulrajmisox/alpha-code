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
use alpha_vision::perception::{DetectedUiElement, UiElementKind};
use alpha_vision::platform::{CaptureTarget, MonitorInfo, Rect, WindowInfo};
use alpha_vision::AlphaVisionRuntime;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};
use uuid::Uuid;

use crate::mcp_config::{strip_utf8_bom, write_json_atomic};
use crate::provider_adapter::{
    classify_http_status_ctx, extract_request_id, normalize_endpoint_url, safe_endpoint_path,
    ProviderErrorContext,
};
use crate::provider_registry::{resolve_entry_secret, ProviderRegistryEntry};

pub const COMMAND_BAR_LABEL: &str = "command-bar";
const MAX_FRAME_SNAPSHOTS: usize = 8;
const MAX_TIMELINE_ENTRIES: usize = 120;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FrameSnapshotEntry {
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
    pub byte_len: usize,
    pub data_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionTimelineEntry {
    pub id: String,
    pub execution_id: String,
    pub timestamp_ms: i64,
    pub mode: String,
    pub stage: String,
    pub status: String,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    pub active_window: Option<String>,
    pub instruction: String,
    pub summary: String,
    pub actions_executed: usize,
    pub approval_state: String,
    pub verification_result: Option<String>,
    pub error: Option<String>,
    pub duration_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GroundedCandidate {
    pub id: String,
    pub label: String,
    pub kind: UiElementKind,
    pub source: String,
    pub confidence: f32,
    pub score: f32,
    pub interactable: bool,
    pub bbox: Rect,
    pub reason: String,
    pub recommended_strategy: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GroundingResult {
    pub query: String,
    pub frame_id: u64,
    pub captured_at_ms: u64,
    pub active_window_title: Option<String>,
    pub fresh: bool,
    pub total_elements_inspected: usize,
    pub candidates: Vec<GroundedCandidate>,
    pub ambiguous: bool,
    pub recommendation: String,
    pub ocr_engine: String,
    pub ocr_available: bool,
    pub a11y_available: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionAnalysisReply {
    pub ok: bool,
    pub execution_id: String,
    pub provider_id: String,
    pub model_id: String,
    pub frame_id: Option<u64>,
    pub active_window_title: Option<String>,
    pub capability_mismatch: bool,
    pub suggested_alternatives: Vec<String>,
    pub analysis: Option<String>,
    pub error: Option<String>,
    pub endpoint_path: Option<String>,
    pub duration_ms: u64,
}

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
    pub hotkey_started: AtomicBool,
    pub self_excluded: AtomicBool,
    pub pending_plans: Mutex<HashMap<String, VisionTaskRequest>>,
    pub frame_snapshots: Mutex<VecDeque<FrameSnapshotEntry>>,
}

impl Default for EmbeddedVisionState {
    fn default() -> Self {
        Self {
            runtime: Arc::new(AlphaVisionRuntime::new_native(AlphaVisionConfig::default())),
            esc_active: Arc::new(AtomicBool::new(false)),
            hotkey_stop: Arc::new(AtomicBool::new(false)),
            hotkey_started: AtomicBool::new(false),
            self_excluded: AtomicBool::new(false),
            pending_plans: Mutex::new(HashMap::new()),
            frame_snapshots: Mutex::new(VecDeque::with_capacity(MAX_FRAME_SNAPSHOTS)),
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
        Some("active_window") => CaptureTarget::ActiveWindow,
        Some(raw) => {
            if let Some(hwnd_str) = raw.strip_prefix("window:") {
                if let Ok(hwnd) = hwnd_str.trim().parse::<u64>() {
                    return CaptureTarget::Window(hwnd);
                }
            }
            CaptureTarget::Monitor(raw.to_string())
        }
    }
}

pub fn timeline_path(alpha_home: &Path) -> PathBuf {
    alpha_home.join("vision-timeline.json")
}

pub fn load_timeline(alpha_home: &Path) -> Vec<VisionTimelineEntry> {
    let Ok(raw) = fs::read_to_string(timeline_path(alpha_home)) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<VisionTimelineEntry>>(strip_utf8_bom(&raw)).unwrap_or_default()
}

pub fn append_timeline_entry(alpha_home: &Path, entry: VisionTimelineEntry) {
    let mut items = load_timeline(alpha_home);
    items.insert(0, entry);
    if items.len() > MAX_TIMELINE_ENTRIES {
        items.truncate(MAX_TIMELINE_ENTRIES);
    }
    let _ = write_json_atomic(&timeline_path(alpha_home), &items);
}

pub fn query_timeline(
    alpha_home: &Path,
    query: Option<&str>,
    mode_filter: Option<&str>,
    status_filter: Option<&str>,
    limit: usize,
) -> Vec<VisionTimelineEntry> {
    let q = query.map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
    let mf = mode_filter.map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
    let sf = status_filter.map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
    load_timeline(alpha_home)
        .into_iter()
        .filter(|item| {
            if !mf.is_empty() && mf != "all" && item.mode.to_ascii_lowercase() != mf {
                return false;
            }
            if !sf.is_empty() && sf != "all" && item.status.to_ascii_lowercase() != sf {
                return false;
            }
            if !q.is_empty() {
                let hay = format!(
                    "{} {} {} {} {} {}",
                    item.instruction,
                    item.summary,
                    item.active_window.as_deref().unwrap_or(""),
                    item.model_id.as_deref().unwrap_or(""),
                    item.provider_id.as_deref().unwrap_or(""),
                    item.error.as_deref().unwrap_or("")
                )
                .to_ascii_lowercase();
                if !hay.contains(&q) {
                    return false;
                }
            }
            true
        })
        .take(limit.clamp(1, MAX_TIMELINE_ENTRIES))
        .collect()
}

pub fn clear_timeline(alpha_home: &Path) -> Result<(), String> {
    write_json_atomic(&timeline_path(alpha_home), &Vec::<VisionTimelineEntry>::new())
}

pub fn list_windows_impl(state: &EmbeddedVisionState) -> Result<Vec<WindowInfo>, String> {
    let mut wins = state.runtime.list_windows().map_err(|e| e.to_string())?;
    wins.retain(|w| {
        if !w.is_visible {
            return false;
        }
        let t = w.title.trim();
        if t.is_empty() {
            return false;
        }
        // Exclude ALPHA CODE's own UI & floating command bar from capture targets to avoid mirror loops.
        let lower = t.to_ascii_lowercase();
        lower != "alpha code" && lower != "alpha code command bar" && lower != "alpha vision"
    });
    wins.sort_by(|a, b| b.is_foreground.cmp(&a.is_foreground).then_with(|| a.title.cmp(&b.title)));
    Ok(wins)
}

pub fn list_frame_snapshots(state: &EmbeddedVisionState) -> Vec<FrameSnapshotEntry> {
    state
        .frame_snapshots
        .lock()
        .map(|ring| ring.iter().cloned().collect())
        .unwrap_or_default()
}

pub fn clear_frame_snapshots(state: &EmbeddedVisionState) {
    if let Ok(mut ring) = state.frame_snapshots.lock() {
        ring.clear();
    }
}

pub fn rank_grounding_candidates(elements: &[DetectedUiElement], query: &str) -> (Vec<GroundedCandidate>, bool) {
    let q = query.trim().to_ascii_lowercase();
    let q_tokens: Vec<&str> = q.split_whitespace().filter(|t| !t.is_empty()).collect();
    let mut candidates = Vec::new();

    for el in elements {
        let label_lower = el.label.trim().to_ascii_lowercase();
        if label_lower.is_empty() {
            continue;
        }
        let (match_score, reason) = if q.is_empty() {
            if el.interactable {
                (0.55_f32, "Interactable UI element".to_string())
            } else {
                continue;
            }
        } else if label_lower == q {
            (1.0_f32, "Exact accessible label match".to_string())
        } else if label_lower.starts_with(&q) {
            (0.86_f32, "Label starts with query".to_string())
        } else if label_lower.contains(&q) {
            (0.74_f32, "Label contains query".to_string())
        } else if !q_tokens.is_empty() {
            let hits = q_tokens.iter().filter(|t| label_lower.contains(**t)).count();
            if hits == 0 {
                continue;
            }
            (
                0.35 + 0.35 * (hits as f32 / q_tokens.len() as f32),
                format!("Matched {hits}/{} query terms", q_tokens.len()),
            )
        } else {
            continue;
        };

        let source_lower = el.source.to_ascii_lowercase();
        let is_a11y = source_lower.contains("access") || source_lower.contains("uia");
        let source_boost = if is_a11y { 0.12 } else { 0.0 };
        let interact_boost = if el.interactable { 0.06 } else { 0.0 };
        let total = (match_score * 0.72 + el.confidence.clamp(0.0, 1.0) * 0.10 + source_boost + interact_boost)
            .min(1.0);
        let strategy = if is_a11y && el.interactable {
            "accessibility_element_first"
        } else if is_a11y {
            "accessibility_bounds"
        } else {
            "ocr_verified_coordinate_fallback"
        };

        candidates.push(GroundedCandidate {
            id: el.id.clone(),
            label: el.label.clone(),
            kind: el.kind,
            source: el.source.clone(),
            confidence: el.confidence,
            score: total,
            interactable: el.interactable,
            bbox: el.bbox,
            reason,
            recommended_strategy: strategy.to_string(),
        });
    }

    candidates.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    candidates.truncate(12);
    let ambiguous = !q.is_empty()
        && candidates.len() >= 2
        && (candidates[0].score - candidates[1].score).abs() < 0.12
        && candidates[0].score >= 0.55;
    (candidates, ambiguous)
}

pub fn ground_target_impl(
    app: &AppHandle,
    state: &EmbeddedVisionState,
    alpha_home: &Path,
    query: &str,
    monitor_id: Option<&str>,
) -> Result<GroundingResult, String> {
    let start = Instant::now();
    emit_vision_event(app, "observing", json!({ "stage": "Capturing active surface for target grounding", "query": query }));
    let target = parse_capture_target(monitor_id);
    let obs = {
        let _guard = TempMainCaptureGuard::enter(app, state);
        state
            .runtime
            .observe_perception("alpha-grounding", target)
            .map_err(|e| e.to_string())?
    };
    let obs_frame_id = obs.frame_id.unwrap_or(0);
    emit_vision_event(app, "grounding", json!({ "stage": "Ranking accessibility and OCR candidates", "frame_id": obs_frame_id }));
    let (candidates, ambiguous) = rank_grounding_candidates(&obs.ui_elements, query);
    let latest_id = state.runtime.frame_history().first().map(|f| f.frame_id).unwrap_or(obs_frame_id);
    let fresh = obs_frame_id >= latest_id;
    let recommendation = if candidates.is_empty() {
        format!(
            "No visible UI elements matched '{query}'. Try capturing again, broadening the label, or installing/enabling local OCR/UI Automation."
        )
    } else if ambiguous {
        format!(
            "Multiple plausible targets ({}) matched '{query}'. Ask the user to pick one before executing any click.",
            candidates.len()
        )
    } else {
        format!(
            "Best match '{}' via {} (confidence {:.0}%).",
            candidates[0].label,
            candidates[0].recommended_strategy.replace('_', " "),
            candidates[0].score * 100.0
        )
    };
    let result = GroundingResult {
        query: query.trim().to_string(),
        frame_id: obs_frame_id,
        captured_at_ms: obs.timestamp_ms,
        active_window_title: obs.window.as_ref().map(|w| w.title.clone()),
        fresh,
        total_elements_inspected: obs.ui_elements.len(),
        candidates,
        ambiguous,
        recommendation: recommendation.clone(),
        ocr_engine: obs.ocr.engine.clone(),
        ocr_available: obs.ocr.available,
        a11y_available: obs.accessibility.available,
    };
    append_timeline_entry(
        alpha_home,
        VisionTimelineEntry {
            id: format!("vt-{}", Uuid::new_v4().simple()),
            execution_id: format!("gnd-{}", Uuid::new_v4().simple()),
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
            mode: "guide".to_string(),
            stage: "grounding".to_string(),
            status: if result.candidates.is_empty() { "empty".to_string() } else if result.ambiguous { "ambiguous".to_string() } else { "completed".to_string() },
            provider_id: None,
            model_id: None,
            active_window: result.active_window_title.clone(),
            instruction: format!("Ground target: {}", query.trim()),
            summary: recommendation,
            actions_executed: 0,
            approval_state: "none".to_string(),
            verification_result: Some(if fresh { "frame_fresh".to_string() } else { "frame_stale".to_string() }),
            error: None,
            duration_ms: start.elapsed().as_millis() as u64,
        },
    );
    emit_vision_event(app, "completed", json!({ "stage": "Target grounding finished", "count": result.candidates.len(), "ambiguous": result.ambiguous }));
    Ok(result)
}

pub fn check_vision_model_support(entry: &ProviderRegistryEntry, model_id: &str) -> bool {
    if entry.capabilities.vision {
        return true;
    }
    let m = model_id.trim().to_ascii_lowercase();
    ["gpt-4o", "gpt-5", "claude-3", "claude-4", "gemini", "qwen-vl", "qwen2.5-vl", "llava", "pixtral", "vision", "vl-", "-vl"]
        .iter()
        .any(|hint| m.contains(hint))
}

#[allow(clippy::too_many_arguments)]
pub async fn analyze_screen_impl(
    app: &AppHandle,
    state: &EmbeddedVisionState,
    alpha_home: &Path,
    legacy_secrets_path: &Path,
    entry: &ProviderRegistryEntry,
    model_id: &str,
    prompt: &str,
    monitor_id: Option<&str>,
    frame_id: Option<u64>,
    entries: &[ProviderRegistryEntry],
) -> VisionAnalysisReply {
    let start = Instant::now();
    let exec_id = format!("va-{}", Uuid::new_v4().simple());
    let chosen_model = if model_id.trim().is_empty() {
        entry.selected_model.as_deref().unwrap_or(&entry.default_model).trim().to_string()
    } else {
        model_id.trim().to_string()
    };

    if !check_vision_model_support(entry, &chosen_model) {
        let alts: Vec<String> = entries
            .iter()
            .filter(|e| (e.configured || e.local) && e.capabilities.vision)
            .map(|e| format!("{} ({})", e.name, e.selected_model.as_deref().unwrap_or(&e.default_model)))
            .collect();
        let err = format!(
            "Provider '{}' with model '{}' does not declare vision/image input support. Select a vision-capable model or run Guide mode for local OCR + UI Automation inspection.",
            entry.name, chosen_model
        );
        append_timeline_entry(
            alpha_home,
            VisionTimelineEntry {
                id: format!("vt-{}", Uuid::new_v4().simple()),
                execution_id: exec_id.clone(),
                timestamp_ms: chrono::Utc::now().timestamp_millis(),
                mode: "guide".to_string(),
                stage: "capability_check".to_string(),
                status: "capability_mismatch".to_string(),
                provider_id: Some(entry.id.clone()),
                model_id: Some(chosen_model.clone()),
                active_window: None,
                instruction: prompt.trim().to_string(),
                summary: err.clone(),
                actions_executed: 0,
                approval_state: "none".to_string(),
                verification_result: None,
                error: Some(err.clone()),
                duration_ms: start.elapsed().as_millis() as u64,
            },
        );
        return VisionAnalysisReply {
            ok: false,
            execution_id: exec_id,
            provider_id: entry.id.clone(),
            model_id: chosen_model,
            frame_id: None,
            active_window_title: None,
            capability_mismatch: true,
            suggested_alternatives: alts,
            analysis: None,
            error: Some(err),
            endpoint_path: None,
            duration_ms: start.elapsed().as_millis() as u64,
        };
    }

    let api_key = resolve_entry_secret(entry, legacy_secrets_path);
    if !entry.local && api_key.is_none() {
        let err = format!(
            "No API key configured for '{}'. Add a key in Settings -> Models & providers before analyzing screenshots.",
            entry.name
        );
        return VisionAnalysisReply {
            ok: false,
            execution_id: exec_id,
            provider_id: entry.id.clone(),
            model_id: chosen_model,
            frame_id: None,
            active_window_title: None,
            capability_mismatch: false,
            suggested_alternatives: Vec::new(),
            analysis: None,
            error: Some(err),
            endpoint_path: None,
            duration_ms: start.elapsed().as_millis() as u64,
        };
    }

    emit_vision_event(app, "observing", json!({ "execution_id": exec_id, "stage": "Capturing desktop frame for visual analysis" }));
    let snapshot_opt = if let Some(fid) = frame_id {
        list_frame_snapshots(state).into_iter().find(|f| f.frame_id == fid)
    } else {
        None
    };

    let (use_frame_id, win_title, data_url) = match snapshot_opt {
        Some(snap) => (snap.frame_id, snap.active_window_title, snap.data_url),
        None => {
            let cap_res = {
                let _guard = TempMainCaptureGuard::enter(app, state);
                capture_gated_impl(state, monitor_id, true)
            };
            match cap_res {
            Ok(rep) => match rep.data_url {
                Some(url) => (rep.frame_id, rep.active_window_title, url),
                None => {
                    return VisionAnalysisReply {
                        ok: false,
                        execution_id: exec_id,
                        provider_id: entry.id.clone(),
                        model_id: chosen_model,
                        frame_id: Some(rep.frame_id),
                        active_window_title: rep.active_window_title,
                        capability_mismatch: false,
                        suggested_alternatives: Vec::new(),
                        analysis: None,
                        error: Some("Screen capture returned no image bytes.".to_string()),
                        endpoint_path: None,
                        duration_ms: start.elapsed().as_millis() as u64,
                    };
                }
            },
            Err(e) => {
                emit_vision_event(app, "error", json!({ "execution_id": exec_id, "stage": e }));
                return VisionAnalysisReply {
                    ok: false,
                    execution_id: exec_id,
                    provider_id: entry.id.clone(),
                    model_id: chosen_model,
                    frame_id: None,
                    active_window_title: None,
                    capability_mismatch: false,
                    suggested_alternatives: Vec::new(),
                    analysis: None,
                    error: Some(e),
                    endpoint_path: None,
                    duration_ms: start.elapsed().as_millis() as u64,
                };
            }
            }
        }
    };

    let (mime_type, raw_b64) = match data_url.split_once(";base64,") {
        Some((head, b64)) => (head.trim_start_matches("data:").to_string(), b64.to_string()),
        None => ("image/png".to_string(), String::new()),
    };
    let endpoint_kind = match entry.protocol.as_str() {
        "anthropic_messages" => "messages",
        "gemini_native" => "gemini_generate",
        "ollama_native" => "ollama_chat",
        _ => "chat_completions",
    };
    let url = match normalize_endpoint_url(&entry.base_url, &entry.protocol, endpoint_kind, Some(&chosen_model)) {
        Ok(u) => u,
        Err(e) => {
            return VisionAnalysisReply {
                ok: false,
                execution_id: exec_id,
                provider_id: entry.id.clone(),
                model_id: chosen_model,
                frame_id: Some(use_frame_id),
                active_window_title: win_title,
                capability_mismatch: false,
                suggested_alternatives: Vec::new(),
                analysis: None,
                error: Some(e.message()),
                endpoint_path: None,
                duration_ms: start.elapsed().as_millis() as u64,
            };
        }
    };
    let safe_path = safe_endpoint_path(&url);
    let system_prompt = format!(
        "You are ALPHA VISION, a concise desktop intelligence assistant. Active window: {}. Describe only what is actually visible in the screenshot, highlight errors or key controls, and never fabricate details.",
        win_title.as_deref().unwrap_or("unknown")
    );

    emit_vision_event(app, "thinking", json!({ "execution_id": exec_id, "stage": format!("Analyzing screen with {}", chosen_model) }));
    let client = match reqwest::Client::builder().timeout(Duration::from_secs(45)).build() {
        Ok(c) => c,
        Err(e) => {
            return VisionAnalysisReply {
                ok: false,
                execution_id: exec_id,
                provider_id: entry.id.clone(),
                model_id: chosen_model,
                frame_id: Some(use_frame_id),
                active_window_title: win_title,
                capability_mismatch: false,
                suggested_alternatives: Vec::new(),
                analysis: None,
                error: Some(crate::logger::redact_secrets(&e.to_string())),
                endpoint_path: Some(safe_path),
                duration_ms: start.elapsed().as_millis() as u64,
            };
        }
    };

    let (req, is_anthropic, is_gemini, is_ollama) = if entry.protocol == "anthropic_messages" {
        let body = json!({
            "model": chosen_model,
            "max_tokens": 900,
            "system": system_prompt,
            "messages": [{
                "role": "user",
                "content": [
                    { "type": "image", "source": { "type": "base64", "media_type": mime_type, "data": raw_b64 } },
                    { "type": "text", "text": prompt.trim() }
                ]
            }]
        });
        let mut r = client.post(&url).header("anthropic-version", "2023-06-01").json(&body);
        if let Some(ref k) = api_key {
            r = r.header("x-api-key", k);
        }
        (r, true, false, false)
    } else if entry.protocol == "gemini_native" {
        let body = json!({
            "systemInstruction": { "parts": [{ "text": system_prompt }] },
            "contents": [{
                "parts": [
                    { "text": prompt.trim() },
                    { "inline_data": { "mime_type": mime_type, "data": raw_b64 } }
                ]
            }]
        });
        let mut r = client.post(&url).json(&body);
        if let Some(ref k) = api_key {
            r = r.header("x-goog-api-key", k);
        }
        (r, false, true, false)
    } else if entry.protocol == "ollama_native" {
        let body = json!({
            "model": chosen_model,
            "stream": false,
            "messages": [
                { "role": "system", "content": system_prompt },
                { "role": "user", "content": prompt.trim(), "images": [raw_b64] }
            ]
        });
        let mut r = client.post(&url).json(&body);
        if let Some(ref k) = api_key {
            r = r.bearer_auth(k);
        }
        (r, false, false, true)
    } else {
        let body = json!({
            "model": chosen_model,
            "stream": false,
            "max_tokens": 900,
            "messages": [
                { "role": "system", "content": system_prompt },
                {
                    "role": "user",
                    "content": [
                        { "type": "text", "text": prompt.trim() },
                        { "type": "image_url", "image_url": { "url": data_url } }
                    ]
                }
            ]
        });
        let mut r = client.post(&url).json(&body);
        if let Some(ref k) = api_key {
            r = r.bearer_auth(k);
        }
        (r, false, false, false)
    };

    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            let err = crate::logger::redact_secrets(&e.to_string());
            emit_vision_event(app, "error", json!({ "execution_id": exec_id, "stage": err }));
            return VisionAnalysisReply {
                ok: false,
                execution_id: exec_id,
                provider_id: entry.id.clone(),
                model_id: chosen_model,
                frame_id: Some(use_frame_id),
                active_window_title: win_title,
                capability_mismatch: false,
                suggested_alternatives: Vec::new(),
                analysis: None,
                error: Some(err),
                endpoint_path: Some(safe_path),
                duration_ms: start.elapsed().as_millis() as u64,
            };
        }
    };
    let status = resp.status();
    let headers = resp.headers().clone();
    let text = resp.text().await.unwrap_or_default();
    let req_id = extract_request_id(&headers, &text);
    if !status.is_success() {
        let ctx = ProviderErrorContext {
            provider_id: &entry.id,
            provider_name: &entry.name,
            model_id: &chosen_model,
            endpoint_url: &safe_path,
            protocol: &entry.protocol,
            request_id: req_id,
        };
        let err = classify_http_status_ctx(status, None, &text, &ctx).message();
        emit_vision_event(app, "error", json!({ "execution_id": exec_id, "stage": err }));
        append_timeline_entry(
            alpha_home,
            VisionTimelineEntry {
                id: format!("vt-{}", Uuid::new_v4().simple()),
                execution_id: exec_id.clone(),
                timestamp_ms: chrono::Utc::now().timestamp_millis(),
                mode: "guide".to_string(),
                stage: "analysis".to_string(),
                status: "error".to_string(),
                provider_id: Some(entry.id.clone()),
                model_id: Some(chosen_model.clone()),
                active_window: win_title.clone(),
                instruction: prompt.trim().to_string(),
                summary: err.clone(),
                actions_executed: 0,
                approval_state: "none".to_string(),
                verification_result: None,
                error: Some(err.clone()),
                duration_ms: start.elapsed().as_millis() as u64,
            },
        );
        return VisionAnalysisReply {
            ok: false,
            execution_id: exec_id,
            provider_id: entry.id.clone(),
            model_id: chosen_model,
            frame_id: Some(use_frame_id),
            active_window_title: win_title,
            capability_mismatch: false,
            suggested_alternatives: Vec::new(),
            analysis: None,
            error: Some(err),
            endpoint_path: Some(safe_path),
            duration_ms: start.elapsed().as_millis() as u64,
        };
    }

    let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let analysis_text = if is_anthropic {
        parsed
            .pointer("/content/0/text")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    } else if is_gemini {
        parsed
            .pointer("/candidates/0/content/parts/0/text")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    } else if is_ollama {
        parsed
            .pointer("/message/content")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    } else {
        parsed
            .pointer("/choices/0/message/content")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };

    let duration_ms = start.elapsed().as_millis() as u64;
    append_timeline_entry(
        alpha_home,
        VisionTimelineEntry {
            id: format!("vt-{}", Uuid::new_v4().simple()),
            execution_id: exec_id.clone(),
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
            mode: "guide".to_string(),
            stage: "analysis".to_string(),
            status: "completed".to_string(),
            provider_id: Some(entry.id.clone()),
            model_id: Some(chosen_model.clone()),
            active_window: win_title.clone(),
            instruction: prompt.trim().to_string(),
            summary: analysis_text.chars().take(240).collect(),
            actions_executed: 0,
            approval_state: "none".to_string(),
            verification_result: Some(format!("frame_{use_frame_id}")),
            error: None,
            duration_ms,
        },
    );
    emit_vision_event(app, "completed", json!({ "execution_id": exec_id, "stage": "Visual analysis completed", "frame_id": use_frame_id }));
    VisionAnalysisReply {
        ok: true,
        execution_id: exec_id,
        provider_id: entry.id.clone(),
        model_id: chosen_model,
        frame_id: Some(use_frame_id),
        active_window_title: win_title,
        capability_mismatch: false,
        suggested_alternatives: Vec::new(),
        analysis: Some(analysis_text),
        error: None,
        endpoint_path: Some(safe_path),
        duration_ms,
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
fn set_window_affinity(win: &tauri::WebviewWindow, excluded: bool) -> bool {
    if let Ok(hwnd) = win.hwnd() {
        return alpha_sys::windows::desktop::set_window_capture_excluded(
            hwnd.0 as usize as u64,
            excluded,
        )
        .is_ok();
    }
    false
}

#[cfg(not(target_os = "windows"))]
fn set_window_affinity(_win: &tauri::WebviewWindow, _excluded: bool) -> bool {
    false
}

pub(crate) fn try_exclude_window_from_capture(win: &tauri::WebviewWindow) -> bool {
    set_window_affinity(win, true)
}

/// Temporarily hide the `main` window from OS capture (`WDA_EXCLUDEFROMCAPTURE`) ONLY for the
/// duration of an internal ALPHA VISION frame capture, then immediately restore `WDA_NONE` (0)
/// so users can still take normal OS screenshots (`Win+Shift+S`, `PrtSc`, Snipping Tool) of ALPHA CODE.
pub struct TempMainCaptureGuard<'a> {
    app: &'a AppHandle,
    state: &'a EmbeddedVisionState,
    excluded: bool,
}

impl<'a> TempMainCaptureGuard<'a> {
    pub fn enter(app: &'a AppHandle, state: &'a EmbeddedVisionState) -> Self {
        let mut excluded = false;
        if let Some(main_win) = app.get_webview_window("main") {
            excluded = set_window_affinity(&main_win, true);
        }
        if let Some(bar_win) = app.get_webview_window(COMMAND_BAR_LABEL) {
            let _ = set_window_affinity(&bar_win, true);
        }
        state.self_excluded.store(excluded, Ordering::Relaxed);
        if excluded {
            // Allow DWM one composition cycle before BitBlt reads the desktop surface.
            std::thread::sleep(Duration::from_millis(35));
        }
        Self {
            app,
            state,
            excluded,
        }
    }
}

impl Drop for TempMainCaptureGuard<'_> {
    fn drop(&mut self) {
        if self.excluded {
            if let Some(main_win) = self.app.get_webview_window("main") {
                let _ = set_window_affinity(&main_win, false);
            }
            self.state.self_excluded.store(false, Ordering::Relaxed);
        }
    }
}

/// Keep the floating `command-bar` HUD excluded without blocking OS screenshots of `main`.
pub fn exclude_overlay_only_from_capture(app: &AppHandle, state: &EmbeddedVisionState) -> bool {
    if let Some(main_win) = app.get_webview_window("main") {
        let _ = set_window_affinity(&main_win, false);
    }
    let bar_ok = app
        .get_webview_window(COMMAND_BAR_LABEL)
        .map(|bar_win| set_window_affinity(&bar_win, true))
        .unwrap_or(false);
    state.self_excluded.store(false, Ordering::Relaxed);
    bar_ok
}

pub const ORB_SIZE: f64 = 88.0;
pub const PANEL_WIDTH: f64 = 400.0;
pub const PANEL_HEIGHT: f64 = 560.0;

pub fn resize_command_bar_window(app: &AppHandle, height: f64) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(COMMAND_BAR_LABEL) {
        let clamped = height.clamp(ORB_SIZE, 680.0);
        let w = if clamped <= 100.0 { ORB_SIZE } else { PANEL_WIDTH };
        win.set_size(tauri::LogicalSize::new(w, clamped))
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Resize the floating ALPHA circular assistant between its compact circle (`88x88`)
/// and its anchored unified voice+text panel (`400x560`), keeping the circle anchored
/// to the monitor edge so it never jumps off-screen.
pub fn set_command_bar_expanded_window(
    app: &AppHandle,
    alpha_home: &Path,
    expanded: bool,
) -> Result<bool, String> {
    let Some(win) = app.get_webview_window(COMMAND_BAR_LABEL) else {
        return Ok(false);
    };
    let scale = win.scale_factor().unwrap_or(1.0);
    let cur_pos = win.outer_position().unwrap_or(PhysicalPosition::new(40, 40));
    let cur_size = win
        .outer_size()
        .unwrap_or(tauri::PhysicalSize::new((ORB_SIZE * scale) as u32, (ORB_SIZE * scale) as u32));

    let (target_w, target_h) = if expanded {
        (PANEL_WIDTH, PANEL_HEIGHT)
    } else {
        (ORB_SIZE, ORB_SIZE)
    };
    let target_pw = (target_w * scale).round() as i32;
    let target_ph = (target_h * scale).round() as i32;

    let mon_size = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| *m.size())
        .unwrap_or(tauri::PhysicalSize::new(1920, 1080));
    let mon_w = mon_size.width as i32;
    let mon_h = mon_size.height as i32;

    // Anchor circle's right/bottom corner when expanding from right or bottom half of screen.
    let anchor_right = cur_pos.x + (cur_size.width as i32);
    let anchor_bottom = cur_pos.y + (cur_size.height as i32);
    let on_right_half = cur_pos.x + (cur_size.width as i32 / 2) > mon_w / 2;
    let on_bottom_half = cur_pos.y + (cur_size.height as i32 / 2) > mon_h / 2;

    let new_x = if on_right_half {
        anchor_right - target_pw
    } else {
        cur_pos.x
    }
    .clamp(8, (mon_w - target_pw - 8).max(8));
    let new_y = if on_bottom_half {
        anchor_bottom - target_ph
    } else {
        cur_pos.y
    }
    .clamp(8, (mon_h - target_ph - 48).max(8));

    win.set_size(tauri::LogicalSize::new(target_w, target_h))
        .map_err(|e| e.to_string())?;
    let _ = win.set_position(PhysicalPosition::new(new_x, new_y));
    if !expanded {
        let _ = save_command_bar_pos(alpha_home, new_x, new_y);
    }
    let _ = app.emit("alpha://command-bar-expanded", json!({ "expanded": expanded }));
    Ok(expanded)
}

pub fn show_command_bar_window(app: &AppHandle, alpha_home: &Path) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window(COMMAND_BAR_LABEL) {
        if let Some(pos) = load_command_bar_pos(alpha_home) {
            let _ = win.set_position(PhysicalPosition::new(pos.x, pos.y));
        }
        let _ = try_exclude_window_from_capture(&win);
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
    .title("ALPHA")
    .inner_size(ORB_SIZE, ORB_SIZE)
    .min_inner_size(ORB_SIZE, ORB_SIZE)
    .resizable(false)
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .focused(true);

    if let Some(pos) = load_command_bar_pos(alpha_home) {
        builder = builder.position(pos.x as f64, pos.y as f64);
    } else if let Some(mon) = app.primary_monitor().ok().flatten() {
        let scale = mon.scale_factor();
        let logical_w = mon.size().width as f64 / scale;
        let logical_h = mon.size().height as f64 / scale;
        let x = (logical_w - ORB_SIZE - 28.0).max(16.0);
        let y = (logical_h - ORB_SIZE - 84.0).max(24.0);
        builder = builder.position(x, y);
    } else {
        builder = builder.center();
    }

    let win = builder
        .build()
        .map_err(|e| format!("Failed to create floating ALPHA window: {e}"))?;
    let _ = try_exclude_window_from_capture(&win);
    let _ = app.emit("alpha://command-bar-toggled", json!({ "visible": true }));
    Ok(true)
}

pub fn hide_command_bar_window(app: &AppHandle) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window(COMMAND_BAR_LABEL) {
        win.hide().map_err(|e| e.to_string())?;
        let _ = app.emit("alpha://command-bar-toggled", json!({ "visible": false }));
    }
    Ok(false)
}

pub fn toggle_command_bar_window(app: &AppHandle, alpha_home: &Path) -> Result<bool, String> {
    if let Some(win) = app.get_webview_window(COMMAND_BAR_LABEL) {
        if win.is_visible().unwrap_or(false) {
            return hide_command_bar_window(app);
        }
    }
    show_command_bar_window(app, alpha_home)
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
    let active_window_title = frame.active_window.map(|w| w.title);
    if let Some(ref url) = data_url {
        if let Ok(mut ring) = state.frame_snapshots.lock() {
            let dup = ring.front().is_some_and(|head| head.frame_id == frame.frame_id);
            if !dup && (changed || ring.is_empty()) {
                ring.push_front(FrameSnapshotEntry {
                    frame_id: frame.frame_id,
                    captured_at_ms: frame.captured_at_ms,
                    width: frame.width,
                    height: frame.height,
                    orig_width: frame.orig_width,
                    orig_height: frame.orig_height,
                    scale_x: frame.scale_x,
                    scale_y: frame.scale_y,
                    monitor_id: frame.monitor_id.clone(),
                    active_window_title: active_window_title.clone(),
                    byte_len: frame.byte_len,
                    data_url: url.clone(),
                });
                while ring.len() > MAX_FRAME_SNAPSHOTS {
                    ring.pop_back();
                }
            }
        }
    }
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
        active_window_title,
        hud_excluded: frame.hud_excluded || state.self_excluded.load(Ordering::Relaxed),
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

    let run_started = Instant::now();
    let result = {
        let _guard = TempMainCaptureGuard::enter(app, state);
        state.runtime.run_mode_task(mode, &req, target)
    };
    let duration_ms = run_started.elapsed().as_millis() as u64;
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
            pending.insert(task_id.clone(), req.clone());
        }
    }

    let mode_label = match result.mode {
        VisionExecutionMode::Guide => "guide",
        VisionExecutionMode::DryRun => "dry_run",
        VisionExecutionMode::Act => "act",
        VisionExecutionMode::Background => "background",
    };
    append_timeline_entry(
        &crate::alpha_home(),
        VisionTimelineEntry {
            id: format!("vt-{}", Uuid::new_v4().simple()),
            execution_id: result.task_id.clone(),
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
            mode: mode_label.to_string(),
            stage: if result.status == "plan_ready" {
                "planning".to_string()
            } else if result.status == "needs_approval" {
                "waiting_approval".to_string()
            } else if result.mode == VisionExecutionMode::Act {
                "executing".to_string()
            } else {
                "observing".to_string()
            },
            status: result.status.clone(),
            provider_id: None,
            model_id: None,
            active_window: result
                .observation
                .as_ref()
                .and_then(|o| o.window.as_ref())
                .map(|w| w.title.clone()),
            instruction: req.objective.clone(),
            summary: result.summary.clone(),
            actions_executed: result.actions_executed,
            approval_state: if result.status == "needs_approval" {
                "pending".to_string()
            } else if result.status == "plan_ready" {
                "review_required".to_string()
            } else {
                "none".to_string()
            },
            verification_result: result
                .task_result
                .as_ref()
                .and_then(|tr| tr.verification.as_ref())
                .map(|v| v.actual_state_summary.clone()),
            error: result.error.clone(),
            duration_ms,
        },
    );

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
    let run_started = Instant::now();
    let result = state
        .runtime
        .run_mode_task(VisionExecutionMode::Act, &req, target);
    let duration_ms = run_started.elapsed().as_millis() as u64;
    state.esc_active.store(false, Ordering::Relaxed);
    append_timeline_entry(
        &crate::alpha_home(),
        VisionTimelineEntry {
            id: format!("vt-{}", Uuid::new_v4().simple()),
            execution_id: result.task_id.clone(),
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
            mode: "act".to_string(),
            stage: "executing".to_string(),
            status: result.status.clone(),
            provider_id: None,
            model_id: None,
            active_window: result
                .observation
                .as_ref()
                .and_then(|o| o.window.as_ref())
                .map(|w| w.title.clone()),
            instruction: req.objective,
            summary: result.summary.clone(),
            actions_executed: result.actions_executed,
            approval_state: "approved".to_string(),
            verification_result: result
                .task_result
                .as_ref()
                .and_then(|tr| tr.verification.as_ref())
                .map(|v| v.actual_state_summary.clone()),
            error: result.error.clone(),
            duration_ms,
        },
    );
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
        if state
            .hotkey_started
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        state.hotkey_stop.store(false, Ordering::Release);
        let stop = Arc::clone(&state.hotkey_stop);
        let esc_active = Arc::clone(&state.esc_active);
        let esc_clear = Arc::clone(&state.esc_active);
        let runtime = Arc::clone(&state.runtime);
        let app_toggle = app.clone();
        let app_ptt = app.clone();
        let app_esc = app;
        if alpha_sys::windows::desktop::spawn_global_hotkey_listener(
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
                esc_clear.store(false, Ordering::Release);
                let _ = alpha_sys::windows::desktop::release_all_held_inputs();
                runtime.emergency_stop("physical_user", "Double-Escape emergency stop");
                emit_vision_event(
                    &app_esc,
                    "emergency_stop",
                    json!({ "reason": "Double-Escape emergency stop" }),
                );
            },
        )
        .is_err()
        {
            state.hotkey_started.store(false, Ordering::Release);
        }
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
            hotkey_started: AtomicBool::new(false),
            self_excluded: AtomicBool::new(false),
            pending_plans: Mutex::new(HashMap::new()),
            frame_snapshots: Mutex::new(VecDeque::new()),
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
        assert_eq!(list_frame_snapshots(&state).len(), 1);
        clear_frame_snapshots(&state);
        assert!(list_frame_snapshots(&state).is_empty());
    }

    #[test]
    fn capture_target_parses_window_and_active_window() {
        assert_eq!(parse_capture_target(Some("active_window")), CaptureTarget::ActiveWindow);
        assert_eq!(parse_capture_target(Some("window:42")), CaptureTarget::Window(42));
        assert_eq!(parse_capture_target(Some("virtual")), CaptureTarget::VirtualDesktop);
        assert_eq!(parse_capture_target(Some("primary")), CaptureTarget::PrimaryMonitor);
    }

    #[test]
    fn element_grounding_ranks_accessibility_and_flags_ambiguity() {
        let els = vec![
            DetectedUiElement {
                id: "ocr-1".into(),
                kind: UiElementKind::Text,
                label: "Settings".into(),
                source: "ocr".into(),
                bbox: Rect { x: 10, y: 10, width: 80, height: 24 },
                confidence: 0.85,
                interactable: false,
                value: None,
            },
            DetectedUiElement {
                id: "uia-1".into(),
                kind: UiElementKind::Button,
                label: "Settings".into(),
                source: "accessibility_uia".into(),
                bbox: Rect { x: 100, y: 10, width: 90, height: 32 },
                confidence: 0.95,
                interactable: true,
                value: None,
            },
        ];
        let (ranked, ambiguous) = rank_grounding_candidates(&els, "settings");
        assert_eq!(ranked[0].id, "uia-1");
        assert_eq!(ranked[0].recommended_strategy, "accessibility_element_first");
        assert!(!ambiguous, "clear accessibility button should outrank plain OCR text");

        let twin = vec![
            els[1].clone(),
            DetectedUiElement { id: "uia-2".into(), bbox: Rect { x: 240, y: 10, width: 90, height: 32 }, ..els[1].clone() },
        ];
        let (_, twin_ambiguous) = rank_grounding_candidates(&twin, "settings");
        assert!(twin_ambiguous);
    }

    #[test]
    fn vision_timeline_persists_filters_and_clears() {
        let dir = std::env::temp_dir().join(format!("alpha-vtl-{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        append_timeline_entry(
            &dir,
            VisionTimelineEntry {
                id: "t1".into(),
                execution_id: "e1".into(),
                timestamp_ms: 1000,
                mode: "guide".into(),
                stage: "analysis".into(),
                status: "completed".into(),
                provider_id: Some("groq".into()),
                model_id: Some("llama".into()),
                active_window: Some("VS Code".into()),
                instruction: "Inspect error banner".into(),
                summary: "Build error shown".into(),
                actions_executed: 0,
                approval_state: "none".into(),
                verification_result: Some("frame_1".into()),
                error: None,
                duration_ms: 120,
            },
        );
        append_timeline_entry(
            &dir,
            VisionTimelineEntry {
                id: "t2".into(),
                execution_id: "e2".into(),
                timestamp_ms: 2000,
                mode: "dry_run".into(),
                stage: "plan".into(),
                status: "plan_ready".into(),
                provider_id: None,
                model_id: None,
                active_window: Some("Browser".into()),
                instruction: "Fill form".into(),
                summary: "Plan ready".into(),
                actions_executed: 0,
                approval_state: "pending".into(),
                verification_result: None,
                error: None,
                duration_ms: 40,
            },
        );
        assert_eq!(query_timeline(&dir, Some("error"), None, None, 20).len(), 1);
        assert_eq!(query_timeline(&dir, None, Some("dry_run"), None, 20).len(), 1);
        assert_eq!(query_timeline(&dir, None, None, Some("completed"), 20).len(), 1);
        clear_timeline(&dir).unwrap();
        assert!(query_timeline(&dir, None, None, None, 20).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn vision_capability_check_flags_text_only_model_honestly() {
        let entry = ProviderRegistryEntry {
            id: "text-only".into(),
            name: "Text Only".into(),
            description: "".into(),
            protocol: "openai_compatible".into(),
            base_url: "http://127.0.0.1:9999/v1".into(),
            env_var: "".into(),
            configured: true,
            local: true,
            custom: true,
            default_model: "llama-3-8b-text".into(),
            selected_model: None,
            manual_models: Vec::new(),
            shadowed_builtin: false,
            fallback_env_var: None,
            capabilities: crate::provider_registry::ProviderCapabilities {
                streaming: true,
                tool_calling: false,
                vision: false,
                structured_output: false,
                context_window: 8192,
                output_limit: 1024,
            },
        };
        assert!(!check_vision_model_support(&entry, "llama-3-8b-text"));
        assert!(check_vision_model_support(&entry, "qwen2.5-vl-7b-instruct"));
    }
}
