#![forbid(unsafe_code)]

pub mod adaptive_capture;
pub mod agents;
pub mod bench;
pub mod capture;
pub mod computer_use;
pub mod config;
pub mod dirty_regions;
pub mod dxgi_capture;
pub mod frame_buffer;
pub mod frame_transport;
pub mod mcp_server;
pub mod perception;
pub mod platform;
pub mod providers;
pub mod safety;
pub mod ui_server;
pub mod voice;

use anyhow::Result;
use capture::{CaptureManager, CapturedFrame, ChangeGatedCaptureState};
use computer_use::{
    ObservePlanActVerifyEngine, PermissionProfile, VisionExecutionMode, VisionModeResult,
    VisionTaskRequest, VisionTaskResult,
};
use config::{AlphaVisionConfig, VisionProviderKind};
use perception::{
    AutoOcrEngine, DesktopObservation, FrameHistoryEntry, FrameHistoryRing,
    PlatformAccessibilityInspector,
};
use platform::{
    CaptureTarget, DesktopAction, DesktopBackend, MonitorInfo, PlatformCapabilities, Rect,
    WindowInfo, create_native_backend,
};
use providers::{ProviderDisclosure, VisionModelRouter, VisionPlannerRequest, VisionPlannerResponse};
use safety::{
    ActionExecutionContext, DesktopSessionLease, PhysicalApprovalToken, SafetyController,
    SafetyError, SafetySnapshot, SessionState,
};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, Mutex};
use voice::{VoiceController, VoiceStatus};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopAnnotation {
    pub id: u64,
    pub label: String,
    pub rect: Rect,
    pub color_hex: String,
    pub author: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VisionRuntimeStatus {
    pub enabled: bool,
    pub capabilities: PlatformCapabilities,
    pub safety: SafetySnapshot,
    pub provider: ProviderDisclosure,
    pub voice: VoiceStatus,
    pub screen_capture_active: bool,
    pub hud_exclusion_active: bool,
    pub privacy_retention_policy: String,
    pub active_window: Option<WindowInfo>,
    pub last_frame: Option<CapturedFrame>,
    pub annotations: Vec<DesktopAnnotation>,
    #[serde(default)]
    pub permission_profile: PermissionProfile,
    #[serde(default)]
    pub frame_history_count: usize,
}

pub struct AlphaVisionRuntime {
    cfg: Mutex<AlphaVisionConfig>,
    backend: Arc<dyn DesktopBackend>,
    capture: CaptureManager,
    safety: Mutex<SafetyController>,
    router: Mutex<VisionModelRouter>,
    voice: Mutex<VoiceController>,
    annotations: Mutex<Vec<DesktopAnnotation>>,
    next_annotation_id: Mutex<u64>,
    screen_capture_active: Mutex<bool>,
    frame_history: Mutex<FrameHistoryRing>,
    permission_profile: Mutex<PermissionProfile>,
    change_gate: Mutex<ChangeGatedCaptureState>,
}

impl AlphaVisionRuntime {
    pub fn new_native(cfg: AlphaVisionConfig) -> Self {
        let backend: Arc<dyn DesktopBackend> = Arc::from(create_native_backend());
        Self::with_backend(cfg, backend)
    }

    pub fn with_backend(cfg: AlphaVisionConfig, backend: Arc<dyn DesktopBackend>) -> Self {
        let safety = SafetyController::new(cfg.safety.clone(), cfg.privacy.clone());
        let router = VisionModelRouter::new(cfg.clone());
        let voice = VoiceController::new(cfg.voice.clone());
        Self {
            cfg: Mutex::new(cfg),
            backend,
            capture: CaptureManager::new(),
            safety: Mutex::new(safety),
            router: Mutex::new(router),
            voice: Mutex::new(voice),
            annotations: Mutex::new(Vec::new()),
            next_annotation_id: Mutex::new(1),
            screen_capture_active: Mutex::new(false),
            frame_history: Mutex::new(FrameHistoryRing::new(24)),
            permission_profile: Mutex::new(PermissionProfile::ApprovalRequired),
            change_gate: Mutex::new(ChangeGatedCaptureState::default()),
        }
    }

    pub fn capabilities(&self) -> PlatformCapabilities {
        self.backend.capabilities()
    }

    pub fn list_monitors(&self) -> Result<Vec<MonitorInfo>> {
        self.backend.list_monitors()
    }

    pub fn list_windows(&self) -> Result<Vec<WindowInfo>> {
        self.backend.list_windows()
    }

    pub fn foreground_window(&self) -> Option<WindowInfo> {
        self.backend.foreground_window()
    }

    pub fn acquire_lease(&self, agent_id: &str) -> Result<DesktopSessionLease, SafetyError> {
        self.safety.lock().unwrap().acquire_lease(agent_id)
    }

    pub fn release_lease(&self, agent_id: &str) {
        self.safety.lock().unwrap().release_lease(agent_id);
    }

    pub fn handoff_lease(
        &self,
        from_agent: &str,
        to_agent: &str,
    ) -> Result<DesktopSessionLease, SafetyError> {
        self.safety
            .lock()
            .unwrap()
            .handoff_lease(from_agent, to_agent)
    }

    pub fn observe(
        &self,
        actor: &str,
        target: CaptureTarget,
        roi: Option<Rect>,
    ) -> Result<CapturedFrame> {
        self.observe_inner(actor, target, roi, false).map(|(f, _)| f)
    }

    pub fn observe_gated(
        &self,
        actor: &str,
        target: CaptureTarget,
        roi: Option<Rect>,
    ) -> Result<(CapturedFrame, bool)> {
        self.observe_inner(actor, target, roi, true)
    }

    fn observe_inner(
        &self,
        actor: &str,
        target: CaptureTarget,
        roi: Option<Rect>,
        use_change_gate: bool,
    ) -> Result<(CapturedFrame, bool)> {
        {
            let mut safety = self.safety.lock().unwrap();
            safety.begin_observing(actor)?;
        }
        *self.screen_capture_active.lock().unwrap() = true;
        let cfg = self.cfg.lock().unwrap().clone();
        let res = if use_change_gate {
            let mut gate = self.change_gate.lock().unwrap();
            self.capture.capture_if_changed(
                self.backend.as_ref(),
                &target,
                roi,
                &cfg.capture,
                &cfg.privacy,
                &mut gate,
            )
        } else {
            self.capture
                .capture_on_demand(
                    self.backend.as_ref(),
                    &target,
                    roi,
                    &cfg.capture,
                    &cfg.privacy,
                )
                .map(|f| (f, true))
        };
        *self.screen_capture_active.lock().unwrap() = false;
        let (frame, changed) = res?;
        if changed {
            let scale_factor = self
                .backend
                .list_monitors()
                .ok()
                .and_then(|ms| ms.into_iter().find(|m| m.is_primary).map(|m| m.scale_factor))
                .unwrap_or(1.0);
            let active_title = self.foreground_window().map(|w| w.title);
            self.frame_history.lock().unwrap().push(FrameHistoryEntry {
                frame_id: frame.frame_id,
                timestamp_ms: frame.captured_at_ms,
                width: frame.width,
                height: frame.height,
                mime_type: frame.mime_type.clone(),
                byte_len: frame.image_bytes.len(),
                active_window_title: active_title,
                scale_factor,
            });
        }
        self.safety
            .lock()
            .unwrap()
            .record_observed_frame(frame.clone(), actor);
        Ok((frame, changed))
    }

    pub fn frame_history(&self) -> Vec<FrameHistoryEntry> {
        self.frame_history.lock().unwrap().list()
    }

    pub fn permission_profile(&self) -> PermissionProfile {
        *self.permission_profile.lock().unwrap()
    }

    pub fn set_permission_profile(&self, profile: PermissionProfile) {
        *self.permission_profile.lock().unwrap() = profile;
    }

    pub fn observe_perception(&self, actor: &str, target: CaptureTarget) -> Result<DesktopObservation> {
        let ocr = AutoOcrEngine::default();
        let a11y = PlatformAccessibilityInspector;
        let (obs, _) = ObservePlanActVerifyEngine::build_observation(self, actor, target, &ocr, &a11y)?;
        Ok(obs)
    }

    pub fn run_verified_task(&self, req: &VisionTaskRequest) -> VisionTaskResult {
        let profile = self.permission_profile();
        let ocr = AutoOcrEngine::default();
        let a11y = PlatformAccessibilityInspector;
        ObservePlanActVerifyEngine::run_task(self, req, profile, &ocr, &a11y)
    }

    pub fn run_mode_task(
        &self,
        mode: VisionExecutionMode,
        req: &VisionTaskRequest,
        target: CaptureTarget,
    ) -> VisionModeResult {
        let profile = self.permission_profile();
        let ocr = AutoOcrEngine::default();
        let a11y = PlatformAccessibilityInspector;
        ObservePlanActVerifyEngine::run_mode_task(self, mode, req, target, profile, &ocr, &a11y)
    }

    /// Immediate human takeover: pause execution, release held inputs, and record audit event.
    pub fn take_control(&self, reason: &str) {
        self.pause("physical_user", reason);
    }

    pub fn act(
        &self,
        action: DesktopAction,
        ctx: ActionExecutionContext,
        approval: Option<&PhysicalApprovalToken>,
    ) -> Result<SessionState, SafetyError> {
        self.safety
            .lock()
            .unwrap()
            .execute_guarded(self.backend.as_ref(), action, &ctx, approval)
    }

    pub fn pause(&self, actor: &str, reason: &str) {
        self.safety
            .lock()
            .unwrap()
            .pause(self.backend.as_ref(), actor, reason);
    }

    pub fn resume(&self, actor: &str) -> Result<(), SafetyError> {
        self.safety.lock().unwrap().resume(actor)
    }

    pub fn emergency_stop(&self, actor: &str, reason: &str) {
        self.safety
            .lock()
            .unwrap()
            .emergency_stop(self.backend.as_ref(), actor, reason);
    }

    pub fn reset_after_stop(&self, actor: &str) {
        self.safety
            .lock()
            .unwrap()
            .reset_after_stop(self.backend.as_ref(), actor);
    }

    pub fn record_escape_press(&self, now_ms: u64) -> bool {
        self.safety
            .lock()
            .unwrap()
            .record_escape_press(self.backend.as_ref(), now_ms)
    }

    pub fn deny_pending_confirmation(&self, actor: &str) {
        self.safety
            .lock()
            .unwrap()
            .deny_pending_confirmation(actor);
    }

    /// Physical confirmation entry point — ONLY callable from local UI / terminal human interaction.
    pub fn confirm_pending_physically(
        &self,
        ticket_id: u64,
        physical_user_confirmed: bool,
    ) -> Result<SessionState, SafetyError> {
        let token =
            safety::PhysicalConfirmationGate::mint_physical_approval(ticket_id, physical_user_confirmed)?;
        let pending = self
            .safety
            .lock()
            .unwrap()
            .pending_confirmation()
            .cloned()
            .ok_or(SafetyError::InvalidConfirmationTicket(ticket_id))?;
        if pending.ticket_id != ticket_id {
            return Err(SafetyError::InvalidConfirmationTicket(ticket_id));
        }
        let last_frame = self.safety.lock().unwrap().last_frame().cloned();
        let fg = self.backend.foreground_window();
        let ctx = ActionExecutionContext {
            agent_id: pending.requested_by.clone(),
            reference_frame_id: last_frame.as_ref().map(|f| f.frame_id),
            expected_window_id: fg.as_ref().map(|w| w.id),
            expected_window_rect: fg.as_ref().map(|w| w.rect),
            explicit_destructive: true,
        };
        self.act(pending.action, ctx, Some(&token))
    }

    pub fn annotate(
        &self,
        label: String,
        rect: Rect,
        color_hex: Option<String>,
        author: String,
    ) -> DesktopAnnotation {
        let mut id_guard = self.next_annotation_id.lock().unwrap();
        let id = *id_guard;
        *id_guard += 1;
        let ann = DesktopAnnotation {
            id,
            label,
            rect,
            color_hex: color_hex.unwrap_or_else(|| "#E5E7EB".to_string()),
            author,
        };
        let mut list = self.annotations.lock().unwrap();
        if list.len() >= 64 {
            list.remove(0);
        }
        list.push(ann.clone());
        ann
    }

    pub fn clear_annotations(&self) {
        self.annotations.lock().unwrap().clear();
    }

    pub fn set_provider(&self, provider: VisionProviderKind, model: Option<String>, local_only: Option<bool>) {
        let mut cfg = self.cfg.lock().unwrap();
        cfg.provider = provider;
        if let Some(m) = &model {
            cfg.model = m.clone();
        }
        if let Some(lo) = local_only {
            cfg.privacy.local_only = lo;
        }
        let cloned = cfg.clone();
        drop(cfg);
        *self.router.lock().unwrap() = VisionModelRouter::new(cloned);
    }

    pub fn set_mic_streaming(&self, active: bool) {
        self.voice.lock().unwrap().set_mic_streaming(active);
    }

    pub fn parse_voice_or_text_command(&self, text: &str) -> Option<DesktopAction> {
        self.voice.lock().unwrap().parse_instruction(text)
    }

    pub async fn plan_with_latest_frame(
        &self,
        instruction: String,
    ) -> Result<VisionPlannerResponse> {
        let frame = self
            .safety
            .lock()
            .unwrap()
            .last_frame()
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("No observed frame; run desktop_observe first"))?;
        let req = VisionPlannerRequest {
            instruction,
            session_active: true,
            active_window_title: self.foreground_window().map(|w| w.title),
            annotations: self
                .annotations
                .lock()
                .unwrap()
                .iter()
                .map(|a| a.label.clone())
                .collect(),
        };
        let router_cfg = self.router.lock().unwrap().config().clone();
        let router = VisionModelRouter::new(router_cfg);
        router.plan_with_frame(&req, &frame).await
    }

    pub fn status(&self) -> VisionRuntimeStatus {
        let cfg = self.cfg.lock().unwrap().clone();
        let safety_snap = self.safety.lock().unwrap().snapshot();
        let provider = self.router.lock().unwrap().disclosure();
        let voice = self.voice.lock().unwrap().status();
        let last_frame = self.safety.lock().unwrap().last_frame().cloned();
        let annotations = self.annotations.lock().unwrap().clone();
        VisionRuntimeStatus {
            enabled: cfg.enabled,
            capabilities: self.capabilities(),
            safety: safety_snap,
            provider,
            voice,
            screen_capture_active: *self.screen_capture_active.lock().unwrap(),
            hud_exclusion_active: cfg.capture.exclude_hud,
            privacy_retention_policy: cfg.privacy.retention_summary,
            active_window: self.foreground_window(),
            last_frame,
            annotations,
            permission_profile: self.permission_profile(),
            frame_history_count: self.frame_history.lock().unwrap().list().len(),
        }
    }
}
