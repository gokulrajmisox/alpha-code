use crate::capture::{CapturedFrame, now_ms};
use crate::config::{PrivacyPolicy, VisionSafetyConfig};
use crate::platform::{DesktopAction, DesktopBackend, Rect, WindowInfo};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SessionState {
    Idle,
    Observing,
    Executing,
    Verifying,
    Paused,
    Reviewing,
    Stopped,
    Failed,
}

impl SessionState {
    pub fn is_terminal_or_halted(&self) -> bool {
        matches!(self, Self::Paused | Self::Reviewing | Self::Stopped | Self::Failed)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DesktopSessionLease {
    pub lease_id: u64,
    pub owner_agent_id: String,
    pub acquired_at_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingConfirmation {
    pub ticket_id: u64,
    pub requested_by: String,
    pub summary: String,
    pub reason: String,
    pub action: DesktopAction,
    pub created_at_ms: u64,
}

/// Unforgeable token minted ONLY by `PhysicalConfirmationGate::mint_physical_approval`.
/// Cannot be constructed by MCP calls, synthetic keyboard input, or remote agents.
#[derive(Debug)]
pub struct PhysicalApprovalToken {
    ticket_id: u64,
}

impl PhysicalApprovalToken {
    pub fn ticket_id(&self) -> u64 {
        self.ticket_id
    }
}

/// Local physical confirmation gate (owned by the local UI / terminal human operator).
pub struct PhysicalConfirmationGate;

impl PhysicalConfirmationGate {
    pub fn mint_physical_approval(
        ticket_id: u64,
        physical_user_confirmed: bool,
    ) -> Result<PhysicalApprovalToken, SafetyError> {
        if !physical_user_confirmed {
            return Err(SafetyError::PhysicalConfirmationRequired(
                "physical user confirmation flag was false".to_string(),
            ));
        }
        Ok(PhysicalApprovalToken { ticket_id })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEntry {
    pub seq: u64,
    pub timestamp_ms: u64,
    pub state: SessionState,
    pub actor: String,
    pub event: String,
    pub detail: String,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SafetyError {
    #[error("session is halted in state {0:?}")]
    SessionHalted(SessionState),
    #[error("desktop lease owned by `{owner}`; `{requester}` cannot control simultaneously")]
    LeaseConflict { owner: String, requester: String },
    #[error("physical human takeover detected: {0}")]
    PhysicalTakeoverDetected(String),
    #[error("emergency stop active: {0}")]
    EmergencyStopActive(String),
    #[error("destructive action requires physical user confirmation: {0}")]
    PhysicalConfirmationRequired(String),
    #[error("confirmation ticket `{0}` not found or mismatched")]
    InvalidConfirmationTicket(u64),
    #[error("stale screenshot coordinates: {0}")]
    StaleCoordinates(String),
    #[error("window geometry changed since reference frame: {0}")]
    WindowGeometryChanged(String),
    #[error("sensitive application `{0}` is blocked by policy")]
    SensitiveAppBlocked(String),
    #[error("action limit ({0}) exceeded for this session")]
    ActionLimitExceeded(u32),
}

#[derive(Clone, Debug)]
pub struct ActionExecutionContext {
    pub agent_id: String,
    pub reference_frame_id: Option<u64>,
    pub expected_window_id: Option<u64>,
    pub expected_window_rect: Option<Rect>,
    pub explicit_destructive: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SafetySnapshot {
    pub state: SessionState,
    pub active_lease: Option<DesktopSessionLease>,
    pub pending_confirmation: Option<PendingConfirmation>,
    pub actions_executed: u32,
    pub max_actions_per_session: u32,
    pub last_stop_reason: Option<String>,
    pub audit_tail: Vec<AuditEntry>,
}

pub struct SafetyController {
    cfg: VisionSafetyConfig,
    privacy: PrivacyPolicy,
    state: SessionState,
    active_lease: Option<DesktopSessionLease>,
    next_lease_id: u64,
    next_ticket_id: u64,
    pending_confirmation: Option<PendingConfirmation>,
    actions_executed: u32,
    last_frame: Option<CapturedFrame>,
    last_synthetic_cursor: Option<(i32, i32)>,
    last_escape_press_ms: Option<u64>,
    last_stop_reason: Option<String>,
    audit_seq: u64,
    audit_log: VecDeque<AuditEntry>,
}

impl SafetyController {
    pub fn new(cfg: VisionSafetyConfig, privacy: PrivacyPolicy) -> Self {
        Self {
            cfg,
            privacy,
            state: SessionState::Idle,
            active_lease: None,
            next_lease_id: 1,
            next_ticket_id: 1,
            pending_confirmation: None,
            actions_executed: 0,
            last_frame: None,
            last_synthetic_cursor: None,
            last_escape_press_ms: None,
            last_stop_reason: None,
            audit_seq: 0,
            audit_log: VecDeque::new(),
        }
    }

    pub fn state(&self) -> SessionState {
        self.state
    }

    pub fn snapshot(&self) -> SafetySnapshot {
        SafetySnapshot {
            state: self.state,
            active_lease: self.active_lease.clone(),
            pending_confirmation: self.pending_confirmation.clone(),
            actions_executed: self.actions_executed,
            max_actions_per_session: self.cfg.max_actions_per_session,
            last_stop_reason: self.last_stop_reason.clone(),
            audit_tail: self.audit_log.iter().cloned().collect(),
        }
    }

    fn record_audit(&mut self, actor: &str, event: &str, detail: impl Into<String>) {
        self.audit_seq += 1;
        if self.audit_log.len() >= self.cfg.max_audit_entries.max(32) {
            self.audit_log.pop_front();
        }
        self.audit_log.push_back(AuditEntry {
            seq: self.audit_seq,
            timestamp_ms: now_ms(),
            state: self.state,
            actor: actor.to_string(),
            event: event.to_string(),
            detail: detail.into(),
        });
    }

    pub fn acquire_lease(&mut self, agent_id: &str) -> Result<DesktopSessionLease, SafetyError> {
        if let Some(existing) = &self.active_lease {
            if existing.owner_agent_id != agent_id {
                return Err(SafetyError::LeaseConflict {
                    owner: existing.owner_agent_id.clone(),
                    requester: agent_id.to_string(),
                });
            }
            return Ok(existing.clone());
        }
        let lease = DesktopSessionLease {
            lease_id: self.next_lease_id,
            owner_agent_id: agent_id.to_string(),
            acquired_at_ms: now_ms(),
        };
        self.next_lease_id += 1;
        self.active_lease = Some(lease.clone());
        self.record_audit(agent_id, "lease_acquired", format!("lease {}", lease.lease_id));
        Ok(lease)
    }

    pub fn release_lease(&mut self, agent_id: &str) {
        if let Some(existing) = &self.active_lease {
            if existing.owner_agent_id == agent_id {
                let id = existing.lease_id;
                self.active_lease = None;
                self.record_audit(agent_id, "lease_released", format!("lease {id}"));
            }
        }
    }

    pub fn handoff_lease(
        &mut self,
        from_agent: &str,
        to_agent: &str,
    ) -> Result<DesktopSessionLease, SafetyError> {
        if let Some(existing) = &self.active_lease {
            if existing.owner_agent_id != from_agent {
                return Err(SafetyError::LeaseConflict {
                    owner: existing.owner_agent_id.clone(),
                    requester: from_agent.to_string(),
                });
            }
        }
        self.active_lease = None;
        let lease = self.acquire_lease(to_agent)?;
        self.record_audit(from_agent, "lease_handoff", format!("-> {to_agent}"));
        Ok(lease)
    }

    pub fn begin_observing(&mut self, actor: &str) -> Result<(), SafetyError> {
        if matches!(self.state, SessionState::Stopped | SessionState::Reviewing) {
            return Err(SafetyError::SessionHalted(self.state));
        }
        self.state = SessionState::Observing;
        self.record_audit(actor, "observing", "capturing desktop state");
        Ok(())
    }

    pub fn record_observed_frame(&mut self, frame: CapturedFrame, actor: &str) {
        self.last_frame = Some(frame);
        if self.state == SessionState::Observing {
            self.state = SessionState::Idle;
        }
        self.record_audit(actor, "observed", "frame recorded");
    }

    pub fn last_frame(&self) -> Option<&CapturedFrame> {
        self.last_frame.as_ref()
    }

    pub fn pause(&mut self, backend: &dyn DesktopBackend, actor: &str, reason: &str) {
        let _ = backend.release_all_inputs();
        if self.state != SessionState::Stopped {
            self.state = SessionState::Paused;
        }
        self.record_audit(actor, "paused", reason);
    }

    /// Resume only from `Paused` (never from `Reviewing` or `Stopped`).
    pub fn resume(&mut self, actor: &str) -> Result<(), SafetyError> {
        match self.state {
            SessionState::Paused | SessionState::Failed => {
                self.state = SessionState::Idle;
                self.record_audit(actor, "resumed", "session resumed");
                Ok(())
            }
            SessionState::Reviewing => Err(SafetyError::PhysicalConfirmationRequired(
                "cannot resume while waiting for physical confirmation".to_string(),
            )),
            SessionState::Stopped => Err(SafetyError::EmergencyStopActive(
                "stopped session requires explicit reset".to_string(),
            )),
            _ => Ok(()),
        }
    }

    pub fn reset_after_stop(&mut self, backend: &dyn DesktopBackend, actor: &str) {
        let _ = backend.release_all_inputs();
        self.state = SessionState::Idle;
        self.pending_confirmation = None;
        self.actions_executed = 0;
        self.last_stop_reason = None;
        self.last_synthetic_cursor = None;
        self.record_audit(actor, "reset", "session reset to IDLE");
    }

    pub fn emergency_stop(&mut self, backend: &dyn DesktopBackend, actor: &str, reason: &str) {
        let _ = backend.release_all_inputs();
        self.state = SessionState::Stopped;
        self.pending_confirmation = None;
        self.active_lease = None;
        self.last_stop_reason = Some(reason.to_string());
        self.record_audit(actor, "emergency_stop", reason);
    }

    /// Detect Double-Escape within `double_escape_window_ms`. Returns true if emergency stop triggered.
    pub fn record_escape_press(
        &mut self,
        backend: &dyn DesktopBackend,
        now_ms: u64,
    ) -> bool {
        if let Some(prev) = self.last_escape_press_ms {
            if now_ms.saturating_sub(prev) <= self.cfg.double_escape_window_ms {
                self.last_escape_press_ms = None;
                self.emergency_stop(backend, "physical_user", "Double-Escape emergency stop");
                return true;
            }
        }
        self.last_escape_press_ms = Some(now_ms);
        false
    }

    /// Detect physical mouse movement or recent physical input and immediately pause + release held inputs.
    pub fn check_physical_takeover(
        &mut self,
        backend: &dyn DesktopBackend,
    ) -> Result<(), SafetyError> {
        if backend.is_escape_pressed() {
            let now = now_ms();
            if self.record_escape_press(backend, now) {
                return Err(SafetyError::EmergencyStopActive(
                    "Double-Escape emergency stop".to_string(),
                ));
            }
        }

        if let (Some((sx, sy)), Ok((cx, cy))) =
            (self.last_synthetic_cursor, backend.cursor_position())
        {
            let dx = (cx - sx).abs();
            let dy = (cy - sy).abs();
            if dx > self.cfg.physical_takeover_cursor_delta_px
                || dy > self.cfg.physical_takeover_cursor_delta_px
            {
                let msg = format!(
                    "physical cursor moved from ({sx},{sy}) to ({cx},{cy})"
                );
                self.pause(backend, "physical_user", &msg);
                return Err(SafetyError::PhysicalTakeoverDetected(msg));
            }
        }

        if let Some(age_ms) = backend.last_physical_input_age_ms() {
            if age_ms <= 80 && matches!(self.state, SessionState::Executing | SessionState::Verifying) {
                let msg = format!("physical input activity {age_ms}ms ago");
                self.pause(backend, "physical_user", &msg);
                return Err(SafetyError::PhysicalTakeoverDetected(msg));
            }
        }
        Ok(())
    }

    pub fn is_destructive_action(&self, action: &DesktopAction, explicit: bool) -> Option<String> {
        if explicit {
            return Some("action explicitly flagged destructive".to_string());
        }
        match action {
            DesktopAction::KeyCombo { keys } => {
                let lower: Vec<String> = keys.iter().map(|k| k.to_ascii_lowercase()).collect();
                if (lower.contains(&"alt".to_string()) && lower.contains(&"f4".to_string()))
                    || ((lower.contains(&"cmd".to_string()) || lower.contains(&"super".to_string()))
                        && lower.contains(&"q".to_string()))
                    || (lower.contains(&"shift".to_string())
                        && (lower.contains(&"delete".to_string()) || lower.contains(&"del".to_string())))
                    || (lower.contains(&"ctrl".to_string())
                        && lower.contains(&"alt".to_string())
                        && (lower.contains(&"delete".to_string()) || lower.contains(&"del".to_string())))
                {
                    return Some(format!("destructive key combination: {}", keys.join("+")));
                }
                None
            }
            DesktopAction::TypeText { text } => {
                let lower = text.to_ascii_lowercase();
                for pat in ["rm -rf", "format ", "drop table", "del /f", "shutdown ", "mkfs"] {
                    if lower.contains(pat) {
                        return Some(format!("destructive command text detected (`{pat}`)"));
                    }
                }
                None
            }
            DesktopAction::SwitchApp { title_contains } => {
                if self.is_sensitive_title(title_contains) {
                    return Some(format!("targets sensitive app `{title_contains}`"));
                }
                None
            }
            _ => None,
        }
    }

    fn is_sensitive_title(&self, title: &str) -> bool {
        let lower = title.to_ascii_lowercase();
        self.privacy
            .blocked_apps
            .iter()
            .any(|app| {
                let a = app.trim().to_ascii_lowercase();
                !a.is_empty() && lower.contains(&a)
            })
    }

    fn validate_sensitive_foreground(&self, fg: Option<&WindowInfo>) -> Result<(), SafetyError> {
        if let Some(w) = fg {
            if self.is_sensitive_title(&w.title) {
                return Err(SafetyError::SensitiveAppBlocked(w.title.clone()));
            }
        }
        Ok(())
    }

    fn validate_coordinates_and_geometry(
        &self,
        action: &DesktopAction,
        ctx: &ActionExecutionContext,
        fg: Option<&WindowInfo>,
    ) -> Result<(), SafetyError> {
        let has_coords = action.coordinates().is_some();
        if has_coords {
            let frame_id = ctx.reference_frame_id.ok_or_else(|| {
                SafetyError::StaleCoordinates(
                    "coordinate action requires reference_frame_id from desktop_observe".to_string(),
                )
            })?;
            let frame = self.last_frame.as_ref().ok_or_else(|| {
                SafetyError::StaleCoordinates("no observed desktop frame available".to_string())
            })?;
            if frame.frame_id != frame_id {
                return Err(SafetyError::StaleCoordinates(format!(
                    "reference frame {frame_id} superseded by {}",
                    frame.frame_id
                )));
            }
            let age = now_ms().saturating_sub(frame.captured_at_ms);
            if age > self.cfg.max_frame_age_ms {
                return Err(SafetyError::StaleCoordinates(format!(
                    "frame {frame_id} is {age}ms old (max {}ms)",
                    self.cfg.max_frame_age_ms
                )));
            }
        }

        if self.cfg.require_window_geometry_match {
            if let Some(expected_rect) = ctx.expected_window_rect {
                let current = fg.ok_or_else(|| {
                    SafetyError::WindowGeometryChanged("foreground window disappeared".to_string())
                })?;
                if let Some(exp_id) = ctx.expected_window_id {
                    if current.id != exp_id {
                        return Err(SafetyError::WindowGeometryChanged(format!(
                            "foreground window changed from {exp_id} to {}",
                            current.id
                        )));
                    }
                }
                if current.rect != expected_rect {
                    return Err(SafetyError::WindowGeometryChanged(format!(
                        "foreground window moved/resized from {:?} to {:?}",
                        expected_rect, current.rect
                    )));
                }
            }
        }
        Ok(())
    }

    pub fn execute_guarded(
        &mut self,
        backend: &dyn DesktopBackend,
        action: DesktopAction,
        ctx: &ActionExecutionContext,
        approval: Option<&PhysicalApprovalToken>,
    ) -> Result<SessionState, SafetyError> {
        // 1. Check lease ownership
        if let Some(lease) = &self.active_lease {
            if lease.owner_agent_id != ctx.agent_id {
                return Err(SafetyError::LeaseConflict {
                    owner: lease.owner_agent_id.clone(),
                    requester: ctx.agent_id.clone(),
                });
            }
        }

        // 2. Check halted states
        match self.state {
            SessionState::Stopped => {
                return Err(SafetyError::EmergencyStopActive(
                    self.last_stop_reason
                        .clone()
                        .unwrap_or_else(|| "stopped".to_string()),
                ));
            }
            SessionState::Paused | SessionState::Failed => {
                return Err(SafetyError::SessionHalted(self.state));
            }
            SessionState::Reviewing => {
                let pending = self.pending_confirmation.clone().ok_or_else(|| {
                    SafetyError::PhysicalConfirmationRequired(
                        "missing pending confirmation".to_string(),
                    )
                })?;
                let tok = approval.ok_or_else(|| {
                    SafetyError::PhysicalConfirmationRequired(pending.summary.clone())
                })?;
                if tok.ticket_id() != pending.ticket_id {
                    return Err(SafetyError::InvalidConfirmationTicket(tok.ticket_id()));
                }
                if pending.action != action {
                    return Err(SafetyError::PhysicalConfirmationRequired(
                        "approved ticket does not match requested action".to_string(),
                    ));
                }
            }
            _ => {}
        }

        // 3. Action budget check
        if self.actions_executed >= self.cfg.max_actions_per_session {
            return Err(SafetyError::ActionLimitExceeded(
                self.cfg.max_actions_per_session,
            ));
        }

        // 4. Physical takeover / Escape check
        self.check_physical_takeover(backend)?;

        // 5. Sensitive app check
        let fg = backend.foreground_window();
        self.validate_sensitive_foreground(fg.as_ref())?;

        // 6. Stale coordinates & window geometry validation
        self.validate_coordinates_and_geometry(&action, ctx, fg.as_ref())?;

        // 7. Destructive action gate -> REVIEWING
        if self.state != SessionState::Reviewing {
            if let Some(reason) = self.is_destructive_action(&action, ctx.explicit_destructive) {
                let ticket_id = self.next_ticket_id;
                self.next_ticket_id += 1;
                let summary = format!("{}: {}", action.kind_name(), reason);
                self.pending_confirmation = Some(PendingConfirmation {
                    ticket_id,
                    requested_by: ctx.agent_id.clone(),
                    summary: summary.clone(),
                    reason,
                    action,
                    created_at_ms: now_ms(),
                });
                self.state = SessionState::Reviewing;
                self.record_audit(&ctx.agent_id, "reviewing_required", summary.clone());
                return Err(SafetyError::PhysicalConfirmationRequired(summary));
            }
        } else {
            // Consumed physical approval token
            self.pending_confirmation = None;
        }

        // 8. Execute -> Verify -> Idle
        self.state = SessionState::Executing;
        self.record_audit(&ctx.agent_id, "executing", action.kind_name());

        if let Err(err) = backend.execute_action(&action) {
            let _ = backend.release_all_inputs();
            self.state = SessionState::Failed;
            self.record_audit(&ctx.agent_id, "execution_failed", err.to_string());
            return Err(SafetyError::SessionHalted(SessionState::Failed));
        }

        if let Ok(pos) = backend.cursor_position() {
            self.last_synthetic_cursor = Some(pos);
        }
        self.actions_executed += 1;
        self.state = SessionState::Verifying;
        self.record_audit(&ctx.agent_id, "verifying", action.kind_name());

        self.state = SessionState::Idle;
        Ok(SessionState::Idle)
    }

    pub fn deny_pending_confirmation(&mut self, actor: &str) {
        if let Some(p) = self.pending_confirmation.take() {
            self.state = SessionState::Paused;
            self.record_audit(actor, "confirmation_denied", p.summary);
        }
    }

    pub fn pending_confirmation(&self) -> Option<&PendingConfirmation> {
        self.pending_confirmation.as_ref()
    }
}
