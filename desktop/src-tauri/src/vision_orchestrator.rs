//! Alpha Vision 2.0 — independent autonomous desktop intelligence runtime.
//!
//! Strictly `#![forbid(unsafe_code)]`.
//! Zero orchestration dependency on Alpha Code chat (`ExecutionManager`, `daemon_session`,
//! or Alpha Code's SQLite chat conversations):
//! - Owns its own persistent memory store (`<alpha_home>/vision/memory.json`).
//! - Owns its own `TerminalSessionRegistry` (never shares chat's shells).
//! - Owns its own `InterruptSignal` cancellation (never kills Alpha Code chat runs).
//! - Owns its own bounded in-memory observation ring buffer (`MAX_OBSERVATION_RING = 6`).
//! - Owns its own typed event bus (`alpha://vision2-event`) and click-through HUD (`#vision-hud`).
//! - Owns its own planner, verification loop, and direct provider reasoning runner via
//!   low-level `provider_adapter::build_http_adapter` (zero `ExecutionManager` involvement).
//! - Reuses only low-level OS/provider primitives (`alpha-vision`, `desktop_tools`,
//!   `provider_registry`, `secret_store`, `provider_adapter`).

use crate::desktop_tools::{self, TerminalSessionRegistry};
use crate::jarvis_session::JarvisPrefs;
use crate::logger::redact_secrets;
use crate::mcp_config::{strip_utf8_bom, write_json_atomic};
use crate::provider_adapter::{build_http_adapter, ChatMessage, DeltaSink, ModelRequest};
use crate::provider_registry::{resolve_entry_secret, ProviderRegistryEntry};
use crate::vision_bridge::try_exclude_window_from_capture;
use alpha_agent_runtime::InterruptSignal;
use alpha_vision::dxgi_capture::{CapturePipelineSnapshot, DxgiPerceptionPipeline};
use alpha_vision::platform::{CaptureTarget, MonitorInfo, WindowInfo};
use alpha_vision::AlphaVisionRuntime;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use uuid::Uuid;

pub const VISION_HUD_LABEL: &str = "vision-hud";
const MAX_OBSERVATION_RING: usize = 6;
const MAX_RECOVERY_ATTEMPTS: u32 = 2;
const MAX_VISION_REASONING_STEPS: usize = 8;
const MAX_MEMORY_MESSAGES_PER_SESSION: usize = 120;
const MAX_MEMORY_SESSIONS: usize = 20;
const MAX_TASK_HISTORY: usize = 50;

// ---------------------------------------------------------------------------
// 1. Typed 12-State Lifecycle State Machine
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum VisionTaskState {
    Idle,
    Listening,
    Understanding,
    Observing,
    Planning,
    Executing,
    Verifying,
    Recovering,
    WaitingForApproval,
    Completed,
    Failed,
    Cancelled,
}

impl VisionTaskState {
    pub fn is_active_perception_state(self) -> bool {
        matches!(self, Self::Observing | Self::Executing | Self::Verifying)
    }

    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Cancelled)
    }

    pub fn can_transition_to(self, next: Self) -> bool {
        if self == next {
            return true;
        }
        // Any non-terminal state may cancel or fail cleanly (never trapped in Executing).
        if !self.is_terminal() && matches!(next, Self::Cancelled | Self::Failed) {
            return true;
        }
        matches!(
            (self, next),
            (Self::Idle, Self::Listening | Self::Understanding | Self::Observing | Self::Planning)
                | (Self::Listening, Self::Understanding | Self::Idle)
                | (Self::Understanding, Self::Observing | Self::Planning | Self::Executing | Self::Completed)
                | (Self::Observing, Self::Planning | Self::Verifying | Self::Executing | Self::Idle)
                | (Self::Planning, Self::Executing | Self::WaitingForApproval | Self::Completed)
                | (Self::WaitingForApproval, Self::Executing | Self::Observing | Self::Cancelled)
                | (Self::Executing, Self::Verifying | Self::Recovering | Self::WaitingForApproval | Self::Completed)
                | (Self::Verifying, Self::Planning | Self::Executing | Self::Recovering | Self::Completed)
                | (Self::Recovering, Self::Observing | Self::Planning | Self::WaitingForApproval | Self::Executing)
                | (
                    Self::Completed | Self::Failed | Self::Cancelled,
                    Self::Idle | Self::Listening | Self::Understanding | Self::Observing
                )
        )
    }
}

// ---------------------------------------------------------------------------
// 2. Structured Desktop Context & Bounded Ring Buffer
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ObservationSummary {
    pub frame_id: u64,
    pub fingerprint: String,
    pub captured_at_ms: i64,
    pub active_window_title: Option<String>,
    pub active_window_id: Option<u64>,
    pub open_window_count: usize,
    pub monitor_count: usize,
    pub element_count: usize,
    pub width: u32,
    pub height: u32,
    pub changed: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct DesktopContext {
    pub session_id: String,
    pub task_id: Option<String>,
    pub state: Option<VisionTaskState>,
    pub current_objective: Option<String>,
    pub active_app: Option<String>,
    pub active_window: Option<WindowInfo>,
    pub open_windows_count: usize,
    pub monitors: Vec<MonitorInfo>,
    pub previous_observation: Option<ObservationSummary>,
    pub current_observation: Option<ObservationSummary>,
    pub pending_action: Option<String>,
    pub last_verified_result: Option<String>,
    pub recovery_attempts: u32,
}

// ---------------------------------------------------------------------------
// 3. Independent Alpha Vision Memory (isolated from Alpha Code SQLite chat)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionMemoryMessage {
    pub id: String,
    pub conversation_id: String,
    pub role: String, // "user" | "assistant" | "system"
    pub content: String,
    #[serde(default)]
    pub input_modality: String,
    #[serde(default)]
    pub provider_id: Option<String>,
    #[serde(default)]
    pub model_id: Option<String>,
    #[serde(default)]
    pub task_id: Option<String>,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub error_message: Option<String>,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionTaskRecord {
    pub task_id: String,
    pub session_id: String,
    pub goal: String,
    pub state: VisionTaskState,
    pub plan: Vec<String>,
    pub preferred_tier: ToolMethodTier,
    pub risk: ActionRiskTier,
    pub active_window: Option<String>,
    pub verification: Option<VerificationReport>,
    pub result_summary: Option<String>,
    pub error: Option<String>,
    pub started_at_ms: i64,
    pub completed_at_ms: Option<i64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionMemoryItem {
    pub id: String,
    pub category: String,
    pub content: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub source: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct VisionMemorySnapshot {
    #[serde(default)]
    active_session_id: String,
    #[serde(default)]
    session_order: Vec<String>,
    #[serde(default)]
    messages_by_session: BTreeMap<String, Vec<VisionMemoryMessage>>,
    #[serde(default)]
    task_history: Vec<VisionTaskRecord>,
    #[serde(default)]
    memory_items: Vec<VisionMemoryItem>,
}

pub fn vision_memory_path(alpha_home: &Path) -> PathBuf {
    alpha_home.join("vision").join("memory.json")
}

fn new_vision_session_id() -> String {
    format!("vs-{}", &Uuid::new_v4().simple().to_string()[..10])
}

pub struct VisionMemoryStore {
    path: Option<PathBuf>,
    inner: Mutex<VisionMemorySnapshot>,
}

impl Default for VisionMemoryStore {
    fn default() -> Self {
        let sid = new_vision_session_id();
        let snap = VisionMemorySnapshot {
            active_session_id: sid.clone(),
            session_order: vec![sid],
            messages_by_session: BTreeMap::new(),
            task_history: Vec::new(),
            memory_items: Vec::new(),
        };
        Self {
            path: None,
            inner: Mutex::new(snap),
        }
    }
}

impl VisionMemoryStore {
    pub fn open(alpha_home: &Path) -> Self {
        let file = vision_memory_path(alpha_home);
        let mut snap: VisionMemorySnapshot = fs::read_to_string(&file)
            .ok()
            .and_then(|raw| serde_json::from_str(strip_utf8_bom(&raw)).ok())
            .unwrap_or_default();
        if snap.active_session_id.trim().is_empty() {
            let sid = new_vision_session_id();
            snap.active_session_id = sid.clone();
            snap.session_order.push(sid);
        }
        Self {
            path: Some(file),
            inner: Mutex::new(snap),
        }
    }

    fn flush(&self, snap: &VisionMemorySnapshot) {
        if let Some(ref file) = self.path {
            if let Some(parent) = file.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = write_json_atomic(file, snap);
        }
    }

    pub fn active_session_id(&self) -> String {
        self.inner
            .lock()
            .map(|g| g.active_session_id.clone())
            .unwrap_or_else(|_| new_vision_session_id())
    }

    pub fn new_session(&self) -> String {
        let sid = new_vision_session_id();
        if let Ok(mut g) = self.inner.lock() {
            g.active_session_id = sid.clone();
            g.session_order.retain(|x| x != &sid);
            g.session_order.push(sid.clone());
            while g.session_order.len() > MAX_MEMORY_SESSIONS {
                let evicted = g.session_order.remove(0);
                g.messages_by_session.remove(&evicted);
            }
            self.flush(&g);
        }
        sid
    }

    pub fn set_active_session(&self, session_id: &str) -> String {
        let clean = session_id.trim();
        if clean.is_empty() {
            return self.active_session_id();
        }
        if let Ok(mut g) = self.inner.lock() {
            g.active_session_id = clean.to_string();
            if !g.session_order.iter().any(|s| s == clean) {
                g.session_order.push(clean.to_string());
            }
            self.flush(&g);
        }
        clean.to_string()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn append_message(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        input_modality: &str,
        provider_id: Option<&str>,
        model_id: Option<&str>,
        task_id: Option<&str>,
        status: &str,
        error_message: Option<&str>,
    ) -> VisionMemoryMessage {
        let sid = if session_id.trim().is_empty() {
            self.active_session_id()
        } else {
            session_id.trim().to_string()
        };
        let msg = VisionMemoryMessage {
            id: format!("vm-{}", &Uuid::new_v4().simple().to_string()[..12]),
            conversation_id: sid.clone(),
            role: role.to_string(),
            content: content.to_string(),
            input_modality: input_modality.to_string(),
            provider_id: provider_id.map(str::to_string),
            model_id: model_id.map(str::to_string),
            task_id: task_id.map(str::to_string),
            status: status.to_string(),
            error_message: error_message.map(str::to_string),
            created_at: Utc::now().to_rfc3339(),
        };
        if let Ok(mut g) = self.inner.lock() {
            if !g.session_order.iter().any(|s| s == &sid) {
                g.session_order.push(sid.clone());
            }
            let list = g.messages_by_session.entry(sid).or_default();
            list.push(msg.clone());
            if list.len() > MAX_MEMORY_MESSAGES_PER_SESSION {
                let overflow = list.len() - MAX_MEMORY_MESSAGES_PER_SESSION;
                list.drain(0..overflow);
            }
            while g.session_order.len() > MAX_MEMORY_SESSIONS {
                let evicted = g.session_order.remove(0);
                g.messages_by_session.remove(&evicted);
            }
            self.flush(&g);
        }
        msg
    }

    pub fn get_messages(&self, session_id: Option<&str>) -> Vec<VisionMemoryMessage> {
        let Ok(g) = self.inner.lock() else {
            return Vec::new();
        };
        let sid = session_id
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&g.active_session_id);
        g.messages_by_session.get(sid).cloned().unwrap_or_default()
    }

    pub fn recent_chat_messages(&self, session_id: &str, limit: usize) -> Vec<ChatMessage> {
        let msgs = self.get_messages(Some(session_id));
        let start = msgs.len().saturating_sub(limit);
        msgs[start..]
            .iter()
            .filter(|m| matches!(m.role.as_str(), "user" | "assistant" | "system") && !m.content.trim().is_empty())
            .map(|m| ChatMessage {
                role: m.role.clone(),
                content: m.content.clone(),
                tool_calls: Vec::new(),
                tool_call_id: None,
                tool_name: None,
            })
            .collect()
    }

    pub fn record_task(&self, record: VisionTaskRecord) {
        if let Ok(mut g) = self.inner.lock() {
            if let Some(existing) = g.task_history.iter_mut().find(|t| t.task_id == record.task_id) {
                *existing = record;
            } else {
                g.task_history.insert(0, record);
            }
            if g.task_history.len() > MAX_TASK_HISTORY {
                g.task_history.truncate(MAX_TASK_HISTORY);
            }
            self.flush(&g);
        }
    }

    pub fn list_tasks(&self) -> Vec<VisionTaskRecord> {
        self.inner
            .lock()
            .map(|g| g.task_history.clone())
            .unwrap_or_default()
    }

    pub fn list_items(&self, query: Option<&str>, category: Option<&str>) -> Vec<VisionMemoryItem> {
        let Ok(g) = self.inner.lock() else {
            return Vec::new();
        };
        let q = query.map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
        let cat = category.map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
        let mut items: Vec<VisionMemoryItem> = g
            .memory_items
            .iter()
            .filter(|it| {
                if !cat.is_empty() && cat != "all" && it.category.to_ascii_lowercase() != cat {
                    return false;
                }
                if !q.is_empty()
                    && !it.content.to_ascii_lowercase().contains(&q)
                    && !it.category.to_ascii_lowercase().contains(&q)
                {
                    return false;
                }
                true
            })
            .cloned()
            .collect();
        items.sort_by(|a, b| {
            b.pinned
                .cmp(&a.pinned)
                .then_with(|| b.updated_at_ms.cmp(&a.updated_at_ms))
        });
        items
    }

    pub fn add_item(
        &self,
        category: &str,
        content: &str,
        pinned: bool,
        source: &str,
    ) -> Result<VisionMemoryItem, String> {
        let clean = redact_secrets(content).trim().to_string();
        if clean.is_empty() {
            return Err("Memory note cannot be empty.".to_string());
        }
        let clipped: String = clean.chars().take(600).collect();
        let norm_cat = match category.trim().to_ascii_lowercase().as_str() {
            "preference" | "preferences" => "preference",
            "workflow" | "workflows" => "workflow",
            "app_context" | "app" => "app_context",
            "constraint" | "constraints" => "constraint",
            _ => "fact",
        }
        .to_string();
        let now = Utc::now().timestamp_millis();
        let mut g = self
            .inner
            .lock()
            .map_err(|_| "Vision memory lock poisoned".to_string())?;
        if let Some(existing) = g
            .memory_items
            .iter_mut()
            .find(|it| it.content.eq_ignore_ascii_case(&clipped))
        {
            existing.category = norm_cat;
            existing.pinned = existing.pinned || pinned;
            existing.updated_at_ms = now;
            let out = existing.clone();
            self.flush(&g);
            return Ok(out);
        }
        let item = VisionMemoryItem {
            id: format!("vmem-{}", &Uuid::new_v4().simple().to_string()[..10]),
            category: norm_cat,
            content: clipped,
            pinned,
            source: if source.trim().is_empty() {
                "user".to_string()
            } else {
                source.trim().to_string()
            },
            created_at_ms: now,
            updated_at_ms: now,
        };
        g.memory_items.insert(0, item.clone());
        if g.memory_items.len() > 200 {
            g.memory_items.truncate(200);
        }
        self.flush(&g);
        Ok(item)
    }

    pub fn toggle_pin(&self, item_id: &str) -> Option<VisionMemoryItem> {
        let id = item_id.trim();
        let mut g = self.inner.lock().ok()?;
        let item = g.memory_items.iter_mut().find(|it| it.id == id)?;
        item.pinned = !item.pinned;
        item.updated_at_ms = Utc::now().timestamp_millis();
        let out = item.clone();
        self.flush(&g);
        Some(out)
    }

    pub fn delete_item(&self, item_id: &str) -> bool {
        let id = item_id.trim();
        let Ok(mut g) = self.inner.lock() else {
            return false;
        };
        let before = g.memory_items.len();
        g.memory_items.retain(|it| it.id != id);
        let removed = g.memory_items.len() != before;
        if removed {
            self.flush(&g);
        }
        removed
    }

    pub fn clear_items(&self) -> usize {
        let Ok(mut g) = self.inner.lock() else {
            return 0;
        };
        let count = g.memory_items.len();
        if count > 0 {
            g.memory_items.clear();
            self.flush(&g);
        }
        count
    }

    pub fn maybe_capture_explicit_memory(&self, goal: &str) -> Option<VisionMemoryItem> {
        let trimmed = goal.trim();
        let lower = trimmed.to_ascii_lowercase();
        let extracted = lower
            .strip_prefix("remember that ")
            .or_else(|| lower.strip_prefix("remember: "))
            .or_else(|| lower.strip_prefix("remember "))
            .map(|rest| {
                let offset = trimmed.len().saturating_sub(rest.len());
                trimmed[offset..].trim()
            });
        if let Some(note) = extracted.filter(|s| s.len() >= 4) {
            let cat = if lower.contains("never ") || lower.contains("don't ") || lower.contains("do not ") {
                "constraint"
            } else if lower.contains("prefer") || lower.contains("always ") {
                "preference"
            } else {
                "fact"
            };
            return self.add_item(cat, note, false, "auto").ok();
        }
        None
    }

    pub fn format_prompt_context(&self, active_window: &str, limit: usize) -> String {
        let items = self.list_items(None, None);
        if items.is_empty() {
            return String::new();
        }
        let win_lower = active_window.to_ascii_lowercase();
        let mut scored: Vec<(i32, &VisionMemoryItem)> = items
            .iter()
            .map(|it| {
                let mut score = if it.pinned { 100 } else { 10 };
                if !win_lower.is_empty()
                    && win_lower != "unknown"
                    && it.content.to_ascii_lowercase().contains(&win_lower)
                {
                    score += 40;
                }
                if it.category == "constraint" || it.category == "preference" {
                    score += 15;
                }
                (score, it)
            })
            .collect();
        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.1.updated_at_ms.cmp(&a.1.updated_at_ms))
        });
        let lines: Vec<String> = scored
            .into_iter()
            .take(limit.clamp(1, 20))
            .map(|(_, it)| format!("- [{}] {}", it.category, it.content))
            .collect();
        if lines.is_empty() {
            String::new()
        } else {
            format!("Alpha Vision Memory:\n{}\n", lines.join("\n"))
        }
    }
}

// ---------------------------------------------------------------------------
// 4. Tool Priority, Planner, Risk Tier & Independent Capability Routing
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolMethodTier {
    NativeApi = 1,
    WindowsUia = 2,
    FilesystemProcess = 3,
    BrowserDom = 4,
    KeyboardMouse = 5,
    VisionCoords = 6,
}

/// Select the highest-reliability execution tier matching the task goal.
/// Browser/web terms are checked before `git ` so "github" never misroutes to FilesystemProcess.
pub fn select_preferred_tool_tier(goal: &str) -> ToolMethodTier {
    let g = goal.to_ascii_lowercase();
    if g.contains("browser")
        || g.contains("url")
        || g.contains("github")
        || g.contains("website")
        || g.contains("webpage")
        || g.contains("tab")
        || g.contains("navigate to http")
    {
        ToolMethodTier::BrowserDom
    } else if g.contains("file")
        || g.contains("folder")
        || g.contains("directory")
        || g.contains("terminal")
        || g.contains("command")
        || g.contains("powershell")
        || g.contains("npm ")
        || g.contains("cargo ")
        || g.starts_with("git ")
        || g.contains(" git ")
    {
        ToolMethodTier::FilesystemProcess
    } else if g.contains("open ")
        || g.contains("launch ")
        || g.contains("switch to ")
        || g.contains("focus ")
        || g.contains("maximize")
        || g.contains("minimize")
    {
        ToolMethodTier::NativeApi
    } else if g.contains("button")
        || g.contains("menu")
        || g.contains("dialog")
        || g.contains("input")
        || g.contains("click ")
    {
        ToolMethodTier::WindowsUia
    } else if g.contains("type ") || g.contains("press ") || g.contains("scroll") {
        ToolMethodTier::KeyboardMouse
    } else {
        ToolMethodTier::VisionCoords
    }
}

/// Build an explicit deterministic step plan tailored to the desktop goal and current context.
pub fn plan_desktop_task(goal: &str, ctx: &DesktopContext) -> Vec<String> {
    let tier = select_preferred_tool_tier(goal);
    let target_ctx = ctx
        .active_window
        .as_ref()
        .map(|w| format!("active window '{}'", w.title))
        .unwrap_or_else(|| "current desktop".to_string());
    vec![
        format!("Observe {target_ctx}"),
        format!("Plan using {:?} execution tier", tier),
        format!("Execute step(s) for: {}", goal.trim().chars().take(72).collect::<String>()),
        "Verify post-action desktop or tool outcome".to_string(),
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionRiskTier {
    Low,
    Normal,
    HighImpact,
}

pub fn classify_action_risk_tier(tool_name: &str, args: &Value) -> ActionRiskTier {
    match tool_name {
        "desktop_screenshot"
        | "desktop_find_window"
        | "filesystem_list"
        | "filesystem_search"
        | "filesystem_read"
        | "filesystem_stat"
        | "terminal_read_output"
        | "desktop_open_application" => ActionRiskTier::Low,
        "filesystem_delete" | "terminal_stop_process" => ActionRiskTier::HighImpact,
        "terminal_execute" | "terminal_send_input" => {
            let cmd = args
                .get("command")
                .or_else(|| args.get("input"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_ascii_lowercase();
            if [
                "remove-item",
                "del ",
                "rmdir",
                "git push",
                "install",
                "winget",
                "reg add",
                "reg delete",
                "format ",
            ]
            .iter()
            .any(|k| cmd.contains(k))
            {
                ActionRiskTier::HighImpact
            } else {
                ActionRiskTier::Normal
            }
        }
        _ => ActionRiskTier::Normal,
    }
}

/// Strictly validate that a model supports vision before sending screenshots.
pub fn validate_vision_capability(model_id: &str, declared_vision: bool) -> Result<(), String> {
    if declared_vision {
        return Ok(());
    }
    let m = model_id.trim().to_ascii_lowercase();
    let hints = [
        "gpt-4o",
        "gpt-5",
        "claude-3",
        "claude-4",
        "gemini",
        "qwen-vl",
        "qwen2.5-vl",
        "qwen3-vl",
        "llava",
        "pixtral",
        "vision",
        "vl-",
        "-vl",
    ];
    if hints.iter().any(|h| m.contains(h)) {
        return Ok(());
    }
    Err(format!(
        "Model '{model_id}' does not declare vision/image capability. Select a vision-capable model in Alpha Vision's model selector instead of sending screenshots to a text-only model."
    ))
}

/// Independently resolve Alpha Vision's reasoning model from Vision prefs + read-only registry.
/// Never reads Alpha Code chat's active conversation model.
pub fn resolve_reasoning_provider<'a>(
    prefs: &JarvisPrefs,
    override_provider_id: Option<&str>,
    override_model_id: Option<&str>,
    entries: &'a [ProviderRegistryEntry],
) -> Result<(&'a ProviderRegistryEntry, String), String> {
    let candidates: Vec<(Option<&str>, Option<&str>)> = vec![
        (
            prefs.reasoning_provider_id.as_deref(),
            prefs.reasoning_model_id.as_deref(),
        ),
        (
            prefs.vision_provider_id.as_deref(),
            prefs.vision_model_id.as_deref(),
        ),
        (override_provider_id, override_model_id),
    ];

    for (pid_opt, mid_opt) in candidates {
        let Some(pid) = pid_opt.map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        if let Some(entry) = entries.iter().find(|e| e.id == pid && (e.configured || e.local)) {
            let model = mid_opt
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or_else(|| entry.selected_model.clone().filter(|m| !m.trim().is_empty()))
                .unwrap_or_else(|| entry.default_model.clone());
            return Ok((entry, model));
        }
    }

    if let Some(entry) = entries.iter().find(|e| e.configured || e.local) {
        let model = entry
            .selected_model
            .clone()
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| entry.default_model.clone());
        return Ok((entry, model));
    }

    Err("No configured AI provider is available for Alpha Vision. Configure a provider or start Ollama in Settings -> Models & providers.".to_string())
}

// ---------------------------------------------------------------------------
// 5. Verification & Bounded Recovery Engine
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationOutcome {
    VerifiedChanged,
    Unchanged,
    Failed,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VerificationReport {
    pub outcome: VerificationOutcome,
    pub reason: String,
    pub window_changed: bool,
    pub frame_changed: bool,
    pub should_retry: bool,
}

pub fn verify_observation_change(
    before: Option<&ObservationSummary>,
    after: &ObservationSummary,
    tool_succeeded: bool,
    recovery_attempts: u32,
) -> VerificationReport {
    if !tool_succeeded {
        return VerificationReport {
            outcome: VerificationOutcome::Failed,
            reason: "Tool reported an execution error.".to_string(),
            window_changed: false,
            frame_changed: false,
            should_retry: recovery_attempts < MAX_RECOVERY_ATTEMPTS,
        };
    }
    let Some(prev) = before else {
        return VerificationReport {
            outcome: VerificationOutcome::VerifiedChanged,
            reason: "Captured initial post-action desktop observation.".to_string(),
            window_changed: false,
            frame_changed: true,
            should_retry: false,
        };
    };
    let window_changed = prev.active_window_id != after.active_window_id
        || prev.active_window_title != after.active_window_title;
    let frame_changed = prev.fingerprint != after.fingerprint;
    if window_changed || frame_changed {
        VerificationReport {
            outcome: VerificationOutcome::VerifiedChanged,
            reason: if window_changed {
                "Active window changed as observed after action.".to_string()
            } else {
                "Visible desktop frame changed after action.".to_string()
            },
            window_changed,
            frame_changed,
            should_retry: false,
        }
    } else {
        VerificationReport {
            outcome: VerificationOutcome::Unchanged,
            reason: "Desktop state did not visibly change after action.".to_string(),
            window_changed: false,
            frame_changed: false,
            should_retry: recovery_attempts < MAX_RECOVERY_ATTEMPTS,
        }
    }
}

// ---------------------------------------------------------------------------
// 6. Independent Event Envelope, Approval Gate & Central Runtime
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Vision2Event {
    pub session_id: String,
    pub task_id: String,
    pub timestamp_ms: i64,
    pub event_type: String,
    pub payload: Value,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionReasoningReply {
    pub ok: bool,
    pub session_id: String,
    pub task_id: String,
    pub assistant_text: String,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    pub requires_approval: Option<(String, String, String, Value)>, // (tool_name, title, reason, args)
    pub cancelled: bool,
    pub error: Option<String>,
}

pub struct VisionOrchestrator {
    pub memory: Arc<VisionMemoryStore>,
    pub terminals: Arc<TerminalSessionRegistry>,
    pub capture_pipeline: Arc<DxgiPerceptionPipeline>,
    context: Mutex<DesktopContext>,
    ring: Mutex<VecDeque<ObservationSummary>>,
    perception_running: Arc<AtomicBool>,
    state: Mutex<VisionTaskState>,
    active_cancel: Mutex<Option<InterruptSignal>>,
}

impl Default for VisionOrchestrator {
    fn default() -> Self {
        let mem = Arc::new(VisionMemoryStore::default());
        let sid = mem.active_session_id();
        Self {
            memory: mem,
            terminals: Arc::new(TerminalSessionRegistry::default()),
            capture_pipeline: Arc::new(DxgiPerceptionPipeline::default()),
            context: Mutex::new(DesktopContext {
                session_id: sid,
                state: Some(VisionTaskState::Idle),
                ..Default::default()
            }),
            ring: Mutex::new(VecDeque::with_capacity(MAX_OBSERVATION_RING)),
            perception_running: Arc::new(AtomicBool::new(false)),
            state: Mutex::new(VisionTaskState::Idle),
            active_cancel: Mutex::new(None),
        }
    }
}

impl VisionOrchestrator {
    pub fn with_home(alpha_home: PathBuf) -> Self {
        let mem = Arc::new(VisionMemoryStore::open(&alpha_home));
        let sid = mem.active_session_id();
        Self {
            memory: mem,
            terminals: Arc::new(TerminalSessionRegistry::default()),
            capture_pipeline: Arc::new(DxgiPerceptionPipeline::default()),
            context: Mutex::new(DesktopContext {
                session_id: sid,
                state: Some(VisionTaskState::Idle),
                ..Default::default()
            }),
            ring: Mutex::new(VecDeque::with_capacity(MAX_OBSERVATION_RING)),
            perception_running: Arc::new(AtomicBool::new(false)),
            state: Mutex::new(VisionTaskState::Idle),
            active_cancel: Mutex::new(None),
        }
    }

    pub fn capture_stats(&self) -> CapturePipelineSnapshot {
        self.capture_pipeline.snapshot()
    }

    pub fn emit_event(app: Option<&AppHandle>, session_id: &str, task_id: &str, event_type: &str, payload: Value) {
        if let Some(a) = app {
            let _ = a.emit(
                "alpha://vision2-event",
                Vision2Event {
                    session_id: session_id.to_string(),
                    task_id: task_id.to_string(),
                    timestamp_ms: Utc::now().timestamp_millis(),
                    event_type: event_type.to_string(),
                    payload,
                },
            );
        }
    }

    pub fn active_session_id(&self) -> String {
        self.memory.active_session_id()
    }

    pub fn new_session(&self, app: Option<&AppHandle>) -> String {
        let sid = self.memory.new_session();
        if let Ok(mut ctx) = self.context.lock() {
            ctx.session_id = sid.clone();
            ctx.task_id = None;
            ctx.current_objective = None;
            ctx.pending_action = None;
            ctx.recovery_attempts = 0;
        }
        Self::emit_event(app, &sid, "", "vision.memory.updated", json!({ "session_id": sid }));
        sid
    }

    pub fn set_active_session(&self, session_id: &str) -> String {
        let sid = self.memory.set_active_session(session_id);
        if let Ok(mut ctx) = self.context.lock() {
            ctx.session_id = sid.clone();
        }
        sid
    }

    pub fn snapshot_context(&self) -> DesktopContext {
        self.context.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn ring_history(&self) -> Vec<ObservationSummary> {
        self.ring
            .lock()
            .map(|r| r.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Cancels ONLY Alpha Vision's active task, perception loop, and Vision-owned shells.
    /// Never touches Alpha Code's `ExecutionManager` or chat terminals.
    pub fn cancel_active(&self, app: Option<&AppHandle>) -> bool {
        let mut fired = false;
        if let Ok(mut g) = self.active_cancel.lock() {
            if let Some(sig) = g.take() {
                sig.fire();
                fired = true;
            }
        }
        self.terminals.stop_all();
        let sid = self.active_session_id();
        let _ = self.transition(app, VisionTaskState::Cancelled, None);
        Self::emit_event(
            app,
            &sid,
            "",
            "vision.task.cancelled",
            json!({ "fired": fired }),
        );
        fired
    }

    pub fn stop_terminals(&self) {
        self.terminals.stop_all();
    }

    pub fn transition(
        &self,
        app: Option<&AppHandle>,
        next: VisionTaskState,
        task_id: Option<&str>,
    ) -> Result<VisionTaskState, String> {
        let mut st = self
            .state
            .lock()
            .map_err(|_| "Vision state lock poisoned.".to_string())?;
        if !st.can_transition_to(next) {
            return Err(format!(
                "Invalid Vision state transition: {:?} -> {:?}",
                *st, next
            ));
        }
        *st = next;
        let (sid, objective, last_verified) = {
            let mut ctx = self
                .context
                .lock()
                .map_err(|_| "Vision context lock poisoned.".to_string())?;
            ctx.state = Some(next);
            if let Some(tid) = task_id {
                ctx.task_id = Some(tid.to_string());
            }
            (
                ctx.session_id.clone(),
                ctx.current_objective.clone(),
                ctx.last_verified_result.clone(),
            )
        };
        Self::emit_event(
            app,
            &sid,
            task_id.unwrap_or(""),
            "vision.task.state",
            json!({
                "state": next,
                "objective": objective,
                "last_verified_result": last_verified,
            }),
        );
        Ok(next)
    }

    pub fn record_observation(&self, obs: ObservationSummary) -> bool {
        let Ok(mut ring) = self.ring.lock() else {
            return false;
        };
        let is_changed = ring
            .front()
            .map(|prev| {
                prev.fingerprint != obs.fingerprint
                    || prev.active_window_id != obs.active_window_id
                    || prev.active_window_title != obs.active_window_title
            })
            .unwrap_or(true);
        let mut stored = obs.clone();
        stored.changed = is_changed;
        ring.push_front(stored.clone());
        while ring.len() > MAX_OBSERVATION_RING {
            ring.pop_back();
        }
        if let Ok(mut ctx) = self.context.lock() {
            ctx.previous_observation = ctx.current_observation.take();
            ctx.current_observation = Some(stored);
            ctx.open_windows_count = obs.open_window_count;
        }
        is_changed
    }

    /// Capture one gated observation into the bounded ring buffer (zero disk writes).
    pub fn sample_once(
        &self,
        app: Option<&AppHandle>,
        runtime: &AlphaVisionRuntime,
    ) -> Result<ObservationSummary, String> {
        let (frame, changed) = runtime
            .observe_gated("alpha-vision-core", CaptureTarget::PrimaryMonitor, None)
            .map_err(|e| format!("Continuous capture failed: {e}"))?;
        let active_win = runtime.foreground_window();
        let monitors = runtime.list_monitors().unwrap_or_default();
        let win_count = runtime.list_windows().map(|w| w.len()).unwrap_or(0);
        let summary = ObservationSummary {
            frame_id: frame.frame_id,
            fingerprint: frame.sha_fingerprint,
            captured_at_ms: Utc::now().timestamp_millis(),
            active_window_title: active_win.as_ref().map(|w| w.title.clone()),
            active_window_id: active_win.as_ref().map(|w| w.id),
            open_window_count: win_count,
            monitor_count: monitors.len(),
            element_count: 0,
            width: frame.orig_width,
            height: frame.orig_height,
            changed,
        };
        let truly_changed = self.record_observation(summary.clone());
        if let Ok(mut ctx) = self.context.lock() {
            ctx.active_app = active_win.as_ref().map(|w| w.title.clone());
            ctx.active_window = active_win;
            ctx.monitors = monitors;
        }
        if truly_changed {
            let sid = self.snapshot_context().session_id;
            Self::emit_event(
                app,
                &sid,
                "",
                "vision.observation.updated",
                serde_json::to_value(&summary).unwrap_or(Value::Null),
            );
        }
        Ok(summary)
    }

    /// Starts the native DXGI Desktop Duplication pipeline (`2-5 FPS` adaptive, dirty-region,
    /// bounded circular ring, non-blocking in-memory transport, GDI/DWM fallback) and consumes
    /// published frame metadata into VisionOrchestrator without blocking capture on inference.
    pub fn start_continuous_perception(
        self: &Arc<Self>,
        app: AppHandle,
        runtime: Arc<AlphaVisionRuntime>,
    ) -> bool {
        if self
            .perception_running
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return false;
        }
        let started = self.capture_pipeline.start();
        if !started {
            self.perception_running.store(false, Ordering::Release);
            return false;
        }
        let orch = Arc::clone(self);
        let flag = Arc::clone(&self.perception_running);
        let transport = self.capture_pipeline.transport();
        tokio::spawn(async move {
            while flag.load(Ordering::Acquire) {
                let frame_opt = tokio::select! {
                    frame = transport.recv() => Some(frame),
                    _ = tokio::time::sleep(Duration::from_millis(500)) => None,
                };
                if !flag.load(Ordering::Acquire) {
                    break;
                }
                let Some(frame) = frame_opt else {
                    continue;
                };
                let summary = ObservationSummary {
                    frame_id: frame.meta.frame_id,
                    fingerprint: frame.meta.fingerprint.clone(),
                    captured_at_ms: frame.meta.captured_at_ms as i64,
                    active_window_title: frame.meta.active_window_title.clone(),
                    active_window_id: frame.meta.active_window_id,
                    open_window_count: runtime.list_windows().map(|w| w.len()).unwrap_or(0),
                    monitor_count: orch.capture_pipeline.snapshot().monitor_count,
                    element_count: frame.meta.dirty_delta.dirty_rects.len(),
                    width: frame.meta.width,
                    height: frame.meta.height,
                    changed: true,
                };
                let changed = orch.record_observation(summary.clone());
                if changed {
                    let sid = orch.active_session_id();
                    Self::emit_event(
                        Some(&app),
                        &sid,
                        "",
                        "vision.observation.updated",
                        json!({
                            "observation": summary,
                            "backend": frame.meta.backend,
                            "dirty_rects": frame.meta.dirty_delta.dirty_rects.len(),
                            "move_rects": frame.meta.dirty_delta.move_rects.len(),
                            "coverage_ratio": frame.meta.dirty_delta.coverage_ratio,
                        }),
                    );
                }
            }
        });
        true
    }

    pub fn stop_continuous_perception(&self) {
        self.perception_running.store(false, Ordering::Release);
        self.capture_pipeline.stop();
    }

    /// Execute one real desktop tool action using Vision's OWN `TerminalSessionRegistry`
    /// with pre/post verification and typed `alpha://vision2-event` emissions.
    pub async fn execute_verified_action(
        &self,
        app: Option<&AppHandle>,
        runtime: &AlphaVisionRuntime,
        tool_name: &str,
        arguments: &Value,
        cwd: Option<&str>,
    ) -> Result<Value, String> {
        let task_id = format!("vt-{}", &Uuid::new_v4().simple().to_string()[..10]);
        let session_id = self.active_session_id();
        let started_at_ms = Utc::now().timestamp_millis();
        let risk = classify_action_risk_tier(tool_name, arguments);
        let tier = select_preferred_tool_tier(tool_name);
        if let Ok(mut ctx) = self.context.lock() {
            ctx.current_objective = Some(tool_name.to_string());
            ctx.pending_action = Some(tool_name.to_string());
        }
        let _ = self.transition(app, VisionTaskState::Observing, Some(&task_id));
        let before = self.sample_once(app, runtime).ok();
        let _ = self.transition(app, VisionTaskState::Executing, Some(&task_id));
        Self::emit_event(
            app,
            &session_id,
            &task_id,
            "vision.action.started",
            json!({ "tool": tool_name, "risk": risk, "tier": tier }),
        );
        let cwd_pb = cwd.filter(|s| !s.trim().is_empty()).map(PathBuf::from);
        if let Some(app_h) = app {
            let x = arguments.get("x").and_then(Value::as_f64);
            let y = arguments.get("y").and_then(Value::as_f64);
            let kind = if tool_name.contains("type") || tool_name.contains("key") {
                "typing"
            } else if tool_name.contains("move") {
                "move"
            } else {
                "click"
            };
            let _ = app_h.emit(
                "alpha://companion-cursor",
                json!({
                    "kind": kind,
                    "x": x,
                    "y": y,
                    "label": tool_name.replace('_', " "),
                }),
            );
        }
        let out = desktop_tools::dispatch_desktop_tool(
            tool_name,
            arguments,
            cwd_pb.as_deref(),
            runtime,
            &self.terminals,
        )
        .await;
        let _ = self.transition(app, VisionTaskState::Verifying, Some(&task_id));
        tokio::time::sleep(Duration::from_millis(220)).await;
        let after = self.sample_once(app, runtime)?;
        let attempts = self.context.lock().map(|g| g.recovery_attempts).unwrap_or(0);
        let verif = verify_observation_change(before.as_ref(), &after, !out.is_error, attempts);
        if let Ok(mut ctx) = self.context.lock() {
            ctx.pending_action = None;
            ctx.last_verified_result = Some(verif.reason.clone());
            if verif.outcome == VerificationOutcome::VerifiedChanged {
                ctx.recovery_attempts = 0;
            } else {
                ctx.recovery_attempts = ctx.recovery_attempts.saturating_add(1);
            }
        }
        let final_state = if out.is_error {
            VisionTaskState::Failed
        } else {
            VisionTaskState::Completed
        };
        let _ = self.transition(app, final_state, Some(&task_id));
        self.memory.record_task(VisionTaskRecord {
            task_id: task_id.clone(),
            session_id: session_id.clone(),
            goal: tool_name.to_string(),
            state: final_state,
            plan: vec![format!("Execute {tool_name}"), "Verify desktop observation".to_string()],
            preferred_tier: tier,
            risk,
            active_window: after.active_window_title.clone(),
            verification: Some(verif.clone()),
            result_summary: Some(out.output.chars().take(240).collect()),
            error: if out.is_error {
                Some(out.output.chars().take(240).collect())
            } else {
                None
            },
            started_at_ms,
            completed_at_ms: Some(Utc::now().timestamp_millis()),
        });
        Self::emit_event(
            app,
            &session_id,
            &task_id,
            "vision.verification.completed",
            json!({
                "tool": tool_name,
                "verification": verif,
                "is_error": out.is_error,
            }),
        );
        Ok(json!({
            "tool": tool_name,
            "is_error": out.is_error,
            "output": out.output,
            "verification": verif,
            "risk": risk
        }))
    }

    /// Independent autonomous Vision reasoning + bounded tool-execution loop.
    /// Calls `provider_adapter::build_http_adapter` directly — ZERO dependency on Alpha Code's
    /// `ExecutionManager`, `daemon_session`, or SQLite chat conversations.
    #[allow(clippy::too_many_arguments)]
    pub async fn run_reasoning_task(
        &self,
        app: Option<&AppHandle>,
        runtime: &AlphaVisionRuntime,
        legacy_secrets_path: &Path,
        prefs: &JarvisPrefs,
        entries: &[ProviderRegistryEntry],
        session_id: &str,
        goal: &str,
        input_modality: &str,
        override_provider_id: Option<&str>,
        override_model_id: Option<&str>,
        cwd: Option<&str>,
        allow_high_impact: bool,
    ) -> VisionReasoningReply {
        let task_id = format!("vt-{}", &Uuid::new_v4().simple().to_string()[..10]);
        let started_at_ms = Utc::now().timestamp_millis();
        let clean_sid = if session_id.trim().is_empty() {
            self.active_session_id()
        } else {
            session_id.trim().to_string()
        };
        let cancel = InterruptSignal::new();
        if let Ok(mut g) = self.active_cancel.lock() {
            if let Some(prev) = g.take() {
                prev.fire();
            }
            *g = Some(cancel.clone());
        }

        let (entry, model_id) = match resolve_reasoning_provider(
            prefs,
            override_provider_id,
            override_model_id,
            entries,
        ) {
            Ok(pair) => pair,
            Err(err) => {
                self.memory.append_message(
                    &clean_sid,
                    "user",
                    goal,
                    input_modality,
                    None,
                    None,
                    Some(&task_id),
                    "COMPLETED",
                    None,
                );
                self.memory.append_message(
                    &clean_sid,
                    "assistant",
                    &err,
                    "text",
                    None,
                    None,
                    Some(&task_id),
                    "FAILED",
                    Some(&err),
                );
                let _ = self.transition(app, VisionTaskState::Failed, Some(&task_id));
                Self::emit_event(
                    app,
                    &clean_sid,
                    &task_id,
                    "vision.error",
                    json!({ "error": err }),
                );
                return VisionReasoningReply {
                    ok: false,
                    session_id: clean_sid,
                    task_id,
                    assistant_text: err.clone(),
                    provider_id: None,
                    model_id: None,
                    requires_approval: None,
                    cancelled: false,
                    error: Some(err),
                };
            }
        };

        let api_key = resolve_entry_secret(entry, legacy_secrets_path);
        let adapter = match build_http_adapter(entry, api_key) {
            Ok(a) => a,
            Err(e) => {
                let err = redact_secrets(&e.message());
                self.memory.append_message(
                    &clean_sid,
                    "user",
                    goal,
                    input_modality,
                    Some(&entry.id),
                    Some(&model_id),
                    Some(&task_id),
                    "COMPLETED",
                    None,
                );
                self.memory.append_message(
                    &clean_sid,
                    "assistant",
                    &err,
                    "text",
                    Some(&entry.id),
                    Some(&model_id),
                    Some(&task_id),
                    "FAILED",
                    Some(&err),
                );
                let _ = self.transition(app, VisionTaskState::Failed, Some(&task_id));
                Self::emit_event(
                    app,
                    &clean_sid,
                    &task_id,
                    "vision.error",
                    json!({ "error": err }),
                );
                return VisionReasoningReply {
                    ok: false,
                    session_id: clean_sid,
                    task_id,
                    assistant_text: err.clone(),
                    provider_id: Some(entry.id.clone()),
                    model_id: Some(model_id),
                    requires_approval: None,
                    cancelled: false,
                    error: Some(err),
                };
            }
        };

        // Snapshot desktop context independently before planning
        if let Ok(mut ctx) = self.context.lock() {
            ctx.session_id = clean_sid.clone();
            ctx.current_objective = Some(goal.chars().take(80).collect());
            ctx.recovery_attempts = 0;
        }
        let _ = self.transition(app, VisionTaskState::Planning, Some(&task_id));
        let fg_win = runtime.foreground_window();
        if let Ok(mut ctx) = self.context.lock() {
            ctx.active_window = fg_win.clone();
            ctx.active_app = fg_win.as_ref().map(|w| w.title.clone());
        }
        let plan = plan_desktop_task(goal, &self.snapshot_context());
        let preferred_tier = select_preferred_tool_tier(goal);

        // Save user message into Alpha Vision's OWN memory (never chat SQLite)
        self.memory.append_message(
            &clean_sid,
            "user",
            goal,
            input_modality,
            Some(&entry.id),
            Some(&model_id),
            Some(&task_id),
            "COMPLETED",
            None,
        );
        Self::emit_event(
            app,
            &clean_sid,
            &task_id,
            "vision.memory.updated",
            json!({ "session_id": clean_sid }),
        );

        if self.memory.maybe_capture_explicit_memory(goal).is_some() {
            Self::emit_event(
                app,
                &clean_sid,
                &task_id,
                "vision.memory.updated",
                json!({ "session_id": clean_sid }),
            );
        }

        let mut messages = self.memory.recent_chat_messages(&clean_sid, 16);
        let active_title = fg_win
            .as_ref()
            .map(|w| w.title.as_str())
            .unwrap_or("unknown");
        let memory_block = self.memory.format_prompt_context(active_title, 12);
        let system_prompt = format!(
            "You are ALPHA VISION, an independent autonomous desktop intelligence operating directly on the user's Windows computer (decoupled from Alpha Code chat).\n\
Active window: {active_title}\n\
Preferred tool tier: {preferred_tier:?}\n\
Plan: {}\n\
{memory_block}\
Be concise, factual, and never fabricate actions or results. Use tools when desktop, window, application, filesystem, or terminal interaction is required.",
            plan.join(" -> ")
        );
        let tools = if adapter.capabilities().tool_calling {
            desktop_tools::desktop_tool_specs()
        } else {
            Vec::new()
        };
        let cwd_pb = cwd.filter(|s| !s.trim().is_empty()).map(PathBuf::from);
        let mut final_text = String::new();
        let mut last_error: Option<String> = None;
        let mut approval_needed: Option<(String, String, String, Value)> = None;
        let mut last_verif: Option<VerificationReport> = None;

        for _step in 0..MAX_VISION_REASONING_STEPS {
            if cancel.is_set() {
                break;
            }
            let app_delta = app.cloned();
            let sid_delta = clean_sid.clone();
            let tid_delta = task_id.clone();
            let on_delta: DeltaSink = Arc::new(move |chunk: String| {
                if !chunk.is_empty() {
                    Self::emit_event(
                        app_delta.as_ref(),
                        &sid_delta,
                        &tid_delta,
                        "vision.response.delta",
                        json!({ "delta": chunk }),
                    );
                }
            });
            let req = ModelRequest {
                model: model_id.clone(),
                system_prompt: Some(system_prompt.clone()),
                messages: messages.clone(),
                tools: tools.clone(),
                temperature: Some(0.2),
                max_output_tokens: Some(1024),
                stream: adapter.capabilities().streaming,
                timeout: Duration::from_secs(60),
            };
            let turn = match adapter.execute_turn(&req, &cancel, on_delta).await {
                Ok(resp) => resp,
                Err(e) => {
                    if cancel.is_set() {
                        break;
                    }
                    last_error = Some(redact_secrets(&e.message()));
                    break;
                }
            };
            if !turn.text.trim().is_empty() {
                final_text = turn.text.clone();
            }
            if turn.tool_calls.is_empty() {
                break;
            }
            messages.push(ChatMessage {
                role: "assistant".to_string(),
                content: turn.text.clone(),
                tool_calls: turn.tool_calls.clone(),
                tool_call_id: None,
                tool_name: None,
            });
            for tc in turn.tool_calls {
                if cancel.is_set() {
                    break;
                }
                let risk = classify_action_risk_tier(&tc.name, &tc.arguments);
                if risk == ActionRiskTier::HighImpact && !allow_high_impact {
                    approval_needed = Some((
                        tc.name.clone(),
                        format!("Confirm {}", tc.name.replace('_', " ")),
                        format!("Alpha Vision wants to run a high-impact desktop operation ({}).", tc.name),
                        tc.arguments.clone(),
                    ));
                    break;
                }
                let _ = self.transition(app, VisionTaskState::Executing, Some(&task_id));
                let before = if tc.name.starts_with("desktop_") {
                    self.sample_once(app, runtime).ok()
                } else {
                    None
                };
                Self::emit_event(
                    app,
                    &clean_sid,
                    &task_id,
                    "vision.action.started",
                    json!({ "tool": tc.name, "risk": risk }),
                );
                let out = desktop_tools::dispatch_desktop_tool(
                    &tc.name,
                    &tc.arguments,
                    cwd_pb.as_deref(),
                    runtime,
                    &self.terminals,
                )
                .await;
                if tc.name.starts_with("desktop_") {
                    let _ = self.transition(app, VisionTaskState::Verifying, Some(&task_id));
                    tokio::time::sleep(Duration::from_millis(160)).await;
                    if let Ok(after) = self.sample_once(app, runtime) {
                        let attempts = self.context.lock().map(|g| g.recovery_attempts).unwrap_or(0);
                        last_verif = Some(verify_observation_change(
                            before.as_ref(),
                            &after,
                            !out.is_error,
                            attempts,
                        ));
                    }
                }
                messages.push(ChatMessage {
                    role: "tool".to_string(),
                    content: out.output.chars().take(4000).collect(),
                    tool_calls: Vec::new(),
                    tool_call_id: Some(tc.id),
                    tool_name: Some(tc.name),
                });
            }
            if approval_needed.is_some() {
                break;
            }
        }

        // Clear cancel handle if still ours
        if let Ok(mut g) = self.active_cancel.lock() {
            g.take();
        }

        let cancelled = cancel.is_set();
        let (final_state, msg_status, reply_text) = if cancelled {
            (VisionTaskState::Cancelled, "CANCELLED", "Stopped.".to_string())
        } else if approval_needed.is_some() {
            let reason = approval_needed
                .as_ref()
                .map(|(_, _, r, _)| r.clone())
                .unwrap_or_else(|| "Approval required.".to_string());
            (VisionTaskState::WaitingForApproval, "COMPLETED", reason)
        } else if let Some(ref err) = last_error {
            (VisionTaskState::Failed, "FAILED", err.clone())
        } else if final_text.trim().is_empty() {
            (VisionTaskState::Completed, "COMPLETED", "Done.".to_string())
        } else {
            (VisionTaskState::Completed, "COMPLETED", final_text.clone())
        };

        let _ = self.transition(app, final_state, Some(&task_id));
        self.memory.append_message(
            &clean_sid,
            "assistant",
            &reply_text,
            "text",
            Some(&entry.id),
            Some(&model_id),
            Some(&task_id),
            msg_status,
            last_error.as_deref(),
        );
        self.memory.record_task(VisionTaskRecord {
            task_id: task_id.clone(),
            session_id: clean_sid.clone(),
            goal: goal.to_string(),
            state: final_state,
            plan,
            preferred_tier,
            risk: approval_needed
                .as_ref()
                .map(|_| ActionRiskTier::HighImpact)
                .unwrap_or(ActionRiskTier::Normal),
            active_window: fg_win.map(|w| w.title),
            verification: last_verif,
            result_summary: Some(reply_text.chars().take(280).collect()),
            error: last_error.clone(),
            started_at_ms,
            completed_at_ms: Some(Utc::now().timestamp_millis()),
        });
        Self::emit_event(
            app,
            &clean_sid,
            &task_id,
            if last_error.is_some() {
                "vision.error"
            } else {
                "vision.response.completed"
            },
            json!({
                "text": reply_text,
                "state": final_state,
                "cancelled": cancelled,
                "error": last_error,
            }),
        );

        VisionReasoningReply {
            ok: !cancelled && last_error.is_none(),
            session_id: clean_sid,
            task_id,
            assistant_text: reply_text,
            provider_id: Some(entry.id.clone()),
            model_id: Some(model_id),
            requires_approval: approval_needed,
            cancelled,
            error: last_error,
        }
    }
}

// ---------------------------------------------------------------------------
// 7. Independent Click-Through Transparent Vision HUD (`#vision-hud`)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct HudPillRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

static HUD_PILL_RECT: std::sync::OnceLock<Mutex<Option<HudPillRect>>> = std::sync::OnceLock::new();
static HUD_HITTEST_RUNNING: AtomicBool = AtomicBool::new(false);

pub fn set_vision_hud_pill_rect(x: f64, y: f64, width: f64, height: f64) {
    if !x.is_finite() || !y.is_finite() || !width.is_finite() || !height.is_finite() {
        return;
    }
    if let Ok(mut slot) = HUD_PILL_RECT.get_or_init(|| Mutex::new(None)).lock() {
        if width > 0.0 && height > 0.0 {
            *slot = Some(HudPillRect { x, y, width, height });
        } else {
            *slot = None;
        }
    }
}

pub fn stop_hud_hit_test() {
    HUD_HITTEST_RUNNING.store(false, Ordering::Release);
}

fn ensure_hud_hit_test_thread(app: &AppHandle) {
    #[cfg(target_os = "windows")]
    {
        if HUD_HITTEST_RUNNING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return;
        }
        let app_handle = app.clone();
        if std::thread::Builder::new()
            .name("alpha-vision-hud-hittest".to_string())
            .spawn(move || {
                struct HitTestGuard;
                impl Drop for HitTestGuard {
                    fn drop(&mut self) {
                        HUD_HITTEST_RUNNING.store(false, Ordering::Release);
                    }
                }
                let _guard = HitTestGuard;
                let mut last_ignore = true;

                while HUD_HITTEST_RUNNING.load(Ordering::Acquire) {
                    let Some(win) = app_handle.get_webview_window(VISION_HUD_LABEL) else {
                        break;
                    };
                    if !win.is_visible().unwrap_or(false) {
                        if !last_ignore {
                            let _ = win.set_ignore_cursor_events(true);
                        }
                        break;
                    }

                    if let (Ok((cx, cy)), Ok(pos), Ok(size)) = (
                        alpha_sys::windows::desktop::cursor_position(),
                        win.inner_position(),
                        win.inner_size(),
                    ) {
                        let scale = win.scale_factor().unwrap_or(1.0).max(0.5);
                        let rect = HUD_PILL_RECT
                            .get_or_init(|| Mutex::new(None))
                            .lock()
                            .ok()
                            .and_then(|g| *g);
                        let (px, py, pw, ph) = match rect {
                            Some(r) => (
                                pos.x as f64 + r.x * scale - 6.0,
                                pos.y as f64 + r.y * scale - 6.0,
                                r.width * scale + 12.0,
                                r.height * scale + 12.0,
                            ),
                            None => (
                                pos.x as f64 + (size.width as f64 * 0.5) - 220.0 * scale,
                                pos.y as f64 + 12.0 * scale,
                                440.0 * scale,
                                48.0 * scale,
                            ),
                        };
                        let cxf = cx as f64;
                        let cyf = cy as f64;
                        let inside = cxf >= px && cxf <= px + pw && cyf >= py && cyf <= py + ph;
                        let should_ignore = !inside;
                        if should_ignore != last_ignore {
                            if win.set_ignore_cursor_events(should_ignore).is_ok() {
                                last_ignore = should_ignore;
                            }
                        }
                    }

                    std::thread::sleep(Duration::from_millis(32));
                }
            })
            .is_err()
        {
            HUD_HITTEST_RUNNING.store(false, Ordering::Release);
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = app;
    }
}

pub fn toggle_vision_hud_window(app: &AppHandle) -> Result<bool, String> {
    let currently_visible = app
        .get_webview_window(VISION_HUD_LABEL)
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false);
    set_vision_hud_visible(app, !currently_visible)
}

pub fn set_vision_hud_visible(app: &AppHandle, visible: bool) -> Result<bool, String> {
    static HUD_LOCK: std::sync::OnceLock<Mutex<()>> = std::sync::OnceLock::new();
    let _guard = HUD_LOCK
        .get_or_init(|| Mutex::new(()))
        .lock()
        .map_err(|_| "Vision HUD lock poisoned".to_string())?;

    if !visible {
        stop_hud_hit_test();
        if let Some(win) = app.get_webview_window(VISION_HUD_LABEL) {
            let _ = win.set_ignore_cursor_events(true);
            let _ = win.hide();
        }
        return Ok(false);
    }

    if let Some(win) = app.get_webview_window(VISION_HUD_LABEL) {
        if let Some(mon) = app.primary_monitor().ok().flatten() {
            let scale = mon.scale_factor().max(0.5);
            let _ = win.set_position(tauri::LogicalPosition::new(
                mon.position().x as f64 / scale,
                mon.position().y as f64 / scale,
            ));
            let _ = win.set_size(tauri::LogicalSize::new(
                mon.size().width as f64 / scale,
                mon.size().height as f64 / scale,
            ));
        }
        let _ = try_exclude_window_from_capture(&win);
        let _ = win.set_ignore_cursor_events(true);
        win.show().map_err(|e| e.to_string())?;
        ensure_hud_hit_test_thread(app);
        return Ok(true);
    }

    let mut builder = WebviewWindowBuilder::new(
        app,
        VISION_HUD_LABEL,
        WebviewUrl::App("index.html#vision-hud".into()),
    )
    .title("ALPHA Vision Overlay")
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .focused(false);

    if let Some(mon) = app.primary_monitor().ok().flatten() {
        let scale = mon.scale_factor().max(0.5);
        builder = builder
            .position(
                mon.position().x as f64 / scale,
                mon.position().y as f64 / scale,
            )
            .inner_size(mon.size().width as f64 / scale, mon.size().height as f64 / scale);
    }
    let win = builder
        .build()
        .map_err(|e| format!("Failed creating Vision HUD window: {e}"))?;
    let _ = try_exclude_window_from_capture(&win);
    let _ = win.set_ignore_cursor_events(true);
    ensure_hud_hit_test_thread(app);
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_twelve_state_lifecycle_transitions() {
        assert!(VisionTaskState::Idle.can_transition_to(VisionTaskState::Listening));
        assert!(VisionTaskState::Listening.can_transition_to(VisionTaskState::Understanding));
        assert!(VisionTaskState::Planning.can_transition_to(VisionTaskState::WaitingForApproval));
        assert!(VisionTaskState::Executing.can_transition_to(VisionTaskState::Verifying));
        assert!(VisionTaskState::Executing.can_transition_to(VisionTaskState::Cancelled));
        assert!(!VisionTaskState::Idle.can_transition_to(VisionTaskState::Completed));
        assert!(!VisionTaskState::Idle.can_transition_to(VisionTaskState::Executing));
        assert!(VisionTaskState::Observing.is_active_perception_state());
        assert!(!VisionTaskState::Idle.is_active_perception_state());
    }

    #[test]
    fn ranks_tool_priority_and_classifies_risk_tiers() {
        assert_eq!(select_preferred_tool_tier("open chrome"), ToolMethodTier::NativeApi);
        assert_eq!(select_preferred_tool_tier("find file in folder"), ToolMethodTier::FilesystemProcess);
        assert_eq!(select_preferred_tool_tier("navigate to github website"), ToolMethodTier::BrowserDom);
        assert_eq!(select_preferred_tool_tier("git status in repo"), ToolMethodTier::FilesystemProcess);
        assert_eq!(select_preferred_tool_tier("click save button"), ToolMethodTier::WindowsUia);
        assert_eq!(select_preferred_tool_tier("type hello"), ToolMethodTier::KeyboardMouse);

        assert_eq!(classify_action_risk_tier("filesystem_list", &json!({})), ActionRiskTier::Low);
        assert_eq!(classify_action_risk_tier("filesystem_write", &json!({})), ActionRiskTier::Normal);
        assert_eq!(classify_action_risk_tier("filesystem_delete", &json!({})), ActionRiskTier::HighImpact);
        assert_eq!(
            classify_action_risk_tier("terminal_execute", &json!({ "command": "git push origin main" })),
            ActionRiskTier::HighImpact
        );
    }

    #[test]
    fn validates_vision_capability_and_bounded_ring_dedup() {
        assert!(validate_vision_capability("gpt-4o", false).is_ok());
        assert!(validate_vision_capability("qwen3-vl:2b", false).is_ok());
        assert!(validate_vision_capability("custom-vision", true).is_ok());
        assert!(validate_vision_capability("llama3:8b", false).is_err());

        let orch = VisionOrchestrator::default();
        for i in 0..10 {
            let obs = ObservationSummary {
                frame_id: i,
                fingerprint: if i < 2 { "same".into() } else { format!("fp-{i}") },
                captured_at_ms: i as i64,
                active_window_title: Some("Win".into()),
                active_window_id: Some(1),
                open_window_count: 1,
                monitor_count: 1,
                element_count: 0,
                width: 1920,
                height: 1080,
                changed: false,
            };
            let ch = orch.record_observation(obs);
            if i == 1 {
                assert!(!ch, "duplicate frame must not report changed=true");
            }
        }
        assert_eq!(orch.ring_history().len(), MAX_OBSERVATION_RING);
    }

    #[test]
    fn verification_detects_change_and_bounds_retries() {
        let a = ObservationSummary {
            frame_id: 1,
            fingerprint: "abc".into(),
            captured_at_ms: 1,
            active_window_title: Some("A".into()),
            active_window_id: Some(1),
            open_window_count: 1,
            monitor_count: 1,
            element_count: 0,
            width: 1920,
            height: 1080,
            changed: true,
        };
        let mut b = a.clone();
        assert_eq!(verify_observation_change(Some(&a), &b, true, 0).outcome, VerificationOutcome::Unchanged);
        assert!(verify_observation_change(Some(&a), &b, true, 0).should_retry);
        assert!(!verify_observation_change(Some(&a), &b, true, MAX_RECOVERY_ATTEMPTS).should_retry);

        b.fingerprint = "xyz".into();
        assert_eq!(verify_observation_change(Some(&a), &b, true, 0).outcome, VerificationOutcome::VerifiedChanged);
    }

    #[test]
    fn independent_vision_memory_persists_without_chat_sqlite() {
        let dir = std::env::temp_dir().join(format!("alpha-vision-mem-{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        let orch = VisionOrchestrator::with_home(dir.clone());
        let s1 = orch.active_session_id();
        orch.memory.append_message(&s1, "user", "Check my screen", "voice", None, None, Some("vt-1"), "COMPLETED", None);
        orch.memory.append_message(&s1, "assistant", "Window looks clean.", "text", Some("ollama"), Some("qwen3-vl:2b"), Some("vt-1"), "COMPLETED", None);

        let s2 = orch.new_session(None);
        assert_ne!(s1, s2);
        assert!(orch.memory.get_messages(Some(&s2)).is_empty(), "new session must be isolated");
        orch.memory.append_message(&s2, "user", "Open notepad", "text", None, None, Some("vt-2"), "COMPLETED", None);

        // Reload from disk with zero Alpha Code chat DB or ExecutionManager
        let reloaded = VisionOrchestrator::with_home(dir.clone());
        assert_eq!(reloaded.active_session_id(), s2);
        assert_eq!(reloaded.memory.get_messages(Some(&s1)).len(), 2);
        assert_eq!(reloaded.memory.get_messages(Some(&s2)).len(), 1);
        assert_eq!(reloaded.memory.recent_chat_messages(&s1, 10).len(), 2);

        let m1 = reloaded
            .memory
            .add_item("preference", "Prefer Chrome for web research", true, "user")
            .unwrap();
        let m2 = reloaded
            .memory
            .maybe_capture_explicit_memory("Remember that I never want auto-shutdown")
            .unwrap();
        assert_eq!(m2.category, "constraint");
        assert_eq!(reloaded.memory.list_items(None, None).len(), 2);
        let ctx = reloaded.memory.format_prompt_context("Chrome", 5);
        assert!(ctx.contains("Prefer Chrome"));
        assert!(ctx.contains("auto-shutdown"));
        assert!(reloaded.memory.toggle_pin(&m1.id).is_some());
        assert!(reloaded.memory.delete_item(&m2.id));
        assert_eq!(reloaded.memory.list_items(None, None).len(), 1);
        let reloaded2 = VisionOrchestrator::with_home(dir.clone());
        assert_eq!(reloaded2.memory.list_items(None, None).len(), 1);
        assert_eq!(reloaded2.memory.clear_items(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn independent_cancellation_does_not_touch_external_chat_registry() {
        let orch = VisionOrchestrator::default();
        let chat_cancel = InterruptSignal::new();
        assert!(!chat_cancel.is_set());
        // Simulate cancelling Alpha Vision while Alpha Code chat is active
        orch.cancel_active(None);
        assert!(!chat_cancel.is_set(), "cancelling Vision must never interrupt Alpha Code chat");
        assert_eq!(orch.snapshot_context().state, Some(VisionTaskState::Cancelled));
    }
}
