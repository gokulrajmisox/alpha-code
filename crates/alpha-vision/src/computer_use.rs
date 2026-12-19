use crate::AlphaVisionRuntime;
use crate::capture::now_ms;
use crate::perception::{
    AccessibilityInspector, DesktopObservation, DetectedUiElement, OcrEngine, UiElementKind,
    UiUnderstandingEngine,
};
use crate::platform::{CaptureTarget, DesktopAction, MouseButton};
use crate::safety::{ActionExecutionContext, SafetyError, SessionState};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PermissionProfile {
    ReadOnly,
    #[default]
    ApprovalRequired,
    Trusted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum VisionExecutionMode {
    #[default]
    Guide,
    DryRun,
    Act,
    Background,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DesktopPlanStep {
    pub index: usize,
    pub description: String,
    pub action_kind: String,
    pub target_app: Option<String>,
    pub risk_level: RiskLevel,
    pub requires_confirmation: bool,
    pub reason: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DesktopPlan {
    pub task_id: String,
    pub objective: String,
    pub mode: VisionExecutionMode,
    pub target_apps: Vec<String>,
    pub steps: Vec<DesktopPlanStep>,
    pub requires_any_confirmation: bool,
    pub background_available: bool,
    pub background_note: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionModeResult {
    pub task_id: String,
    pub mode: VisionExecutionMode,
    pub status: String,
    pub summary: String,
    pub actions_executed: usize,
    pub plan: Option<DesktopPlan>,
    pub observation: Option<DesktopObservation>,
    pub task_result: Option<VisionTaskResult>,
    pub background_available: bool,
    pub background_fallback_mode: Option<VisionExecutionMode>,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowOperation {
    Minimize,
    Maximize,
    Restore,
    Close,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExtendedDesktopAction {
    Core { action: DesktopAction },
    WindowManage { window_id: u64, operation: WindowOperation },
    LaunchApp { program: String, args: Vec<String> },
    ClipboardRead,
    ClipboardWrite { text: String },
    FindAndClickElement { label: String, prefer_accessibility: bool },
}

pub fn classify_action_risk(
    action: &ExtendedDesktopAction,
    target_title: Option<&str>,
) -> (RiskLevel, String) {
    let lower_title = target_title.unwrap_or("").to_ascii_lowercase();
    if lower_title.contains("1password")
        || lower_title.contains("bitwarden")
        || lower_title.contains("keepass")
        || lower_title.contains("keychain")
        || lower_title.contains("password")
        || lower_title.contains("credential")
        || lower_title.contains("vault")
        || lower_title.contains("bank")
        || lower_title.contains("checkout")
        || lower_title.contains("billing")
        || lower_title.contains("payment")
    {
        return (
            RiskLevel::Critical,
            "Target window matches credential, password, or financial policy.".to_string(),
        );
    }

    match action {
        ExtendedDesktopAction::ClipboardRead => {
            (RiskLevel::Low, "Read-only clipboard inspection.".to_string())
        }
        ExtendedDesktopAction::ClipboardWrite { .. } => {
            (RiskLevel::Medium, "Writes text to system clipboard.".to_string())
        }
        ExtendedDesktopAction::WindowManage { operation, .. } => match operation {
            WindowOperation::Close => (RiskLevel::High, "Closes an application window.".to_string()),
            _ => (RiskLevel::Medium, "Adjusts window state.".to_string()),
        },
        ExtendedDesktopAction::LaunchApp { program, .. } => {
            let p = program.to_ascii_lowercase();
            if p.contains("installer")
                || p.contains("setup")
                || p.contains("winget")
                || p.contains("choco")
                || p.contains("msiexec")
            {
                (RiskLevel::High, format!("Launches software installation binary '{program}'."))
            } else if p.contains("regedit") || p.contains("secpol") || p.contains("firewall") {
                (RiskLevel::Critical, format!("Launches system security tool '{program}'."))
            } else {
                (RiskLevel::Medium, format!("Launches application '{program}'."))
            }
        }
        ExtendedDesktopAction::FindAndClickElement { label, .. } => {
            let l = label.to_ascii_lowercase();
            if l.contains("password")
                || l.contains("passwd")
                || l.contains("secret")
                || l.contains("api key")
                || l.contains("token")
                || l.contains("credit card")
            {
                (
                    RiskLevel::Critical,
                    format!("Element '{label}' references a password or sensitive credential field."),
                )
            } else if l.contains("delete")
                || l.contains("remove")
                || l.contains("erase")
                || l.contains("wipe")
                || l.contains("publish")
                || l.contains("drop")
                || l.contains("pay ")
                || l.contains("purchase")
                || l.contains("confirm order")
                || l.contains("transfer")
                || l.contains("buy now")
                || l.contains("send message")
                || l.contains("send email")
            {
                (RiskLevel::Critical, format!("Element '{label}' implies irreversible, financial, or outbound action."))
            } else if l.contains("install")
                || l.contains("uninstall")
                || l.contains("security")
                || l.contains("permission")
                || l.contains("settings")
                || l.contains("submit")
                || l.contains("send")
                || l.contains("reply")
                || l.contains("post")
                || l.contains("apply")
                || l.contains("deploy")
            {
                (RiskLevel::High, format!("Element '{label}' may submit a form, send data, or alter system state."))
            } else {
                (RiskLevel::Medium, format!("Navigates/clicks grounded UI element '{label}'."))
            }
        }
        ExtendedDesktopAction::Core { action: inner } => match inner {
            DesktopAction::Wait { .. } => (RiskLevel::Low, "Read-only wait.".to_string()),
            DesktopAction::FocusWindow { .. }
            | DesktopAction::SwitchApp { .. }
            | DesktopAction::MoveMouse { .. }
            | DesktopAction::Scroll { .. } => {
                (RiskLevel::Medium, "Non-destructive navigation/focus action.".to_string())
            }
            DesktopAction::Click { .. } | DesktopAction::Drag { .. } => {
                (RiskLevel::Medium, "Pointer interaction requiring grounded target.".to_string())
            }
            DesktopAction::TypeText { text } => {
                let l = text.to_ascii_lowercase();
                if l.contains("rm -rf")
                    || l.contains("del /f")
                    || l.contains("drop table")
                    || l.contains("format ")
                    || l.contains("mkfs")
                    || l.contains("wipe")
                    || l.contains("truncate ")
                    || l.contains("cargo publish")
                    || l.contains("npm publish")
                    || l.contains("shutdown ")
                {
                    (RiskLevel::Critical, "Text contains destructive or release-publishing command.".to_string())
                } else if l.contains("install")
                    || l.contains("uninstall")
                    || l.contains("git push")
                    || l.contains("reg add")
                    || l.contains("sudo ")
                    || l.contains("firewall")
                    || l.contains("defender")
                {
                    (RiskLevel::High, "Text alters software, security, or remote repository state.".to_string())
                } else {
                    (RiskLevel::Medium, "Keyboard text input.".to_string())
                }
            }
            DesktopAction::KeyCombo { keys } => {
                let lk: Vec<String> = keys.iter().map(|k| k.to_ascii_lowercase()).collect();
                if lk.contains(&"delete".to_string()) || lk.contains(&"del".to_string()) {
                    (RiskLevel::Critical, format!("Destructive key shortcut: {}", keys.join("+")))
                } else if lk.contains(&"alt".to_string()) && lk.contains(&"f4".to_string()) {
                    (RiskLevel::High, "Window close shortcut Alt+F4.".to_string())
                } else {
                    (RiskLevel::Medium, format!("Key combination: {}", keys.join("+")))
                }
            }
        },
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ActionValidationReport {
    pub allowed: bool,
    pub requires_approval: bool,
    pub risk_level: RiskLevel,
    pub reason: String,
}

pub fn validate_action_against_profile(
    action: &ExtendedDesktopAction,
    profile: PermissionProfile,
    target_title: Option<&str>,
) -> ActionValidationReport {
    let (risk, reason) = classify_action_risk(action, target_title);
    match (profile, risk) {
        (PermissionProfile::ReadOnly, RiskLevel::Low) => ActionValidationReport {
            allowed: true,
            requires_approval: false,
            risk_level: risk,
            reason,
        },
        (PermissionProfile::ReadOnly, _) => ActionValidationReport {
            allowed: false,
            requires_approval: true,
            risk_level: risk,
            reason: format!("Blocked by ReadOnly vision policy: {reason}"),
        },
        (_, RiskLevel::Critical) => ActionValidationReport {
            allowed: false,
            requires_approval: true,
            risk_level: risk,
            reason: format!("Physical confirmation always required for CRITICAL action: {reason}"),
        },
        (PermissionProfile::ApprovalRequired, RiskLevel::High) => ActionValidationReport {
            allowed: false,
            requires_approval: true,
            risk_level: risk,
            reason: format!("Approval required for HIGH risk action: {reason}"),
        },
        _ => ActionValidationReport {
            allowed: true,
            requires_approval: false,
            risk_level: risk,
            reason,
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppAdapterKind {
    Browser,
    VsCode,
    Terminal,
    FileExplorer,
    GitClient,
    Generic,
}

pub fn detect_app_adapter(window_title: Option<&str>) -> AppAdapterKind {
    let l = window_title.unwrap_or("").to_ascii_lowercase();
    if l.contains("chrome") || l.contains("chromium") || l.contains("edge") || l.contains("firefox") {
        AppAdapterKind::Browser
    } else if l.contains("visual studio code") || l.contains("vscode") {
        AppAdapterKind::VsCode
    } else if l.contains("powershell") || l.contains("terminal") || l.contains("bash") || l.contains("cmd") || l.contains("wsl") {
        AppAdapterKind::Terminal
    } else if l.contains("file explorer") || l.contains("explorer") || l.contains("nautilus") || l.contains("finder") {
        AppAdapterKind::FileExplorer
    } else if l.contains("git") || l.contains("github desktop") || l.contains("gitkraken") {
        AppAdapterKind::GitClient
    } else {
        AppAdapterKind::Generic
    }
}

pub fn recommended_interaction_strategy(kind: AppAdapterKind) -> &'static str {
    match kind {
        AppAdapterKind::Browser => "Prefer accessibility/DOM automation interfaces; fall back to OCR/visual grounding only when unavailable.",
        AppAdapterKind::VsCode => "Prefer structured workspace files, tasks, and CLI extensions before visual panel clicks.",
        AppAdapterKind::Terminal => "Prefer structured command execution with explicit working directories over typed shell keystrokes.",
        AppAdapterKind::FileExplorer => "Prefer filesystem IPC / native path operations over GUI drag-and-drop.",
        AppAdapterKind::GitClient => "Prefer structured git CLI inspection over GUI button automation.",
        AppAdapterKind::Generic => "Use OS accessibility tree first, OCR second, and verified pixel deltas after every action.",
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionTaskRequest {
    pub task_id: String,
    pub objective: String,
    pub target_app: Option<String>,
    #[serde(default)]
    pub preconditions: Vec<String>,
    #[serde(default)]
    pub permitted_actions: Vec<ExtendedDesktopAction>,
    pub expected_result: String,
    pub timeout_ms: u64,
    pub verification_strategy: String,
    pub requester_agent_id: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkflowStepPhase {
    Observe,
    Understand,
    Plan,
    Validate,
    ApproveIfRequired,
    Execute,
    ObserveAgain,
    Verify,
    Complete,
    Recover,
    Stopped,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StepTrace {
    pub phase: WorkflowStepPhase,
    pub timestamp_ms: u64,
    pub ok: bool,
    pub detail: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VerificationReport {
    pub passed: bool,
    pub pixel_diff_ratio: f32,
    pub window_changed: bool,
    pub unexpected_dialog_detected: bool,
    pub detected_dialog_title: Option<String>,
    pub actual_state_summary: String,
    pub retries_used: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionTaskResult {
    pub task_id: String,
    pub status: String,
    pub adapter: AppAdapterKind,
    pub strategy: String,
    pub steps: Vec<StepTrace>,
    pub verification: Option<VerificationReport>,
    pub observation: Option<DesktopObservation>,
    pub error: Option<String>,
}

/// Safe persisted strategy record for ALPHA MEMORY (never stores blind raw coordinates).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionWorkflowPattern {
    pub app_name: String,
    pub adapter: AppAdapterKind,
    pub objective: String,
    pub preferred_element_labels: Vec<String>,
    pub verification_hint: String,
    pub succeeded: bool,
    pub failure_pattern: Option<String>,
}

/// Compute normalized byte-difference ratio between two encoded frame buffers.
pub fn compute_frame_diff_ratio(before: &[u8], after: &[u8]) -> f32 {
    if before.is_empty() && after.is_empty() {
        return 0.0;
    }
    if before.len() != after.len() {
        let diff = (before.len() as f32 - after.len() as f32).abs();
        let max_len = (before.len().max(after.len())).max(1) as f32;
        return (diff / max_len).clamp(0.05, 1.0);
    }
    let step = (before.len() / 8192).max(1);
    let mut compared = 0usize;
    let mut changed = 0usize;
    let mut i = 0usize;
    while i < before.len() {
        compared += 1;
        if before[i] != after[i] {
            changed += 1;
        }
        i += step;
    }
    (changed as f32) / (compared.max(1) as f32)
}

/// Ground a UI element label using accessibility elements first, OCR second.
pub fn ground_element_by_label<'a>(
    elements: &'a [DetectedUiElement],
    label: &str,
) -> Option<&'a DetectedUiElement> {
    let needle = label.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return None;
    }
    // Prefer accessibility exact match, then accessibility contains, then OCR.
    elements
        .iter()
        .find(|e| e.source == "accessibility" && e.label.to_ascii_lowercase() == needle)
        .or_else(|| {
            elements
                .iter()
                .find(|e| e.source == "accessibility" && e.label.to_ascii_lowercase().contains(&needle))
        })
        .or_else(|| {
            elements
                .iter()
                .find(|e| e.source == "ocr" && e.label.to_ascii_lowercase().contains(&needle))
        })
}

pub struct ObservePlanActVerifyEngine;

impl ObservePlanActVerifyEngine {
    pub fn build_observation(
        runtime: &AlphaVisionRuntime,
        actor: &str,
        target: CaptureTarget,
        ocr_engine: &dyn OcrEngine,
        a11y_inspector: &dyn AccessibilityInspector,
    ) -> anyhow::Result<(DesktopObservation, Vec<u8>)> {
        let frame = runtime.observe(actor, target, None)?;
        let window = runtime.foreground_window();
        let monitors = runtime.list_monitors().unwrap_or_default();
        let scale_factor = monitors
            .iter()
            .find(|m| m.is_primary)
            .map(|m| m.scale_factor)
            .unwrap_or(1.0);
        let ocr = ocr_engine.recognize_png(&frame.image_bytes);
        let accessibility = a11y_inspector.inspect_window(window.as_ref());
        let ui_elements = UiUnderstandingEngine::analyze(window.as_ref(), &accessibility, &ocr);
        let summary = format!(
            "Observed frame #{} ({}x{} @ {:.2}x), {} window, {} UI element(s), OCR={} ({} blocks), A11y={} ({} nodes).",
            frame.frame_id,
            frame.width,
            frame.height,
            scale_factor,
            window.as_ref().map(|w| w.title.as_str()).unwrap_or("unknown"),
            ui_elements.len(),
            if ocr.available { "ready" } else { "unavailable" },
            ocr.blocks.len(),
            if accessibility.available { "ready" } else { "unavailable" },
            accessibility.flat_count,
        );
        let obs = DesktopObservation {
            frame_id: Some(frame.frame_id),
            timestamp_ms: now_ms(),
            window,
            monitors,
            scale_factor,
            ocr,
            accessibility,
            ui_elements,
            summary,
        };
        Ok((obs, frame.image_bytes))
    }

    /// Execute the full Observe -> Understand -> Plan -> Validate -> Approve -> Act -> ObserveAgain -> Verify loop.
    pub fn run_task(
        runtime: &AlphaVisionRuntime,
        req: &VisionTaskRequest,
        profile: PermissionProfile,
        ocr_engine: &dyn OcrEngine,
        a11y_inspector: &dyn AccessibilityInspector,
    ) -> VisionTaskResult {
        let mut steps = Vec::new();
        let fg_before = runtime.foreground_window();
        let adapter = detect_app_adapter(
            req.target_app
                .as_deref()
                .or_else(|| fg_before.as_ref().map(|w| w.title.as_str())),
        );
        let strategy = recommended_interaction_strategy(adapter).to_string();

        // 1. OBSERVE
        let (obs_before, bytes_before) = match Self::build_observation(
            runtime,
            &req.requester_agent_id,
            CaptureTarget::PrimaryMonitor,
            ocr_engine,
            a11y_inspector,
        ) {
            Ok(pair) => {
                steps.push(StepTrace {
                    phase: WorkflowStepPhase::Observe,
                    timestamp_ms: now_ms(),
                    ok: true,
                    detail: pair.0.summary.clone(),
                });
                pair
            }
            Err(e) => {
                steps.push(StepTrace {
                    phase: WorkflowStepPhase::Observe,
                    timestamp_ms: now_ms(),
                    ok: false,
                    detail: e.to_string(),
                });
                let state = runtime.status().safety.state;
                return VisionTaskResult {
                    task_id: req.task_id.clone(),
                    status: match state {
                        SessionState::Stopped => "stopped",
                        SessionState::Reviewing => "needs_approval",
                        SessionState::Paused => "paused",
                        _ => "error",
                    }
                    .to_string(),
                    adapter,
                    strategy,
                    steps,
                    verification: None,
                    observation: None,
                    error: Some(e.to_string()),
                };
            }
        };

        // 2. UNDERSTAND (check target window matches precondition if specified)
        let target_title = obs_before.window.as_ref().map(|w| w.title.clone());
        if let Some(ref wanted_app) = req.target_app {
            let actual = target_title.as_deref().unwrap_or("").to_ascii_lowercase();
            if !wanted_app.trim().is_empty() && !actual.contains(&wanted_app.trim().to_ascii_lowercase()) {
                let msg = format!(
                    "Target application mismatch: expected '{wanted_app}', observed '{}'. Stopping without acting.",
                    target_title.as_deref().unwrap_or("<none>")
                );
                steps.push(StepTrace {
                    phase: WorkflowStepPhase::Understand,
                    timestamp_ms: now_ms(),
                    ok: false,
                    detail: msg.clone(),
                });
                return VisionTaskResult {
                    task_id: req.task_id.clone(),
                    status: "blocked".to_string(),
                    adapter,
                    strategy,
                    steps,
                    verification: None,
                    observation: Some(obs_before),
                    error: Some(msg),
                };
            }
        }
        steps.push(StepTrace {
            phase: WorkflowStepPhase::Understand,
            timestamp_ms: now_ms(),
            ok: true,
            detail: format!("Detected {:?} adapter with {} grounded UI elements.", adapter, obs_before.ui_elements.len()),
        });

        // 3. PLAN & VALIDATE each requested action before execution
        let mut resolved_actions: Vec<DesktopAction> = Vec::new();
        for ext in &req.permitted_actions {
            let v = validate_action_against_profile(ext, profile, target_title.as_deref());
            steps.push(StepTrace {
                phase: WorkflowStepPhase::Validate,
                timestamp_ms: now_ms(),
                ok: v.allowed,
                detail: format!("[{:?}] {}", v.risk_level, v.reason),
            });
            if !v.allowed {
                steps.push(StepTrace {
                    phase: WorkflowStepPhase::ApproveIfRequired,
                    timestamp_ms: now_ms(),
                    ok: false,
                    detail: v.reason.clone(),
                });
                return VisionTaskResult {
                    task_id: req.task_id.clone(),
                    status: "needs_approval".to_string(),
                    adapter,
                    strategy,
                    steps,
                    verification: None,
                    observation: Some(obs_before),
                    error: Some(v.reason),
                };
            }

            match ext {
                ExtendedDesktopAction::Core { action } => resolved_actions.push(action.clone()),
                ExtendedDesktopAction::FindAndClickElement { label, .. } => {
                    let Some(el) = ground_element_by_label(&obs_before.ui_elements, label) else {
                        let msg = format!("Could not ground UI element '{label}' via accessibility or OCR. Stopping rather than guessing coordinates.");
                        steps.push(StepTrace {
                            phase: WorkflowStepPhase::Plan,
                            timestamp_ms: now_ms(),
                            ok: false,
                            detail: msg.clone(),
                        });
                        return VisionTaskResult {
                            task_id: req.task_id.clone(),
                            status: "blocked".to_string(),
                            adapter,
                            strategy,
                            steps,
                            verification: None,
                            observation: Some(obs_before),
                            error: Some(msg),
                        };
                    };
                    let cx = el.bbox.x.saturating_add(el.bbox.width / 2);
                    let cy = el.bbox.y.saturating_add(el.bbox.height / 2);
                    steps.push(StepTrace {
                        phase: WorkflowStepPhase::Plan,
                        timestamp_ms: now_ms(),
                        ok: true,
                        detail: format!("Grounded '{}' via {} at ({cx}, {cy}).", el.label, el.source),
                    });
                    resolved_actions.push(DesktopAction::Click {
                        x: cx,
                        y: cy,
                        button: MouseButton::Left,
                        double: false,
                    });
                }
                other => {
                    let msg = format!(
                        "Extended desktop action {:?} requires OS-specific adapter wiring before direct execution.",
                        other
                    );
                    steps.push(StepTrace {
                        phase: WorkflowStepPhase::Plan,
                        timestamp_ms: now_ms(),
                        ok: false,
                        detail: msg.clone(),
                    });
                    return VisionTaskResult {
                        task_id: req.task_id.clone(),
                        status: "blocked".to_string(),
                        adapter,
                        strategy,
                        steps,
                        verification: None,
                        observation: Some(obs_before),
                        error: Some(msg),
                    };
                }
            }
        }

        // 4. EXECUTE through SafetyController (non-bypassable!)
        let mut last_err: Option<String> = None;
        for action in resolved_actions {
            let fg = runtime.foreground_window();
            let ctx = ActionExecutionContext {
                agent_id: req.requester_agent_id.clone(),
                reference_frame_id: obs_before.frame_id,
                expected_window_id: fg.as_ref().map(|w| w.id),
                expected_window_rect: fg.as_ref().map(|w| w.rect),
                explicit_destructive: false,
            };
            match runtime.act(action.clone(), ctx, None) {
                Ok(_) => {
                    steps.push(StepTrace {
                        phase: WorkflowStepPhase::Execute,
                        timestamp_ms: now_ms(),
                        ok: true,
                        detail: format!("Executed {} via SafetyController.", action.kind_name()),
                    });
                }
                Err(SafetyError::PhysicalConfirmationRequired(msg)) => {
                    steps.push(StepTrace {
                        phase: WorkflowStepPhase::ApproveIfRequired,
                        timestamp_ms: now_ms(),
                        ok: false,
                        detail: msg.clone(),
                    });
                    return VisionTaskResult {
                        task_id: req.task_id.clone(),
                        status: "needs_approval".to_string(),
                        adapter,
                        strategy,
                        steps,
                        verification: None,
                        observation: Some(obs_before),
                        error: Some(msg),
                    };
                }
                Err(e) => {
                    last_err = Some(e.to_string());
                    steps.push(StepTrace {
                        phase: WorkflowStepPhase::Execute,
                        timestamp_ms: now_ms(),
                        ok: false,
                        detail: e.to_string(),
                    });
                    break;
                }
            }
        }

        if let Some(err) = last_err {
            return VisionTaskResult {
                task_id: req.task_id.clone(),
                status: "blocked".to_string(),
                adapter,
                strategy,
                steps,
                verification: None,
                observation: Some(obs_before),
                error: Some(err),
            };
        }

        // 5. OBSERVE AGAIN
        let (obs_after, bytes_after) = match Self::build_observation(
            runtime,
            &req.requester_agent_id,
            CaptureTarget::PrimaryMonitor,
            ocr_engine,
            a11y_inspector,
        ) {
            Ok(pair) => {
                steps.push(StepTrace {
                    phase: WorkflowStepPhase::ObserveAgain,
                    timestamp_ms: now_ms(),
                    ok: true,
                    detail: pair.0.summary.clone(),
                });
                pair
            }
            Err(e) => {
                steps.push(StepTrace {
                    phase: WorkflowStepPhase::ObserveAgain,
                    timestamp_ms: now_ms(),
                    ok: false,
                    detail: e.to_string(),
                });
                return VisionTaskResult {
                    task_id: req.task_id.clone(),
                    status: "verification_failed".to_string(),
                    adapter,
                    strategy,
                    steps,
                    verification: None,
                    observation: Some(obs_before),
                    error: Some(e.to_string()),
                };
            }
        };

        // 6. VERIFY
        let diff_ratio = compute_frame_diff_ratio(&bytes_before, &bytes_after);
        let window_changed = obs_before.window.as_ref().map(|w| w.id)
            != obs_after.window.as_ref().map(|w| w.id);
        let error_dialog = obs_after
            .ui_elements
            .iter()
            .find(|e| e.kind == UiElementKind::ErrorDialog);
        let unexpected_dialog_detected = error_dialog.is_some();
        let expected_needle = req.expected_result.trim().to_ascii_lowercase();
        let text_match = if expected_needle.is_empty() {
            true
        } else {
            obs_after.ocr.full_text.to_ascii_lowercase().contains(&expected_needle)
                || obs_after
                    .ui_elements
                    .iter()
                    .any(|e| e.label.to_ascii_lowercase().contains(&expected_needle))
                || obs_after
                    .window
                    .as_ref()
                    .map(|w| w.title.to_ascii_lowercase().contains(&expected_needle))
                    .unwrap_or(false)
        };
        let passed = !unexpected_dialog_detected
            && (if req.permitted_actions.is_empty() {
                text_match
            } else {
                diff_ratio > 0.0 || window_changed || text_match
            });

        let summary = if unexpected_dialog_detected {
            format!(
                "Verification failed: unexpected error dialog detected ('{}').",
                error_dialog.map(|d| d.label.as_str()).unwrap_or("unknown")
            )
        } else if passed {
            format!(
                "Verification passed (diff_ratio={diff_ratio:.3}, window_changed={window_changed}, expected_text_match={text_match})."
            )
        } else {
            format!(
                "Verification failed: no expected delta observed (diff_ratio={diff_ratio:.3}, window_changed={window_changed}, expected_text_match={text_match})."
            )
        };

        let verification = VerificationReport {
            passed,
            pixel_diff_ratio: diff_ratio,
            window_changed,
            unexpected_dialog_detected,
            detected_dialog_title: error_dialog.map(|d| d.label.clone()),
            actual_state_summary: summary.clone(),
            retries_used: 0,
        };
        steps.push(StepTrace {
            phase: if passed {
                WorkflowStepPhase::Complete
            } else {
                WorkflowStepPhase::Verify
            },
            timestamp_ms: now_ms(),
            ok: passed,
            detail: summary,
        });

        VisionTaskResult {
            task_id: req.task_id.clone(),
            status: if passed {
                "completed"
            } else {
                "verification_failed"
            }
            .to_string(),
            adapter,
            strategy,
            steps,
            verification: Some(verification),
            observation: Some(obs_after),
            error: None,
        }
    }

    /// Execute a request under one of the four user-facing ALPHA VISION modes:
    /// - `Guide`: screenshot + OCR + UIA inspection, zero mouse/keyboard actions.
    /// - `DryRun`: observation + reviewed action plan, zero mouse/keyboard actions.
    /// - `Act`: SafetyController-gated execution + post-action verification.
    /// - `Background`: honestly checks whether isolated non-foreground control is
    ///   available; never fakes background execution by moving the physical cursor.
    pub fn run_mode_task(
        runtime: &AlphaVisionRuntime,
        mode: VisionExecutionMode,
        req: &VisionTaskRequest,
        target: CaptureTarget,
        profile: PermissionProfile,
        ocr_engine: &dyn OcrEngine,
        a11y_inspector: &dyn AccessibilityInspector,
    ) -> VisionModeResult {
        let fg_title = runtime.foreground_window().map(|w| w.title);
        let plan = build_desktop_plan(
            &req.task_id,
            &req.objective,
            req.target_app.as_deref().or(fg_title.as_deref()),
            &req.permitted_actions,
            mode,
            profile,
            &runtime.capabilities(),
        );

        match mode {
            VisionExecutionMode::Guide => {
                match Self::build_observation(runtime, &req.requester_agent_id, target, ocr_engine, a11y_inspector) {
                    Ok((obs, _)) => VisionModeResult {
                        task_id: req.task_id.clone(),
                        mode,
                        status: "completed".to_string(),
                        summary: format!(
                            "Guide inspection finished without moving your mouse or keyboard ({} element(s) identified).",
                            obs.ui_elements.len()
                        ),
                        actions_executed: 0,
                        plan: Some(plan),
                        observation: Some(obs),
                        task_result: None,
                        background_available: false,
                        background_fallback_mode: None,
                        error: None,
                    },
                    Err(e) => VisionModeResult {
                        task_id: req.task_id.clone(),
                        mode,
                        status: "error".to_string(),
                        summary: format!("Could not inspect desktop: {e}"),
                        actions_executed: 0,
                        plan: Some(plan),
                        observation: None,
                        task_result: None,
                        background_available: false,
                        background_fallback_mode: None,
                        error: Some(e.to_string()),
                    },
                }
            }
            VisionExecutionMode::DryRun => {
                let obs = Self::build_observation(runtime, &req.requester_agent_id, target, ocr_engine, a11y_inspector)
                    .ok()
                    .map(|(o, _)| o);
                let step_count = plan.steps.len();
                let confirm_note = if plan.requires_any_confirmation {
                    " One or more steps require your explicit confirmation before running."
                } else {
                    ""
                };
                VisionModeResult {
                    task_id: req.task_id.clone(),
                    mode,
                    status: "plan_ready".to_string(),
                    summary: format!(
                        "Prepared a {step_count}-step dry-run plan with zero desktop actions performed.{confirm_note}"
                    ),
                    actions_executed: 0,
                    plan: Some(plan),
                    observation: obs,
                    task_result: None,
                    background_available: false,
                    background_fallback_mode: None,
                    error: None,
                }
            }
            VisionExecutionMode::Background => {
                VisionModeResult {
                    task_id: req.task_id.clone(),
                    mode,
                    status: "background_unavailable".to_string(),
                    summary: plan.background_note.clone(),
                    actions_executed: 0,
                    plan: Some(plan),
                    observation: None,
                    task_result: None,
                    background_available: false,
                    background_fallback_mode: Some(VisionExecutionMode::Act),
                    error: None,
                }
            }
            VisionExecutionMode::Act => {
                let task_res = Self::run_task(runtime, req, profile, ocr_engine, a11y_inspector);
                let actions_executed = task_res
                    .steps
                    .iter()
                    .filter(|s| s.phase == WorkflowStepPhase::Execute && s.ok)
                    .count();
                let summary = match task_res.status.as_str() {
                    "completed" => format!("Completed with {actions_executed} verified desktop action(s)."),
                    "needs_approval" => "Paused for your confirmation before continuing.".to_string(),
                    "stopped" => "Stopped immediately by emergency stop.".to_string(),
                    "paused" => "Paused — you have control of the desktop.".to_string(),
                    _ => task_res
                        .error
                        .clone()
                        .unwrap_or_else(|| format!("Ended with status: {}.", task_res.status)),
                };
                VisionModeResult {
                    task_id: req.task_id.clone(),
                    mode,
                    status: task_res.status.clone(),
                    summary,
                    actions_executed,
                    plan: Some(plan),
                    observation: task_res.observation.clone(),
                    error: task_res.error.clone(),
                    task_result: Some(task_res),
                    background_available: false,
                    background_fallback_mode: None,
                }
            }
        }
    }
}

fn extended_action_kind_and_label(action: &ExtendedDesktopAction) -> (String, String) {
    match action {
        ExtendedDesktopAction::Core { action: inner } => (
            inner.kind_name().to_string(),
            format!("Perform {} action", inner.kind_name()),
        ),
        ExtendedDesktopAction::WindowManage { operation, window_id } => (
            "window_manage".to_string(),
            format!("{operation:?} window #{window_id}"),
        ),
        ExtendedDesktopAction::LaunchApp { program, .. } => (
            "launch_app".to_string(),
            format!("Launch application '{program}'"),
        ),
        ExtendedDesktopAction::ClipboardRead => (
            "clipboard_read".to_string(),
            "Read clipboard text".to_string(),
        ),
        ExtendedDesktopAction::ClipboardWrite { .. } => (
            "clipboard_write".to_string(),
            "Write text to clipboard".to_string(),
        ),
        ExtendedDesktopAction::FindAndClickElement { label, .. } => (
            "find_and_click".to_string(),
            format!("Find and click '{label}'"),
        ),
    }
}

/// Build an auditable dry-run or preflight plan without triggering any desktop input.
pub fn build_desktop_plan(
    task_id: &str,
    objective: &str,
    target_app: Option<&str>,
    requested_actions: &[ExtendedDesktopAction],
    mode: VisionExecutionMode,
    profile: PermissionProfile,
    _capabilities: &crate::platform::PlatformCapabilities,
) -> DesktopPlan {
    let mut target_apps = Vec::new();
    if let Some(app) = target_app.map(str::trim).filter(|s| !s.is_empty()) {
        target_apps.push(app.to_string());
    }

    let mut steps = Vec::with_capacity(requested_actions.len());
    let mut requires_any_confirmation = false;
    for (idx, act) in requested_actions.iter().enumerate() {
        let validation = validate_action_against_profile(act, profile, target_app);
        let (action_kind, description) = extended_action_kind_and_label(act);
        if validation.requires_approval {
            requires_any_confirmation = true;
        }
        steps.push(DesktopPlanStep {
            index: idx + 1,
            description,
            action_kind,
            target_app: target_app.map(str::to_string),
            risk_level: validation.risk_level,
            requires_confirmation: validation.requires_approval,
            reason: validation.reason,
        });
    }

    let background_available = false;
    let background_note = "Isolated background GUI automation is not available on this desktop session. ALPHA CODE will not move your foreground mouse or keyboard while in Background mode. Switch to Act mode with your permission to control the active desktop, or use project terminal/file tools instead.".to_string();

    DesktopPlan {
        task_id: task_id.to_string(),
        objective: objective.to_string(),
        mode,
        target_apps,
        steps,
        requires_any_confirmation,
        background_available,
        background_note,
    }
}

#[cfg(test)]
mod mode_tests {
    use super::*;
    use crate::config::AlphaVisionConfig;
    use crate::perception::{AccessibilitySnapshot, OcrResult};
    use crate::platform::mock::MockDesktopBackend;
    use std::sync::Arc;

    struct NoopOcr;
    impl OcrEngine for NoopOcr {
        fn name(&self) -> &str { "noop" }
        fn recognize_png(&self, _bytes: &[u8]) -> OcrResult {
            OcrResult::unavailable("noop", "test")
        }
    }

    struct NoopA11y;
    impl AccessibilityInspector for NoopA11y {
        fn name(&self) -> &str { "noop" }
        fn inspect_window(&self, _window: Option<&crate::platform::WindowInfo>) -> AccessibilitySnapshot {
            AccessibilitySnapshot::unavailable("noop", "test")
        }
    }

    #[test]
    fn risk_classification_blocks_sensitive_and_outbound_actions() {
        let (pw_risk, _) = classify_action_risk(
            &ExtendedDesktopAction::FindAndClickElement {
                label: "Password input".into(),
                prefer_accessibility: true,
            },
            Some("Login"),
        );
        assert_eq!(pw_risk, RiskLevel::Critical);

        let (pay_risk, _) = classify_action_risk(
            &ExtendedDesktopAction::FindAndClickElement {
                label: "Confirm Order".into(),
                prefer_accessibility: true,
            },
            Some("Shop"),
        );
        assert_eq!(pay_risk, RiskLevel::Critical);

        let (msg_risk, _) = classify_action_risk(
            &ExtendedDesktopAction::FindAndClickElement {
                label: "Send Email".into(),
                prefer_accessibility: true,
            },
            Some("Mail"),
        );
        assert_eq!(msg_risk, RiskLevel::Critical);

        let (sec_risk, _) = classify_action_risk(
            &ExtendedDesktopAction::LaunchApp {
                program: "firewall.cpl".into(),
                args: vec![],
            },
            None,
        );
        assert_eq!(sec_risk, RiskLevel::Critical);

        let (bank_risk, _) = classify_action_risk(
            &ExtendedDesktopAction::ClipboardRead,
            Some("My Bank Checkout"),
        );
        assert_eq!(bank_risk, RiskLevel::Critical);
    }

    #[test]
    fn guide_dry_run_and_background_never_execute_actions() {
        let mock = Arc::new(MockDesktopBackend::new());
        let rt = AlphaVisionRuntime::with_backend(AlphaVisionConfig::default(), mock.clone());
        let req = VisionTaskRequest {
            task_id: "t-mode".into(),
            objective: "Inspect window and plan delete click".into(),
            target_app: None,
            preconditions: vec![],
            permitted_actions: vec![ExtendedDesktopAction::FindAndClickElement {
                label: "Delete item".into(),
                prefer_accessibility: true,
            }],
            expected_result: String::new(),
            timeout_ms: 5000,
            verification_strategy: "diff".into(),
            requester_agent_id: "desktop-test".into(),
        };

        let guide = ObservePlanActVerifyEngine::run_mode_task(
            &rt,
            VisionExecutionMode::Guide,
            &req,
            CaptureTarget::PrimaryMonitor,
            PermissionProfile::ApprovalRequired,
            &NoopOcr,
            &NoopA11y,
        );
        assert_eq!(guide.status, "completed");
        assert_eq!(guide.actions_executed, 0);

        let dry = ObservePlanActVerifyEngine::run_mode_task(
            &rt,
            VisionExecutionMode::DryRun,
            &req,
            CaptureTarget::PrimaryMonitor,
            PermissionProfile::ApprovalRequired,
            &NoopOcr,
            &NoopA11y,
        );
        assert_eq!(dry.status, "plan_ready");
        assert_eq!(dry.actions_executed, 0);
        assert!(dry.plan.as_ref().unwrap().requires_any_confirmation);

        let bg = ObservePlanActVerifyEngine::run_mode_task(
            &rt,
            VisionExecutionMode::Background,
            &req,
            CaptureTarget::PrimaryMonitor,
            PermissionProfile::ApprovalRequired,
            &NoopOcr,
            &NoopA11y,
        );
        assert_eq!(bg.status, "background_unavailable");
        assert!(!bg.background_available);
        assert_eq!(bg.background_fallback_mode, Some(VisionExecutionMode::Act));
        assert_eq!(bg.actions_executed, 0);
    }

    #[test]
    fn act_mode_blocks_critical_and_respects_emergency_stop() {
        let mock = Arc::new(MockDesktopBackend::new());
        let rt = AlphaVisionRuntime::with_backend(AlphaVisionConfig::default(), mock.clone());
        let req = VisionTaskRequest {
            task_id: "t-act".into(),
            objective: "Click delete".into(),
            target_app: None,
            preconditions: vec![],
            permitted_actions: vec![ExtendedDesktopAction::FindAndClickElement {
                label: "Delete file".into(),
                prefer_accessibility: true,
            }],
            expected_result: String::new(),
            timeout_ms: 5000,
            verification_strategy: "diff".into(),
            requester_agent_id: "desktop-test".into(),
        };
        let res = ObservePlanActVerifyEngine::run_mode_task(
            &rt,
            VisionExecutionMode::Act,
            &req,
            CaptureTarget::PrimaryMonitor,
            PermissionProfile::Trusted,
            &NoopOcr,
            &NoopA11y,
        );
        assert_eq!(res.status, "needs_approval");
        assert_eq!(res.actions_executed, 0);

        rt.emergency_stop("user", "Esc pressed");
        let stopped = ObservePlanActVerifyEngine::run_mode_task(
            &rt,
            VisionExecutionMode::Act,
            &req,
            CaptureTarget::PrimaryMonitor,
            PermissionProfile::ApprovalRequired,
            &NoopOcr,
            &NoopA11y,
        );
        assert_eq!(stopped.status, "stopped");
    }
}
