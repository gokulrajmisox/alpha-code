//! Skydive-class local autonomous computer-use engine powered by dual Ollama models:
//! - Vision model (`qwen3-vl:2b`): screenshot interpretation, visual grounding, verification.
//! - Reasoning model (`qwen3.5:2b`): intent, planning, structured action selection, recovery.
//!
//! Strictly local-first (`#![forbid(unsafe_code)]`), reuses `alpha_vision` native Windows
//! capture, UI Automation, PaddleOCR/Tesseract, `SafetyController`, and `WindowsDesktopBackend`.
//! Zero fabricated coordinates, zero fake progress, zero cloud fallback.

use crate::jarvis_session::{JarvisManager, JarvisState};
use crate::mcp_config::{strip_utf8_bom, write_json_atomic};
use crate::ollama_runtime::{ModelRole, OllamaChatMessage, OllamaManager};
use crate::vision_bridge::{self, EmbeddedVisionState, TempMainCaptureGuard};
use alpha_vision::computer_use::{
    classify_action_risk, compute_frame_diff_ratio, ExtendedDesktopAction, RiskLevel,
};
use alpha_vision::perception::{DesktopObservation, UiElementKind};
use alpha_vision::platform::{CaptureTarget, DesktopAction, MouseButton, Rect, WindowInfo};
use alpha_vision::safety::{ActionExecutionContext, PhysicalConfirmationGate};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;
use uuid::Uuid;

pub const DEFAULT_MAX_ITERATIONS: u32 = 25;
pub const DEFAULT_MAX_TOOL_CALLS: u32 = 50;
pub const DEFAULT_MAX_DURATION_SECS: u64 = 600;
pub const DEFAULT_MAX_RETRIES: u32 = 2;
pub const MAX_IDENTICAL_ACTIONS: usize = 3;
const MAX_HISTORY_TASKS: usize = 50;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ElementBounds {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl From<Rect> for ElementBounds {
    fn from(r: Rect) -> Self {
        Self {
            x: r.x,
            y: r.y,
            width: r.width,
            height: r.height,
        }
    }
}

/// Unified grounding representation across Windows UI Automation, OCR, and Qwen3-VL vision.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnifiedElement {
    pub element_id: String,
    #[serde(rename = "type")]
    pub element_type: String,
    pub name: String,
    pub text: String,
    pub bounds: ElementBounds,
    pub confidence: f32,
    /// `"uia"` | `"ocr"` | `"vision"`
    pub source: String,
    pub enabled: bool,
    pub visible: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnifiedObservation {
    pub frame_id: Option<u64>,
    pub timestamp_ms: u64,
    pub active_window: Option<WindowInfo>,
    pub visible_windows: Vec<WindowInfo>,
    pub screen_width: u32,
    pub screen_height: u32,
    pub ocr_engine: String,
    pub ocr_available: bool,
    pub ocr_text_preview: String,
    pub a11y_engine: String,
    pub a11y_available: bool,
    pub elements: Vec<UnifiedElement>,
    pub screenshot_data_url: Option<String>,
    pub summary: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiscoveredApp {
    pub id: String,
    pub name: String,
    pub executable: String,
    pub installed: bool,
    pub path: Option<String>,
    pub safe_auto_launch: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActionExecutionRecord {
    pub execution_id: String,
    pub action_id: String,
    #[serde(rename = "type")]
    pub action_type: String,
    pub target: Value,
    pub parameters: Value,
    pub timestamp_ms: i64,
    pub timeout_ms: u64,
    pub result: String,
    pub verification_state: String,
    pub frame_diff_ratio: Option<f32>,
    pub model_used: Option<String>,
    pub risk_level: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TaskLimits {
    pub max_iterations: u32,
    pub max_tool_calls: u32,
    pub max_duration_secs: u64,
    pub max_retries: u32,
}

impl Default for TaskLimits {
    fn default() -> Self {
        Self {
            max_iterations: DEFAULT_MAX_ITERATIONS,
            max_tool_calls: DEFAULT_MAX_TOOL_CALLS,
            max_duration_secs: DEFAULT_MAX_DURATION_SECS,
            max_retries: DEFAULT_MAX_RETRIES,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PendingStepApproval {
    pub approval_id: String,
    pub execution_id: String,
    pub action_id: String,
    pub summary: String,
    pub reason: String,
    pub risk_level: String,
    pub action: Value,
    pub created_at_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ComputerUseTaskRecord {
    pub execution_id: String,
    pub conversation_id: String,
    pub goal: String,
    pub status: String, // "running" | "paused" | "waiting_approval" | "completed" | "failed" | "cancelled"
    pub current_activity: String,
    pub plan_steps: Vec<String>,
    pub completed_steps: Vec<String>,
    pub failed_steps: Vec<String>,
    pub iterations: u32,
    pub tool_calls: u32,
    pub vision_model: String,
    pub reasoning_model: String,
    pub active_window: Option<String>,
    pub actions: Vec<ActionExecutionRecord>,
    pub pending_approval: Option<PendingStepApproval>,
    pub final_summary: Option<String>,
    pub error: Option<String>,
    pub started_at_ms: i64,
    pub completed_at_ms: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ComputerUseEvent {
    pub execution_id: String,
    pub conversation_id: String,
    pub kind: String,
    pub activity: String,
    pub status: String,
    pub iteration: u32,
    pub tool_calls: u32,
    pub active_window: Option<String>,
    pub action: Option<ActionExecutionRecord>,
    pub pending_approval: Option<PendingStepApproval>,
    pub message: Option<String>,
    pub timestamp_ms: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlannedAction {
    Observe,
    ClickElement {
        element_id: String,
        #[serde(default)]
        double: bool,
        #[serde(default = "default_left")]
        button: String,
    },
    ClickCoords {
        x: i32,
        y: i32,
        #[serde(default)]
        double: bool,
        #[serde(default = "default_left")]
        button: String,
    },
    Drag {
        from_x: i32,
        from_y: i32,
        to_x: i32,
        to_y: i32,
    },
    Scroll {
        dx: i32,
        dy: i32,
    },
    TypeText {
        text: String,
    },
    KeyCombo {
        keys: Vec<String>,
    },
    FocusWindow {
        title_contains: String,
    },
    LaunchApp {
        program: String,
        #[serde(default)]
        args: Vec<String>,
    },
    Wait {
        ms: u64,
    },
    AskApproval {
        summary: String,
        reason: String,
    },
    Finish {
        summary: String,
    },
    Fail {
        reason: String,
    },
}

fn default_left() -> String {
    "left".to_string()
}

fn parse_mouse_button(s: &str) -> MouseButton {
    match s.trim().to_ascii_lowercase().as_str() {
        "right" => MouseButton::Right,
        "middle" => MouseButton::Middle,
        _ => MouseButton::Left,
    }
}

fn element_kind_str(kind: UiElementKind) -> &'static str {
    match kind {
        UiElementKind::Button => "button",
        UiElementKind::TextInput => "text_input",
        UiElementKind::Menu => "menu",
        UiElementKind::Dialog => "dialog",
        UiElementKind::ErrorDialog => "error_dialog",
        UiElementKind::Tab => "tab",
        UiElementKind::List => "list",
        UiElementKind::Table => "table",
        UiElementKind::Toolbar => "toolbar",
        UiElementKind::Browser => "browser",
        UiElementKind::Terminal => "terminal",
        UiElementKind::IdePanel => "ide_panel",
        UiElementKind::Text => "text",
        UiElementKind::Unknown => "unknown",
    }
}

pub fn observation_to_unified_elements(obs: &DesktopObservation) -> Vec<UnifiedElement> {
    obs.ui_elements
        .iter()
        .map(|el| UnifiedElement {
            element_id: el.id.clone(),
            element_type: element_kind_str(el.kind).to_string(),
            name: el.label.clone(),
            text: el.value.clone().unwrap_or_else(|| el.label.clone()),
            bounds: el.bbox.into(),
            confidence: el.confidence,
            source: if el.source.to_ascii_lowercase().contains("uia")
                || el.source.to_ascii_lowercase().contains("access")
            {
                "uia".to_string()
            } else if el.source.to_ascii_lowercase().contains("ocr") {
                "ocr".to_string()
            } else {
                "vision".to_string()
            },
            enabled: el.interactable,
            visible: el.bbox.width > 0 && el.bbox.height > 0,
        })
        .collect()
}

pub fn validate_coords_in_bounds(x: i32, y: i32, screen_w: u32, screen_h: u32) -> Result<(), String> {
    if screen_w == 0 || screen_h == 0 {
        return Err("Screen dimensions unavailable; refusing blind coordinate click.".to_string());
    }
    if x < 0 || y < 0 || x >= screen_w as i32 || y >= screen_h as i32 {
        return Err(format!(
            "Coordinate ({x}, {y}) is outside current screen bounds ({screen_w}×{screen_h})."
        ));
    }
    Ok(())
}

pub fn resolve_element_center(
    elements: &[UnifiedElement],
    element_id: &str,
) -> Result<(i32, i32, UnifiedElement), String> {
    let el = elements
        .iter()
        .find(|e| e.element_id == element_id)
        .ok_or_else(|| {
            format!("Element '{element_id}' not found in the current observation. Re-observe before acting.")
        })?;
    if !el.visible || el.bounds.width <= 0 || el.bounds.height <= 0 {
        return Err(format!("Element '{element_id}' has invalid/hidden bounds."));
    }
    let cx = el.bounds.x + el.bounds.width / 2;
    let cy = el.bounds.y + el.bounds.height / 2;
    Ok((cx, cy, el.clone()))
}

pub fn parse_planned_action_json(raw: &str) -> Result<PlannedAction, String> {
    let trimmed = raw.trim();
    let json_slice = if let Some(start) = trimmed.find('{') {
        if let Some(end) = trimmed.rfind('}') {
            if end >= start {
                &trimmed[start..=end]
            } else {
                trimmed
            }
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    serde_json::from_str::<PlannedAction>(json_slice)
        .map_err(|e| format!("Reasoning model did not return a valid action JSON ({e}). Raw: {}", trimmed.chars().take(240).collect::<String>()))
}

pub fn history_path(alpha_home: &Path) -> PathBuf {
    alpha_home.join("vision-computer-use-history.json")
}

pub fn load_history(alpha_home: &Path) -> Vec<ComputerUseTaskRecord> {
    let Ok(raw) = fs::read_to_string(history_path(alpha_home)) else {
        return Vec::new();
    };
    serde_json::from_str(strip_utf8_bom(&raw)).unwrap_or_default()
}

pub fn save_task_record(alpha_home: &Path, rec: &ComputerUseTaskRecord) {
    let mut list = load_history(alpha_home);
    if let Some(pos) = list.iter().position(|r| r.execution_id == rec.execution_id) {
        list[pos] = rec.clone();
    } else {
        list.insert(0, rec.clone());
    }
    if list.len() > MAX_HISTORY_TASKS {
        list.truncate(MAX_HISTORY_TASKS);
    }
    let _ = write_json_atomic(&history_path(alpha_home), &list);
}

fn find_on_path(bin: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let p = dir.join(bin);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// Discover real installed Windows applications (never fabricated).
pub fn discover_installed_apps() -> Vec<DiscoveredApp> {
    let candidates: Vec<(&str, &str, &str, Vec<&str>, bool)> = vec![
        ("notepad", "Notepad", "notepad.exe", vec![r"C:\Windows\System32\notepad.exe"], true),
        ("explorer", "File Explorer", "explorer.exe", vec![r"C:\Windows\explorer.exe"], true),
        ("chrome", "Google Chrome", "chrome.exe", vec![
            r"C:\Program Files\Google\Chrome\Application\chrome.exe",
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        ], true),
        ("edge", "Microsoft Edge", "msedge.exe", vec![
            r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
            r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        ], true),
        ("vscode", "Visual Studio Code", "code.cmd", vec![], true),
        ("terminal", "Windows Terminal", "wt.exe", vec![], true),
        ("powershell", "PowerShell", "powershell.exe", vec![r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe"], true),
        ("paint", "Paint", "mspaint.exe", vec![r"C:\Windows\System32\mspaint.exe"], true),
        ("calc", "Calculator", "calc.exe", vec![r"C:\Windows\System32\calc.exe"], true),
        ("settings", "Windows Settings", "ms-settings:", vec![], true),
    ];

    candidates
        .into_iter()
        .map(|(id, name, exe, static_paths, safe)| {
            if exe == "ms-settings:" {
                return DiscoveredApp {
                    id: id.to_string(),
                    name: name.to_string(),
                    executable: exe.to_string(),
                    installed: cfg!(windows),
                    path: Some("ms-settings:".to_string()),
                    safe_auto_launch: safe,
                };
            }
            let found = static_paths
                .into_iter()
                .map(PathBuf::from)
                .find(|p| p.is_file())
                .or_else(|| find_on_path(exe));
            DiscoveredApp {
                id: id.to_string(),
                name: name.to_string(),
                executable: exe.to_string(),
                installed: found.is_some(),
                path: found.map(|p| p.to_string_lossy().to_string()),
                safe_auto_launch: safe,
            }
        })
        .collect()
}

pub fn is_safe_app_program(program: &str) -> bool {
    let p = program.trim().to_ascii_lowercase();
    matches!(
        p.as_str(),
        "notepad"
            | "notepad.exe"
            | "explorer"
            | "explorer.exe"
            | "chrome"
            | "chrome.exe"
            | "msedge"
            | "msedge.exe"
            | "code"
            | "code.cmd"
            | "wt"
            | "wt.exe"
            | "calc"
            | "calc.exe"
            | "mspaint"
            | "mspaint.exe"
            | "ms-settings:"
    )
}

pub fn capture_unified_observation(
    app: Option<&AppHandle>,
    vision: &EmbeddedVisionState,
    target_monitor: Option<&str>,
    include_screenshot_data_url: bool,
) -> Result<UnifiedObservation, String> {
    let target = match target_monitor.map(str::trim).unwrap_or("primary") {
        "active_window" => CaptureTarget::ActiveWindow,
        "virtual" => CaptureTarget::VirtualDesktop,
        "primary" | "" => CaptureTarget::PrimaryMonitor,
        other => CaptureTarget::Monitor(other.to_string()),
    };

    let obs = {
        let _guard = app.map(|a| TempMainCaptureGuard::enter(a, vision));
        vision
            .runtime
            .observe_perception("computer_use_agent", target)
            .map_err(|e| format!("Desktop perception failed: {e}"))?
    };

    let visible_windows = vision_bridge::list_windows_impl(vision).unwrap_or_default();
    let (screen_width, screen_height, shot_url) = if include_screenshot_data_url {
        let cap = {
            let _guard = app.map(|a| TempMainCaptureGuard::enter(a, vision));
            vision_bridge::capture_gated_impl(vision, target_monitor, true).ok()
        };
        match cap {
            Some(c) => (c.orig_width, c.orig_height, c.data_url),
            None => (
                obs.monitors.first().map(|m| m.rect.width.max(0) as u32).unwrap_or(0),
                obs.monitors.first().map(|m| m.rect.height.max(0) as u32).unwrap_or(0),
                None,
            ),
        }
    } else {
        (
            obs.monitors.first().map(|m| m.rect.width.max(0) as u32).unwrap_or(0),
            obs.monitors.first().map(|m| m.rect.height.max(0) as u32).unwrap_or(0),
            None,
        )
    };

    let elements = observation_to_unified_elements(&obs);
    Ok(UnifiedObservation {
        frame_id: obs.frame_id,
        timestamp_ms: obs.timestamp_ms,
        active_window: obs.window,
        visible_windows,
        screen_width,
        screen_height,
        ocr_engine: obs.ocr.engine,
        ocr_available: obs.ocr.available,
        ocr_text_preview: obs.ocr.full_text.chars().take(1200).collect(),
        a11y_engine: obs.accessibility.engine,
        a11y_available: obs.accessibility.available,
        elements,
        screenshot_data_url: shot_url,
        summary: obs.summary,
    })
}

fn action_signature(action: &PlannedAction) -> String {
    serde_json::to_string(action).unwrap_or_default()
}

fn needs_human_approval(action: &PlannedAction, active_title: Option<&str>) -> Option<(RiskLevel, String)> {
    match action {
        PlannedAction::AskApproval { reason, .. } => {
            return Some((RiskLevel::High, reason.clone()));
        }
        PlannedAction::Observe
        | PlannedAction::Wait { .. }
        | PlannedAction::Finish { .. }
        | PlannedAction::Fail { .. } => return None,
        PlannedAction::LaunchApp { program, .. } => {
            if !is_safe_app_program(program) {
                return Some((
                    RiskLevel::High,
                    format!("Launching unallowlisted application '{program}' requires approval."),
                ));
            }
            let (risk, reason) = classify_action_risk(
                &ExtendedDesktopAction::LaunchApp {
                    program: program.clone(),
                    args: Vec::new(),
                },
                active_title,
            );
            if risk >= RiskLevel::High {
                return Some((risk, reason));
            }
            return None;
        }
        PlannedAction::TypeText { text } => {
            let (risk, reason) = classify_action_risk(
                &ExtendedDesktopAction::Core {
                    action: DesktopAction::TypeText { text: text.clone() },
                },
                active_title,
            );
            if risk >= RiskLevel::High {
                return Some((risk, reason));
            }
            return None;
        }
        PlannedAction::KeyCombo { keys } => {
            let (risk, reason) = classify_action_risk(
                &ExtendedDesktopAction::Core {
                    action: DesktopAction::KeyCombo { keys: keys.clone() },
                },
                active_title,
            );
            if risk >= RiskLevel::High {
                return Some((risk, reason));
            }
            return None;
        }
        PlannedAction::ClickCoords { x, y, button, double } => {
            let (risk, reason) = classify_action_risk(
                &ExtendedDesktopAction::Core {
                    action: DesktopAction::Click {
                        x: *x,
                        y: *y,
                        button: parse_mouse_button(button),
                        double: *double,
                    },
                },
                active_title,
            );
            if risk >= RiskLevel::High {
                return Some((risk, reason));
            }
            return None;
        }
        PlannedAction::ClickElement { element_id, .. } => {
            let (risk, reason) = classify_action_risk(
                &ExtendedDesktopAction::FindAndClickElement {
                    label: element_id.clone(),
                    prefer_accessibility: true,
                },
                active_title,
            );
            if risk >= RiskLevel::High {
                return Some((risk, reason));
            }
            return None;
        }
        PlannedAction::Drag { from_x, from_y, to_x, to_y } => {
            let (risk, reason) = classify_action_risk(
                &ExtendedDesktopAction::Core {
                    action: DesktopAction::Drag {
                        from_x: *from_x,
                        from_y: *from_y,
                        to_x: *to_x,
                        to_y: *to_y,
                        button: MouseButton::Left,
                    },
                },
                active_title,
            );
            if risk >= RiskLevel::High {
                return Some((risk, reason));
            }
            return None;
        }
        PlannedAction::Scroll { .. } | PlannedAction::FocusWindow { .. } => {
            let lower = active_title.unwrap_or("").to_ascii_lowercase();
            if ["1password", "bitwarden", "keepass", "password", "checkout", "billing", "payment"]
                .iter()
                .any(|k| lower.contains(k))
            {
                return Some((
                    RiskLevel::Critical,
                    "Active window matches credential, password, or payment policy.".to_string(),
                ));
            }
            None
        }
    }
}

struct ActiveRunControls {
    #[allow(dead_code)]
    execution_id: String,
    cancelled: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    resume_notify: Arc<Notify>,
    approval_waiter: Mutex<HashMap<String, tokio::sync::oneshot::Sender<bool>>>,
}

pub struct ComputerUseManager {
    alpha_home: PathBuf,
    active: Mutex<Option<Arc<ActiveRunControls>>>,
}

impl ComputerUseManager {
    pub fn new(alpha_home: PathBuf) -> Self {
        Self {
            alpha_home,
            active: Mutex::new(None),
        }
    }

    #[allow(dead_code)]
    pub fn active_execution_id(&self) -> Option<String> {
        self.active
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|a| a.execution_id.clone()))
    }

    pub fn cancel_active(&self) -> bool {
        if let Ok(g) = self.active.lock() {
            if let Some(ctrl) = g.as_ref() {
                ctrl.cancelled.store(true, Ordering::Relaxed);
                ctrl.paused.store(false, Ordering::Relaxed);
                ctrl.resume_notify.notify_waiters();
                if let Ok(mut waiters) = ctrl.approval_waiter.lock() {
                    for (_, tx) in waiters.drain() {
                        let _ = tx.send(false);
                    }
                }
                return true;
            }
        }
        false
    }

    pub fn pause_active(&self) -> bool {
        if let Ok(g) = self.active.lock() {
            if let Some(ctrl) = g.as_ref() {
                ctrl.paused.store(true, Ordering::Relaxed);
                return true;
            }
        }
        false
    }

    pub fn resume_active(&self) -> bool {
        if let Ok(g) = self.active.lock() {
            if let Some(ctrl) = g.as_ref() {
                ctrl.paused.store(false, Ordering::Relaxed);
                ctrl.resume_notify.notify_waiters();
                return true;
            }
        }
        false
    }

    pub fn resolve_approval(&self, approval_id: &str, approved: bool) -> Result<(), String> {
        let g = self.active.lock().map_err(|_| "Control lock poisoned.".to_string())?;
        let Some(ctrl) = g.as_ref() else {
            return Err("No active computer-use task waiting for approval.".to_string());
        };
        let mut waiters = ctrl
            .approval_waiter
            .lock()
            .map_err(|_| "Approval lock poisoned.".to_string())?;
        if let Some(tx) = waiters.remove(approval_id) {
            let _ = tx.send(approved);
            Ok(())
        } else {
            Err(format!("Approval ticket '{approval_id}' not found or expired."))
        }
    }

    pub fn history(&self) -> Vec<ComputerUseTaskRecord> {
        load_history(&self.alpha_home)
    }

    fn emit_event(app: Option<&AppHandle>, ev: &ComputerUseEvent) {
        if let Some(a) = app {
            let _ = a.emit("alpha://computer-use-event", ev.clone());
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn run_task(
        self: Arc<Self>,
        app: Option<AppHandle>,
        vision: &EmbeddedVisionState,
        ollama: &OllamaManager,
        jarvis: Option<&JarvisManager>,
        goal: String,
        conversation_id: String,
        limits: TaskLimits,
        dry_run: bool,
    ) -> Result<ComputerUseTaskRecord, String> {
        let clean_goal = goal.trim().to_string();
        if clean_goal.is_empty() {
            return Err("Task goal cannot be empty.".to_string());
        }

        // Prevent two simultaneous computer-use loops competing for the mouse/keyboard.
        let execution_id = format!("cu-{}", Uuid::new_v4().simple());
        let cancelled = Arc::new(AtomicBool::new(false));
        let paused = Arc::new(AtomicBool::new(false));
        let resume_notify = Arc::new(Notify::new());
        let ctrl = Arc::new(ActiveRunControls {
            execution_id: execution_id.clone(),
            cancelled: Arc::clone(&cancelled),
            paused: Arc::clone(&paused),
            resume_notify: Arc::clone(&resume_notify),
            approval_waiter: Mutex::new(HashMap::new()),
        });
        {
            let mut g = self.active.lock().map_err(|_| "Control lock poisoned.".to_string())?;
            if g.is_some() {
                return Err("Another autonomous desktop task is already running. Stop it first.".to_string());
            }
            *g = Some(Arc::clone(&ctrl));
        }

        let ocfg = ollama.config();
        let mut rec = ComputerUseTaskRecord {
            execution_id: execution_id.clone(),
            conversation_id: conversation_id.clone(),
            goal: clean_goal.clone(),
            status: "running".to_string(),
            current_activity: "Preparing local models…".to_string(),
            plan_steps: Vec::new(),
            completed_steps: Vec::new(),
            failed_steps: Vec::new(),
            iterations: 0,
            tool_calls: 0,
            vision_model: ocfg.vision_model.clone(),
            reasoning_model: ocfg.reasoning_model.clone(),
            active_window: None,
            actions: Vec::new(),
            pending_approval: None,
            final_summary: None,
            error: None,
            started_at_ms: chrono::Utc::now().timestamp_millis(),
            completed_at_ms: None,
        };
        save_task_record(&self.alpha_home, &rec);

        let lease_ok = vision.runtime.acquire_lease(&execution_id);
        if let Err(e) = lease_ok {
            let msg = format!("Desktop control lease unavailable: {e}");
            rec.status = "failed".to_string();
            rec.error = Some(msg.clone());
            rec.completed_at_ms = Some(chrono::Utc::now().timestamp_millis());
            save_task_record(&self.alpha_home, &rec);
            if let Ok(mut g) = self.active.lock() {
                *g = None;
            }
            return Err(msg);
        }

        let started = Instant::now();
        let max_dur = Duration::from_secs(limits.max_duration_secs.max(10));
        let mut recent_sigs: VecDeque<String> = VecDeque::with_capacity(6);
        let mut last_frame_b64: Option<String> = None;
        let mut last_visual_summary = String::new();
        let mut step_retries = 0u32;

        let finalize = |rec: &mut ComputerUseTaskRecord, status: &str, activity: &str, err: Option<String>, summary: Option<String>| {
            rec.status = status.to_string();
            rec.current_activity = activity.to_string();
            rec.error = err;
            rec.final_summary = summary;
            rec.pending_approval = None;
            rec.completed_at_ms = Some(chrono::Utc::now().timestamp_millis());
            save_task_record(&self.alpha_home, rec);
            Self::emit_event(
                app.as_ref(),
                &ComputerUseEvent {
                    execution_id: rec.execution_id.clone(),
                    conversation_id: rec.conversation_id.clone(),
                    kind: status.to_string(),
                    activity: activity.to_string(),
                    status: status.to_string(),
                    iteration: rec.iterations,
                    tool_calls: rec.tool_calls,
                    active_window: rec.active_window.clone(),
                    action: None,
                    pending_approval: None,
                    message: rec.final_summary.clone().or_else(|| rec.error.clone()),
                    timestamp_ms: chrono::Utc::now().timestamp_millis(),
                },
            );
        };

        // Stage 1: Planning via Reasoning model (`qwen3.5:2b`).
        if let Some(j) = jarvis {
            let _ = j.set_state(JarvisState::Planning, Some(Some("Planning steps…".to_string())), None, app.as_ref());
        }
        rec.current_activity = "Planning task steps…".to_string();
        Self::emit_event(
            app.as_ref(),
            &ComputerUseEvent {
                execution_id: execution_id.clone(),
                conversation_id: conversation_id.clone(),
                kind: "planning".to_string(),
                activity: rec.current_activity.clone(),
                status: "running".to_string(),
                iteration: 0,
                tool_calls: 0,
                active_window: None,
                action: None,
                pending_approval: None,
                message: None,
                timestamp_ms: chrono::Utc::now().timestamp_millis(),
            },
        );

        let plan_resp = ollama
            .chat(
                ModelRole::Reasoning,
                None,
                vec![
                    OllamaChatMessage {
                        role: "system".to_string(),
                        content: "You are ALPHA VISION planner. Given a Windows desktop goal, respond with 2-5 concise numbered steps only.".to_string(),
                        images: Vec::new(),
                    },
                    OllamaChatMessage {
                        role: "user".to_string(),
                        content: clean_goal.clone(),
                        images: Vec::new(),
                    },
                ],
                0.2,
                Some(&cancelled),
                None,
            )
            .await;

        if !plan_resp.ok {
            let status = if plan_resp.cancelled { "cancelled" } else { "failed" };
            finalize(&mut rec, status, "Unable to plan task", plan_resp.error, None);
            if let Some(j) = jarvis {
                let _ = j.set_state(
                    if status == "cancelled" { JarvisState::Interrupted } else { JarvisState::Error },
                    Some(Some(rec.current_activity.clone())),
                    Some(rec.error.clone()),
                    app.as_ref(),
                );
            }
            vision.runtime.release_lease(&execution_id);
            if let Ok(mut g) = self.active.lock() { *g = None; }
            return Ok(rec);
        }
        rec.plan_steps = plan_resp
            .content
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .take(8)
            .map(String::from)
            .collect();
        save_task_record(&self.alpha_home, &rec);

        // Stage 2: Observe -> Visual Understand -> Reason -> Safety Check -> Act -> Verify Loop
        while rec.iterations < limits.max_iterations && rec.tool_calls < limits.max_tool_calls {
            if cancelled.load(Ordering::Relaxed) {
                finalize(&mut rec, "cancelled", "Stopped by user", Some("Task cancelled.".to_string()), None);
                if let Some(j) = jarvis {
                    let _ = j.set_state(JarvisState::Interrupted, Some(Some("Stopped".to_string())), None, app.as_ref());
                }
                break;
            }
            while paused.load(Ordering::Relaxed) {
                rec.status = "paused".to_string();
                rec.current_activity = "Paused — waiting to resume".to_string();
                Self::emit_event(
                    app.as_ref(),
                    &ComputerUseEvent {
                        execution_id: execution_id.clone(),
                        conversation_id: conversation_id.clone(),
                        kind: "paused".to_string(),
                        activity: rec.current_activity.clone(),
                        status: "paused".to_string(),
                        iteration: rec.iterations,
                        tool_calls: rec.tool_calls,
                        active_window: rec.active_window.clone(),
                        action: None,
                        pending_approval: None,
                        message: None,
                        timestamp_ms: chrono::Utc::now().timestamp_millis(),
                    },
                );
                resume_notify.notified().await;
                if cancelled.load(Ordering::Relaxed) {
                    break;
                }
            }
            if cancelled.load(Ordering::Relaxed) {
                finalize(&mut rec, "cancelled", "Stopped by user", Some("Task cancelled.".to_string()), None);
                break;
            }
            if started.elapsed() >= max_dur {
                finalize(
                    &mut rec,
                    "failed",
                    "Time limit reached",
                    Some(format!("Task exceeded maximum duration ({}s).", limits.max_duration_secs)),
                    None,
                );
                break;
            }

            rec.iterations += 1;

            // OBSERVE
            if let Some(j) = jarvis {
                let _ = j.set_state(JarvisState::Observing, Some(Some("Looking at your desktop…".to_string())), None, app.as_ref());
            }
            rec.current_activity = "Looking at your desktop…".to_string();
            let obs = match capture_unified_observation(app.as_ref(), vision, Some("primary"), true) {
                Ok(o) => o,
                Err(e) => {
                    finalize(&mut rec, "failed", "Observation failed", Some(e), None);
                    break;
                }
            };
            rec.active_window = obs.active_window.as_ref().map(|w| w.title.clone());

            // Change-gated Vision Inference (`qwen3-vl:2b`) — skip identical screenshots!
            let frame_changed = match (&last_frame_b64, &obs.screenshot_data_url) {
                (Some(prev), Some(curr)) => prev != curr,
                (None, Some(_)) => true,
                _ => false,
            };
            if frame_changed {
                if let Some(shot_url) = obs.screenshot_data_url.clone() {
                    let vis_resp = ollama
                        .chat(
                            ModelRole::Vision,
                            None,
                            vec![OllamaChatMessage {
                                role: "user".to_string(),
                                content: format!(
                                    "Briefly describe the current Windows desktop screen, active application, visible controls, errors, or dialogs relevant to goal: {clean_goal}"
                                ),
                                images: vec![shot_url.clone()],
                            }],
                            0.1,
                            Some(&cancelled),
                            None,
                        )
                        .await;
                    if vis_resp.ok {
                        last_visual_summary = vis_resp.content;
                        last_frame_b64 = Some(shot_url);
                    } else if vis_resp.cancelled {
                        finalize(&mut rec, "cancelled", "Stopped", vis_resp.error, None);
                        break;
                    } else {
                        last_visual_summary = format!("Vision unavailable: {}", vis_resp.error.unwrap_or_default());
                    }
                }
            }

            // REASON NEXT ACTION (`qwen3.5:2b`)
            if let Some(j) = jarvis {
                let _ = j.set_state(JarvisState::Thinking, Some(Some("Deciding next step…".to_string())), None, app.as_ref());
            }
            let elements_brief: Vec<Value> = obs
                .elements
                .iter()
                .take(40)
                .map(|e| {
                    json!({
                        "element_id": e.element_id,
                        "type": e.element_type,
                        "name": e.name,
                        "source": e.source,
                        "bounds": e.bounds,
                    })
                })
                .collect();
            let recent_actions: Vec<String> = rec
                .actions
                .iter()
                .rev()
                .take(6)
                .map(|a| format!("{} -> {} ({})", a.action_type, a.result, a.verification_state))
                .collect();
            let sys_prompt = concat!(
                "You are ALPHA VISION autonomous controller. Respond with ONLY ONE raw JSON object describing the next action. ",
                "Allowed types: ",
                "{\"type\":\"click_element\",\"element_id\":\"...\",\"double\":false,\"button\":\"left\"}, ",
                "{\"type\":\"click_coords\",\"x\":100,\"y\":100,\"double\":false,\"button\":\"left\"}, ",
                "{\"type\":\"drag\",\"from_x\":0,\"from_y\":0,\"to_x\":10,\"to_y\":10}, ",
                "{\"type\":\"scroll\",\"dx\":0,\"dy\":-120}, ",
                "{\"type\":\"type_text\",\"text\":\"...\"}, ",
                "{\"type\":\"key_combo\",\"keys\":[\"ctrl\",\"l\"]}, ",
                "{\"type\":\"focus_window\",\"title_contains\":\"...\"}, ",
                "{\"type\":\"launch_app\",\"program\":\"notepad.exe\",\"args\":[]}, ",
                "{\"type\":\"wait\",\"ms\":500}, ",
                "{\"type\":\"ask_approval\",\"summary\":\"...\",\"reason\":\"...\"}, ",
                "{\"type\":\"finish\",\"summary\":\"...\"}, ",
                "{\"type\":\"fail\",\"reason\":\"...\"}. ",
                "Prefer element_id from elements[] over click_coords. Use finish once goal is verified complete."
            );
            let user_prompt = json!({
                "goal": clean_goal,
                "plan": rec.plan_steps,
                "active_window": rec.active_window,
                "visual_summary": last_visual_summary,
                "ocr_preview": obs.ocr_text_preview.chars().take(500).collect::<String>(),
                "elements": elements_brief,
                "recent_actions": recent_actions,
                "dry_run": dry_run,
            })
            .to_string();

            let act_resp = ollama
                .chat(
                    ModelRole::Reasoning,
                    None,
                    vec![
                        OllamaChatMessage { role: "system".to_string(), content: sys_prompt.to_string(), images: Vec::new() },
                        OllamaChatMessage { role: "user".to_string(), content: user_prompt, images: Vec::new() },
                    ],
                    0.1,
                    Some(&cancelled),
                    None,
                )
                .await;

            if !act_resp.ok {
                let status = if act_resp.cancelled { "cancelled" } else { "failed" };
                finalize(&mut rec, status, "Reasoning failed", act_resp.error, None);
                break;
            }

            let planned = match parse_planned_action_json(&act_resp.content) {
                Ok(a) => a,
                Err(e) => {
                    step_retries += 1;
                    rec.failed_steps.push(e.clone());
                    if step_retries > limits.max_retries {
                        finalize(&mut rec, "failed", "Invalid action format", Some(e), None);
                        break;
                    }
                    continue;
                }
            };

            // Loop guard: prevent infinite identical actions.
            let sig = action_signature(&planned);
            if recent_sigs.len() >= MAX_IDENTICAL_ACTIONS {
                recent_sigs.pop_front();
            }
            recent_sigs.push_back(sig.clone());
            if recent_sigs.len() == MAX_IDENTICAL_ACTIONS && recent_sigs.iter().all(|s| s == &sig) {
                finalize(
                    &mut rec,
                    "failed",
                    "Repeated action loop detected",
                    Some("Halted because the model proposed the exact same action 3 times in a row without progress.".to_string()),
                    None,
                );
                break;
            }

            match &planned {
                PlannedAction::Finish { summary } => {
                    finalize(&mut rec, "completed", "Done", None, Some(summary.clone()));
                    if let Some(j) = jarvis {
                        let _ = j.set_state(JarvisState::Completed, Some(Some(summary.chars().take(80).collect())), None, app.as_ref());
                    }
                    break;
                }
                PlannedAction::Fail { reason } => {
                    finalize(&mut rec, "failed", "Task stopped", Some(reason.clone()), None);
                    if let Some(j) = jarvis {
                        let _ = j.set_state(JarvisState::Error, Some(Some("Failed".to_string())), Some(Some(reason.clone())), app.as_ref());
                    }
                    break;
                }
                _ => {}
            }

            // SAFETY GATE
            let action_id = format!("act-{}", Uuid::new_v4().simple());
            let mut risk_str = "low".to_string();
            let mut approval_token = None;
            if let Some((risk, reason)) = needs_human_approval(&planned, rec.active_window.as_deref()) {
                risk_str = format!("{risk:?}").to_lowercase();
                let approval_id = format!("apr-{}", Uuid::new_v4().simple());
                let pending = PendingStepApproval {
                    approval_id: approval_id.clone(),
                    execution_id: execution_id.clone(),
                    action_id: action_id.clone(),
                    summary: format!("Approve {:?} action", std::mem::discriminant(&planned)),
                    reason: reason.clone(),
                    risk_level: risk_str.clone(),
                    action: serde_json::to_value(&planned).unwrap_or(Value::Null),
                    created_at_ms: chrono::Utc::now().timestamp_millis(),
                };
                rec.status = "waiting_approval".to_string();
                rec.current_activity = "Waiting for your approval".to_string();
                rec.pending_approval = Some(pending.clone());
                save_task_record(&self.alpha_home, &rec);
                if let Some(j) = jarvis {
                    let _ = j.set_state(
                        JarvisState::WaitingForApproval,
                        Some(Some(reason.clone())),
                        None,
                        app.as_ref(),
                    );
                }
                let (tx, rx) = tokio::sync::oneshot::channel();
                if let Ok(mut w) = ctrl.approval_waiter.lock() {
                    w.insert(approval_id.clone(), tx);
                }
                Self::emit_event(
                    app.as_ref(),
                    &ComputerUseEvent {
                        execution_id: execution_id.clone(),
                        conversation_id: conversation_id.clone(),
                        kind: "approval_required".to_string(),
                        activity: rec.current_activity.clone(),
                        status: "waiting_approval".to_string(),
                        iteration: rec.iterations,
                        tool_calls: rec.tool_calls,
                        active_window: rec.active_window.clone(),
                        action: None,
                        pending_approval: Some(pending),
                        message: Some(reason),
                        timestamp_ms: chrono::Utc::now().timestamp_millis(),
                    },
                );
                let approved = rx.await.unwrap_or(false);
                rec.pending_approval = None;
                rec.status = "running".to_string();
                if !approved {
                    finalize(
                        &mut rec,
                        "cancelled",
                        "Action denied by user",
                        Some("User denied approval for high-risk desktop action.".to_string()),
                        None,
                    );
                    break;
                }
                approval_token = PhysicalConfirmationGate::mint_physical_approval(1, true).ok();
                if matches!(planned, PlannedAction::AskApproval { .. }) {
                    rec.completed_steps.push("User granted approval".to_string());
                    continue;
                }
            }

            // EXECUTE (or Dry-Run simulate safely without touching Windows input!)
            rec.tool_calls += 1;
            let before_png = obs.screenshot_data_url.clone().unwrap_or_default();
            let before_bytes = before_png.as_bytes();
            let mut target_json = Value::Null;
            let exec_result: Result<String, String> = if dry_run {
                Ok("dry_run: validated without sending OS input".to_string())
            } else {
                if let Some(j) = jarvis {
                    let _ = j.set_state(JarvisState::Executing, Some(Some("Executing action…".to_string())), None, app.as_ref());
                }
                let ctx = ActionExecutionContext {
                    agent_id: execution_id.clone(),
                    reference_frame_id: obs.frame_id,
                    expected_window_id: obs.active_window.as_ref().map(|w| w.id),
                    expected_window_rect: obs.active_window.as_ref().map(|w| w.rect),
                    explicit_destructive: approval_token.is_some(),
                };
                match &planned {
                    PlannedAction::Observe => Ok("re-observed desktop".to_string()),
                    PlannedAction::Wait { ms } => {
                        tokio::time::sleep(Duration::from_millis((*ms).min(10_000))).await;
                        Ok(format!("waited {}ms", (*ms).min(10_000)))
                    }
                    PlannedAction::LaunchApp { program, args } => {
                        target_json = json!({ "program": program, "args": args });
                        let mut cmd = Command::new(program);
                        cmd.args(args);
                        match cmd.spawn() {
                            Ok(child) => {
                                tokio::time::sleep(Duration::from_millis(900)).await;
                                Ok(format!("launched {program} (pid {})", child.id()))
                            }
                            Err(e) => Err(format!("Failed launching '{program}': {e}")),
                        }
                    }
                    PlannedAction::ClickElement { element_id, double, button } => {
                        target_json = json!({ "element_id": element_id });
                        match resolve_element_center(&obs.elements, element_id) {
                            Ok((cx, cy, _)) => vision
                                .runtime
                                .act(
                                    DesktopAction::Click {
                                        x: cx,
                                        y: cy,
                                        button: parse_mouse_button(button),
                                        double: *double,
                                    },
                                    ctx,
                                    approval_token.as_ref(),
                                )
                                .map(|_| format!("clicked element '{element_id}' at ({cx},{cy})"))
                                .map_err(|e| e.to_string()),
                            Err(e) => Err(e),
                        }
                    }
                    PlannedAction::ClickCoords { x, y, double, button } => {
                        target_json = json!({ "x": x, "y": y });
                        if let Err(e) = validate_coords_in_bounds(*x, *y, obs.screen_width, obs.screen_height) {
                            Err(e)
                        } else {
                            vision
                                .runtime
                                .act(
                                    DesktopAction::Click {
                                        x: *x,
                                        y: *y,
                                        button: parse_mouse_button(button),
                                        double: *double,
                                    },
                                    ctx,
                                    approval_token.as_ref(),
                                )
                                .map(|_| format!("clicked ({x},{y})"))
                                .map_err(|e| e.to_string())
                        }
                    }
                    PlannedAction::Drag { from_x, from_y, to_x, to_y } => {
                        target_json = json!({ "from": [from_x, from_y], "to": [to_x, to_y] });
                        vision
                            .runtime
                            .act(
                                DesktopAction::Drag {
                                    from_x: *from_x,
                                    from_y: *from_y,
                                    to_x: *to_x,
                                    to_y: *to_y,
                                    button: MouseButton::Left,
                                },
                                ctx,
                                approval_token.as_ref(),
                            )
                            .map(|_| format!("dragged ({from_x},{from_y}) -> ({to_x},{to_y})"))
                            .map_err(|e| e.to_string())
                    }
                    PlannedAction::Scroll { dx, dy } => {
                        vision
                            .runtime
                            .act(DesktopAction::Scroll { dx: *dx, dy: *dy }, ctx, approval_token.as_ref())
                            .map(|_| format!("scrolled ({dx},{dy})"))
                            .map_err(|e| e.to_string())
                    }
                    PlannedAction::TypeText { text } => {
                        vision
                            .runtime
                            .act(DesktopAction::TypeText { text: text.clone() }, ctx, approval_token.as_ref())
                            .map(|_| format!("typed {} char(s)", text.chars().count()))
                            .map_err(|e| e.to_string())
                    }
                    PlannedAction::KeyCombo { keys } => {
                        vision
                            .runtime
                            .act(DesktopAction::KeyCombo { keys: keys.clone() }, ctx, approval_token.as_ref())
                            .map(|_| format!("sent combo {}", keys.join("+")))
                            .map_err(|e| e.to_string())
                    }
                    PlannedAction::FocusWindow { title_contains } => {
                        target_json = json!({ "title_contains": title_contains });
                        vision
                            .runtime
                            .act(
                                DesktopAction::SwitchApp { title_contains: title_contains.clone() },
                                ctx,
                                approval_token.as_ref(),
                            )
                            .map(|_| format!("focused window matching '{title_contains}'"))
                            .map_err(|e| e.to_string())
                    }
                    PlannedAction::AskApproval { .. }
                    | PlannedAction::Finish { .. }
                    | PlannedAction::Fail { .. } => Ok("noop".to_string()),
                }
            };

            // VERIFY (post-action screenshot diff)
            let mut diff_ratio = None;
            let verif_state = if dry_run {
                "dry_run".to_string()
            } else {
                if let Some(j) = jarvis {
                    let _ = j.set_state(JarvisState::Verifying, Some(Some("Checking result…".to_string())), None, app.as_ref());
                }
                tokio::time::sleep(Duration::from_millis(350)).await;
                let after = {
                    let _guard = app.as_ref().map(|a| TempMainCaptureGuard::enter(a, vision));
                    vision_bridge::capture_gated_impl(vision, Some("primary"), true).ok()
                };
                if let Some(af) = after {
                    let after_bytes = af.data_url.unwrap_or_default().into_bytes();
                    let d = compute_frame_diff_ratio(before_bytes, &after_bytes);
                    diff_ratio = Some(d);
                    if exec_result.is_ok() {
                        if d > 0.005 || af.active_window_title != rec.active_window {
                            "verified_changed".to_string()
                        } else {
                            "unchanged".to_string()
                        }
                    } else {
                        "action_failed".to_string()
                    }
                } else {
                    "unverified".to_string()
                }
            };

            let (res_str, ok_flag) = match exec_result {
                Ok(s) => {
                    step_retries = 0;
                    rec.completed_steps.push(s.clone());
                    (s, true)
                }
                Err(e) => {
                    step_retries += 1;
                    rec.failed_steps.push(e.clone());
                    (e, false)
                }
            };
            let act_rec = ActionExecutionRecord {
                execution_id: execution_id.clone(),
                action_id,
                action_type: serde_json::to_value(&planned)
                    .ok()
                    .and_then(|v| v.get("type").and_then(|t| t.as_str()).map(String::from))
                    .unwrap_or_else(|| "action".to_string()),
                target: target_json,
                parameters: serde_json::to_value(&planned).unwrap_or(Value::Null),
                timestamp_ms: chrono::Utc::now().timestamp_millis(),
                timeout_ms: 10_000,
                result: res_str.clone(),
                verification_state: verif_state,
                frame_diff_ratio: diff_ratio,
                model_used: Some(ocfg.reasoning_model.clone()),
                risk_level: risk_str,
            };
            rec.actions.push(act_rec.clone());
            save_task_record(&self.alpha_home, &rec);
            Self::emit_event(
                app.as_ref(),
                &ComputerUseEvent {
                    execution_id: execution_id.clone(),
                    conversation_id: conversation_id.clone(),
                    kind: "action".to_string(),
                    activity: res_str,
                    status: "running".to_string(),
                    iteration: rec.iterations,
                    tool_calls: rec.tool_calls,
                    active_window: rec.active_window.clone(),
                    action: Some(act_rec),
                    pending_approval: None,
                    message: None,
                    timestamp_ms: chrono::Utc::now().timestamp_millis(),
                },
            );

            if !ok_flag && step_retries > limits.max_retries {
                finalize(
                    &mut rec,
                    "failed",
                    "Action retries exhausted",
                    Some("Action failed repeatedly; halted safely.".to_string()),
                    None,
                );
                break;
            }
        }

        if rec.status == "running" {
            let limit_msg = format!(
                "Reached backend limit (iterations {}/{}, tool calls {}/{}).",
                rec.iterations, limits.max_iterations, rec.tool_calls, limits.max_tool_calls
            );
            finalize(&mut rec, "failed", "Execution limit reached", Some(limit_msg), None);
        }

        vision.runtime.release_lease(&execution_id);
        if let Ok(mut g) = self.active.lock() {
            *g = None;
        }
        Ok(rec)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpha_vision::perception::DetectedUiElement;
    use alpha_vision::platform::Rect;

    #[test]
    fn unified_element_grounding_and_coord_bounds_validation() {
        let elements = vec![UnifiedElement {
            element_id: "btn-ok".to_string(),
            element_type: "button".to_string(),
            name: "OK".to_string(),
            text: "OK".to_string(),
            bounds: ElementBounds { x: 100, y: 200, width: 80, height: 32 },
            confidence: 0.95,
            source: "uia".to_string(),
            enabled: true,
            visible: true,
        }];
        let (cx, cy, el) = resolve_element_center(&elements, "btn-ok").unwrap();
        assert_eq!((cx, cy), (140, 216));
        assert_eq!(el.source, "uia");
        assert!(resolve_element_center(&elements, "missing").is_err());

        assert!(validate_coords_in_bounds(100, 100, 1920, 1080).is_ok());
        assert!(validate_coords_in_bounds(-5, 10, 1920, 1080).is_err());
        assert!(validate_coords_in_bounds(2000, 100, 1920, 1080).is_err());
        assert!(validate_coords_in_bounds(10, 10, 0, 0).is_err());
    }

    #[test]
    fn parses_planned_action_json_and_classifies_safety_risks() {
        let act = parse_planned_action_json("Here is my choice:\n{\"type\":\"launch_app\",\"program\":\"notepad.exe\"}").unwrap();
        assert!(matches!(act, PlannedAction::LaunchApp { .. }));
        assert!(needs_human_approval(&act, Some("Desktop")).is_none());

        let risky = PlannedAction::LaunchApp {
            program: "winget".to_string(),
            args: vec!["install".to_string()],
        };
        assert!(needs_human_approval(&risky, Some("Terminal")).is_some());

        let destructive_type = PlannedAction::TypeText { text: "rm -rf /important".to_string() };
        assert!(needs_human_approval(&destructive_type, Some("PowerShell")).is_some());

        let password_win = PlannedAction::Scroll { dx: 0, dy: -120 };
        assert!(needs_human_approval(&password_win, Some("1Password Vault")).is_some());

        let send_btn = PlannedAction::ClickElement {
            element_id: "send email".to_string(),
            double: false,
            button: "left".to_string(),
        };
        assert!(needs_human_approval(&send_btn, Some("Mail")).is_some());
    }

    #[test]
    fn converts_detected_elements_to_unified_schema_and_discovers_real_apps() {
        let obs = DesktopObservation {
            frame_id: Some(7),
            timestamp_ms: 123,
            window: None,
            monitors: Vec::new(),
            scale_factor: 1.0,
            ocr: alpha_vision::perception::OcrResult::unavailable("none", "n/a"),
            accessibility: alpha_vision::perception::AccessibilitySnapshot::unavailable("none", "n/a"),
            ui_elements: vec![DetectedUiElement {
                id: "el-1".to_string(),
                kind: UiElementKind::Button,
                label: "Save".to_string(),
                source: "windows-uia-powershell".to_string(),
                bbox: Rect { x: 10, y: 20, width: 60, height: 24 },
                confidence: 0.9,
                interactable: true,
                value: None,
            }],
            summary: "test".to_string(),
        };
        let unified = observation_to_unified_elements(&obs);
        assert_eq!(unified.len(), 1);
        assert_eq!(unified[0].element_id, "el-1");
        assert_eq!(unified[0].element_type, "button");
        assert_eq!(unified[0].source, "uia");

        let apps = discover_installed_apps();
        assert!(apps.iter().any(|a| a.id == "notepad"));
        #[cfg(windows)]
        assert!(apps.iter().find(|a| a.id == "notepad").unwrap().installed);
    }

    #[test]
    fn history_persists_without_losing_previous_tasks() {
        let dir = std::env::temp_dir().join(format!("alpha-cu-hist-{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let rec = ComputerUseTaskRecord {
            execution_id: "cu-1".to_string(),
            conversation_id: "conv-1".to_string(),
            goal: "Open Notepad".to_string(),
            status: "completed".to_string(),
            current_activity: "Done".to_string(),
            plan_steps: vec!["1. Launch Notepad".to_string()],
            completed_steps: vec!["launched notepad.exe".to_string()],
            failed_steps: Vec::new(),
            iterations: 2,
            tool_calls: 1,
            vision_model: "qwen3-vl:2b".to_string(),
            reasoning_model: "qwen3.5:2b".to_string(),
            active_window: Some("Notepad".to_string()),
            actions: Vec::new(),
            pending_approval: None,
            final_summary: Some("Done".to_string()),
            error: None,
            started_at_ms: 10,
            completed_at_ms: Some(20),
        };
        save_task_record(&dir, &rec);
        let loaded = load_history(&dir);
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].goal, "Open Notepad");
        let _ = fs::remove_dir_all(&dir);
    }
}
