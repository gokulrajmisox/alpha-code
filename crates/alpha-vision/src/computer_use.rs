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
    {
        return (
            RiskLevel::Critical,
            "Target window matches credential/password manager policy.".to_string(),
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
            if p.contains("installer") || p.contains("setup") || p.contains("winget") || p.contains("choco") {
                (RiskLevel::High, format!("Launches software installation binary '{program}'."))
            } else {
                (RiskLevel::Medium, format!("Launches application '{program}'."))
            }
        }
        ExtendedDesktopAction::FindAndClickElement { label, .. } => {
            let l = label.to_ascii_lowercase();
            if l.contains("delete") || l.contains("remove") || l.contains("publish") || l.contains("drop") {
                (RiskLevel::Critical, format!("Element '{label}' implies destructive/irreversible action."))
            } else if l.contains("install") || l.contains("settings") || l.contains("apply") {
                (RiskLevel::High, format!("Element '{label}' may alter application/system state."))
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
                    || l.contains("cargo publish")
                    || l.contains("npm publish")
                {
                    (RiskLevel::Critical, "Text contains destructive or release-publishing command.".to_string())
                } else if l.contains("install") || l.contains("git push") || l.contains("reg add") {
                    (RiskLevel::High, "Text alters project/system state.".to_string())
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
}
