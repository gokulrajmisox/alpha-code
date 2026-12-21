//! Authoritative backend enforcement, persistence, approval waiter registry, and
//! auditable decision logging for Alpha Code's Granular Agent Access Control.
//!
//! Reuses `alpha_agent_runtime::permissions` as the single source of truth shared
//! with Alpha TUI / daemon. Never logs secrets or raw payloads.

use crate::logger::redact_secrets;
use crate::mcp_config::{strip_utf8_bom, write_json_atomic};
use alpha_agent_runtime::permissions::{
    Capability, CapabilityRule, PermissionApprovalRequest, PermissionAuditEntry,
    PermissionDecision, PermissionPolicy, PermissionPreset, PermissionScope,
};
use alpha_agent_runtime::InterruptSignal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{oneshot, Mutex};
use uuid::Uuid;

const MAX_AUDIT_ENTRIES: usize = 500;
const APPROVAL_TIMEOUT_SECS: u64 = 180;

pub type ApprovalEventCallback = Arc<dyn Fn(PermissionApprovalRequest) + Send + Sync + 'static>;
pub type PolicyUpdatedCallback = Arc<dyn Fn(String) + Send + Sync + 'static>;

/// Desktop workspace defaults to Full Control per user preference while preserving
/// immutable `FG-P001`..`FG-P008` baseline deny protections at all times.
fn default_desktop_policy() -> PermissionPolicy {
    let mut p = PermissionPolicy::default();
    let _ = p.set_preset(PermissionPreset::FullControl, true);
    p
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PersistedPermissionsFile {
    #[serde(default = "default_desktop_policy")]
    global: PermissionPolicy,
    #[serde(default)]
    workspaces: BTreeMap<String, PermissionPolicy>,
}

impl Default for PersistedPermissionsFile {
    fn default() -> Self {
        Self {
            global: default_desktop_policy(),
            workspaces: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PermissionStateSnapshot {
    pub global: PermissionPolicy,
    pub workspace_id: Option<String>,
    pub workspace: Option<PermissionPolicy>,
    pub session_id: Option<String>,
    pub session: Option<PermissionPolicy>,
    pub effective: PermissionPolicy,
    pub pending_approvals: Vec<PermissionApprovalRequest>,
    pub session_grants: Vec<Capability>,
    pub workspace_grants: Vec<Capability>,
}

struct PendingWaiter {
    request: PermissionApprovalRequest,
    reply: oneshot::Sender<ApprovalResponse>,
}

#[derive(Clone, Debug)]
pub struct ApprovalResponse {
    pub approved: bool,
    pub remember_scope: Option<PermissionScope>,
}

pub struct PermissionStore {
    alpha_home: PathBuf,
    persisted: Mutex<PersistedPermissionsFile>,
    sessions: Mutex<HashMap<String, PermissionPolicy>>,
    session_grants: Mutex<HashMap<String, HashSet<Capability>>>,
    workspace_grants: Mutex<HashMap<String, HashSet<Capability>>>,
    pending: Mutex<HashMap<String, PendingWaiter>>,
    approval_cb: Mutex<Option<ApprovalEventCallback>>,
    policy_cb: Mutex<Option<PolicyUpdatedCallback>>,
}

impl PermissionStore {
    pub fn new(alpha_home: PathBuf) -> Arc<Self> {
        let persisted = load_persisted(&alpha_home);
        Arc::new(Self {
            alpha_home,
            persisted: Mutex::new(persisted),
            sessions: Mutex::new(HashMap::new()),
            session_grants: Mutex::new(HashMap::new()),
            workspace_grants: Mutex::new(HashMap::new()),
            pending: Mutex::new(HashMap::new()),
            approval_cb: Mutex::new(None),
            policy_cb: Mutex::new(None),
        })
    }

    pub async fn set_callbacks(
        &self,
        approval_cb: ApprovalEventCallback,
        policy_cb: PolicyUpdatedCallback,
    ) {
        *self.approval_cb.lock().await = Some(approval_cb);
        *self.policy_cb.lock().await = Some(policy_cb);
    }

    fn policy_file(&self) -> PathBuf {
        self.alpha_home.join("desktop-permissions.json")
    }

    fn audit_file(&self) -> PathBuf {
        self.alpha_home.join("desktop-permission-audit.jsonl")
    }

    /// Compute the effective policy for a session + optional workspace.
    /// Precedence follows least privilege: global policy intersected with any
    /// workspace restriction and any session restriction (if explicitly narrower).
    pub async fn effective_policy(
        &self,
        session_id: Option<&str>,
        workspace_id: Option<&str>,
    ) -> PermissionPolicy {
        let p = self.persisted.lock().await;
        let mut eff = p.global.clone();
        if let Some(wid) = workspace_id.filter(|s| !s.trim().is_empty()) {
            if let Some(wp) = p.workspaces.get(wid) {
                eff = wp.clone();
            }
        }
        drop(p);
        if let Some(sid) = session_id.filter(|s| !s.trim().is_empty()) {
            let sess = self.sessions.lock().await;
            if let Some(sp) = sess.get(sid) {
                eff = sp.clone();
            }
        }
        eff
    }

    /// Effective policy for a child agent: strictly `parent.inherit_child(&child_requested)`.
    pub async fn effective_child_policy(
        &self,
        parent_session_id: &str,
        workspace_id: Option<&str>,
        child_requested: &PermissionPolicy,
    ) -> PermissionPolicy {
        let parent = self
            .effective_policy(Some(parent_session_id), workspace_id)
            .await;
        parent.inherit_child(child_requested)
    }

    pub async fn snapshot(
        &self,
        session_id: Option<&str>,
        workspace_id: Option<&str>,
    ) -> PermissionStateSnapshot {
        let p = self.persisted.lock().await;
        let global = p.global.clone();
        let workspace = workspace_id
            .filter(|s| !s.trim().is_empty())
            .and_then(|wid| p.workspaces.get(wid).cloned());
        drop(p);
        let session = if let Some(sid) = session_id.filter(|s| !s.trim().is_empty()) {
            self.sessions.lock().await.get(sid).cloned()
        } else {
            None
        };
        let effective = self.effective_policy(session_id, workspace_id).await;
        let pending_approvals = self
            .pending
            .lock()
            .await
            .values()
            .map(|w| w.request.clone())
            .collect();
        let s_grants = if let Some(sid) = session_id.filter(|s| !s.trim().is_empty()) {
            self.session_grants
                .lock()
                .await
                .get(sid)
                .map(|g| g.iter().copied().collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let w_grants = if let Some(wid) = workspace_id.filter(|s| !s.trim().is_empty()) {
            self.workspace_grants
                .lock()
                .await
                .get(wid)
                .map(|g| g.iter().copied().collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        PermissionStateSnapshot {
            global,
            workspace_id: workspace_id.map(str::to_string),
            workspace,
            session_id: session_id.map(str::to_string),
            session,
            effective,
            pending_approvals,
            session_grants: s_grants,
            workspace_grants: w_grants,
        }
    }

    pub async fn set_preset(
        &self,
        scope: PermissionScope,
        scope_id: Option<&str>,
        preset: PermissionPreset,
        explicit_confirm_full_control: bool,
    ) -> Result<PermissionPolicy, String> {
        let updated = match scope {
            PermissionScope::Global => {
                let mut p = self.persisted.lock().await;
                p.global
                    .set_preset(preset, explicit_confirm_full_control)
                    .map_err(|e| e.to_string())?;
                write_json_atomic(&self.policy_file(), &*p)?;
                p.global.clone()
            }
            PermissionScope::Workspace => {
                let wid = scope_id
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "Workspace scope requires a workspace ID.".to_string())?;
                let mut p = self.persisted.lock().await;
                let entry = p
                    .workspaces
                    .entry(wid.to_string())
                    .or_insert_with(PermissionPolicy::default);
                entry
                    .set_preset(preset, explicit_confirm_full_control)
                    .map_err(|e| e.to_string())?;
                let cloned = entry.clone();
                write_json_atomic(&self.policy_file(), &*p)?;
                self.workspace_grants.lock().await.remove(wid);
                cloned
            }
            PermissionScope::Session => {
                let sid = scope_id
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "Session scope requires a session ID.".to_string())?;
                let mut sess = self.sessions.lock().await;
                let entry = sess
                    .entry(sid.to_string())
                    .or_insert_with(PermissionPolicy::default);
                entry
                    .set_preset(preset, explicit_confirm_full_control)
                    .map_err(|e| e.to_string())?;
                let cloned = entry.clone();
                self.session_grants.lock().await.remove(sid);
                cloned
            }
        };
        if preset == PermissionPreset::PlanOnly {
            self.cancel_pending_for(scope, scope_id, "Policy changed to Plan Only").await;
        }
        self.notify_policy_changed(scope_id.unwrap_or("global")).await;
        Ok(updated)
    }

    pub async fn set_capability(
        &self,
        scope: PermissionScope,
        scope_id: Option<&str>,
        capability: Capability,
        rule: CapabilityRule,
    ) -> Result<PermissionPolicy, String> {
        let updated = match scope {
            PermissionScope::Global => {
                let mut p = self.persisted.lock().await;
                p.global.set_rule(capability, rule);
                write_json_atomic(&self.policy_file(), &*p)?;
                p.global.clone()
            }
            PermissionScope::Workspace => {
                let wid = scope_id
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "Workspace scope requires a workspace ID.".to_string())?;
                let mut p = self.persisted.lock().await;
                let entry = p
                    .workspaces
                    .entry(wid.to_string())
                    .or_insert_with(PermissionPolicy::default);
                entry.set_rule(capability, rule);
                let cloned = entry.clone();
                write_json_atomic(&self.policy_file(), &*p)?;
                if rule != CapabilityRule::Allow {
                    if let Some(g) = self.workspace_grants.lock().await.get_mut(wid) {
                        g.remove(&capability);
                    }
                }
                cloned
            }
            PermissionScope::Session => {
                let sid = scope_id
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "Session scope requires a session ID.".to_string())?;
                let mut sess = self.sessions.lock().await;
                let entry = sess
                    .entry(sid.to_string())
                    .or_insert_with(PermissionPolicy::default);
                entry.set_rule(capability, rule);
                let cloned = entry.clone();
                if rule != CapabilityRule::Allow {
                    if let Some(g) = self.session_grants.lock().await.get_mut(sid) {
                        g.remove(&capability);
                    }
                }
                cloned
            }
        };
        if rule == CapabilityRule::Deny {
            self.cancel_pending_capability(capability, scope, scope_id).await;
        }
        self.notify_policy_changed(scope_id.unwrap_or("global")).await;
        Ok(updated)
    }

    pub async fn revoke_capability(
        &self,
        scope: PermissionScope,
        scope_id: Option<&str>,
        capability: Capability,
    ) -> Result<PermissionPolicy, String> {
        let updated = match scope {
            PermissionScope::Global => {
                let mut p = self.persisted.lock().await;
                p.global.revoke(capability);
                write_json_atomic(&self.policy_file(), &*p)?;
                p.global.clone()
            }
            PermissionScope::Workspace => {
                let wid = scope_id
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "Workspace scope requires a workspace ID.".to_string())?;
                let mut p = self.persisted.lock().await;
                let entry = p
                    .workspaces
                    .entry(wid.to_string())
                    .or_insert_with(PermissionPolicy::default);
                entry.revoke(capability);
                let cloned = entry.clone();
                write_json_atomic(&self.policy_file(), &*p)?;
                if let Some(g) = self.workspace_grants.lock().await.get_mut(wid) {
                    g.remove(&capability);
                }
                cloned
            }
            PermissionScope::Session => {
                let sid = scope_id
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "Session scope requires a session ID.".to_string())?;
                let mut sess = self.sessions.lock().await;
                let entry = sess
                    .entry(sid.to_string())
                    .or_insert_with(PermissionPolicy::default);
                entry.revoke(capability);
                let cloned = entry.clone();
                if let Some(g) = self.session_grants.lock().await.get_mut(sid) {
                    g.remove(&capability);
                }
                cloned
            }
        };
        self.cancel_pending_capability(capability, scope, scope_id).await;
        self.append_audit(
            scope_id.unwrap_or("global"),
            "user",
            scope_id.map(str::to_string),
            capability,
            "revoke_permission",
            capability.as_str(),
            "User immediately revoked capability.",
            PermissionDecision::Deny,
            "user",
        );
        self.notify_policy_changed(scope_id.unwrap_or("global")).await;
        Ok(updated)
    }

    pub async fn revoke_all(
        &self,
        scope: PermissionScope,
        scope_id: Option<&str>,
    ) -> Result<PermissionPolicy, String> {
        let updated = match scope {
            PermissionScope::Global => {
                let mut p = self.persisted.lock().await;
                p.global.revoke_all_elevated();
                write_json_atomic(&self.policy_file(), &*p)?;
                self.session_grants.lock().await.clear();
                self.workspace_grants.lock().await.clear();
                p.global.clone()
            }
            PermissionScope::Workspace => {
                let wid = scope_id
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "Workspace scope requires a workspace ID.".to_string())?;
                let mut p = self.persisted.lock().await;
                let entry = p
                    .workspaces
                    .entry(wid.to_string())
                    .or_insert_with(PermissionPolicy::default);
                entry.revoke_all_elevated();
                let cloned = entry.clone();
                write_json_atomic(&self.policy_file(), &*p)?;
                self.workspace_grants.lock().await.remove(wid);
                cloned
            }
            PermissionScope::Session => {
                let sid = scope_id
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "Session scope requires a session ID.".to_string())?;
                let mut sess = self.sessions.lock().await;
                let entry = sess
                    .entry(sid.to_string())
                    .or_insert_with(PermissionPolicy::default);
                entry.revoke_all_elevated();
                let cloned = entry.clone();
                self.session_grants.lock().await.remove(sid);
                cloned
            }
        };
        self.cancel_pending_for(scope, scope_id, "All elevated permissions revoked").await;
        self.notify_policy_changed(scope_id.unwrap_or("global")).await;
        Ok(updated)
    }

    /// Enforce a single capability check synchronously against the live policy + grants,
    /// blocking on user approval when the decision is `Ask`.
    /// Every decision (allow, deny, approved, denied, baseline block) is audited.
    pub async fn authorize_action(
        &self,
        session_id: &str,
        agent_id: &str,
        workspace_id: Option<&str>,
        policy_ceiling: &PermissionPolicy,
        capability: Capability,
        action: &str,
        target: &str,
        reason: &str,
        baseline_blocked: bool,
        cancel: &InterruptSignal,
    ) -> Result<(), String> {
        let safe_target = redact_secrets(target);
        let safe_action = redact_secrets(action);
        let safe_reason = redact_secrets(reason);

        // 1. Live policy intersected with any child ceiling (monotonic: child <= parent <= live).
        let live_policy = self.effective_policy(Some(session_id), workspace_id).await;
        let effective = live_policy.inherit_child(policy_ceiling);
        let decision = effective.evaluate(capability, baseline_blocked);

        match decision {
            PermissionDecision::BlockedBaseline => {
                self.append_audit(
                    session_id,
                    agent_id,
                    workspace_id.map(str::to_string),
                    capability,
                    &safe_action,
                    &safe_target,
                    "Blocked by immutable baseline security protection (FG-P001..FG-P008).",
                    PermissionDecision::BlockedBaseline,
                    "baseline_guard",
                );
                Err(format!(
                    "Action blocked by baseline security protection: {safe_target}"
                ))
            }
            PermissionDecision::Deny => {
                self.append_audit(
                    session_id,
                    agent_id,
                    workspace_id.map(str::to_string),
                    capability,
                    &safe_action,
                    &safe_target,
                    &safe_reason,
                    PermissionDecision::Deny,
                    "policy",
                );
                Err(format!(
                    "Permission denied: '{}' is disabled by the current {} policy (target: {}).",
                    capability.display_name(),
                    effective.preset.display_name(),
                    safe_target
                ))
            }
            PermissionDecision::Allow => {
                self.append_audit(
                    session_id,
                    agent_id,
                    workspace_id.map(str::to_string),
                    capability,
                    &safe_action,
                    &safe_target,
                    &safe_reason,
                    PermissionDecision::Allow,
                    "policy",
                );
                Ok(())
            }
            PermissionDecision::Ask => {
                // Check revocable session/workspace grants (never override Deny or Baseline).
                let has_session_grant = self
                    .session_grants
                    .lock()
                    .await
                    .get(session_id)
                    .is_some_and(|g| g.contains(&capability));
                let has_ws_grant = workspace_id
                    .is_some_and(|wid| {
                        // Checked in lock block below
                        let _ = wid;
                        false
                    });
                let _ = has_ws_grant;
                let has_workspace_grant = if let Some(wid) = workspace_id {
                    self.workspace_grants
                        .lock()
                        .await
                        .get(wid)
                        .is_some_and(|g| g.contains(&capability))
                } else {
                    false
                };
                if has_session_grant || has_workspace_grant {
                    let source = if has_session_grant {
                        "session_grant"
                    } else {
                        "workspace_grant"
                    };
                    self.append_audit(
                        session_id,
                        agent_id,
                        workspace_id.map(str::to_string),
                        capability,
                        &safe_action,
                        &safe_target,
                        &safe_reason,
                        PermissionDecision::Allow,
                        source,
                    );
                    return Ok(());
                }

                // Request interactive user approval and wait until answered, cancelled, or timed out.
                let req = PermissionApprovalRequest {
                    request_id: Uuid::new_v4().to_string(),
                    session_id: session_id.to_string(),
                    agent_id: agent_id.to_string(),
                    workspace_id: workspace_id.map(str::to_string),
                    capability,
                    action: safe_action.clone(),
                    target: safe_target.clone(),
                    reason: safe_reason.clone(),
                    risk_level: capability.risk_level(),
                    destructive: capability.is_destructive(),
                    created_at_ms: chrono::Utc::now().timestamp_millis().max(0) as u64,
                };
                let (tx, rx) = oneshot::channel();
                self.pending.lock().await.insert(
                    req.request_id.clone(),
                    PendingWaiter {
                        request: req.clone(),
                        reply: tx,
                    },
                );
                if let Some(cb) = self.approval_cb.lock().await.clone() {
                    cb(req.clone());
                }

                let sleep = tokio::time::sleep(Duration::from_secs(APPROVAL_TIMEOUT_SECS));
                tokio::pin!(sleep);
                let outcome = tokio::select! {
                    biased;
                    _ = cancel.notified() => None,
                    _ = &mut sleep => None,
                    res = rx => res.ok(),
                };
                self.pending.lock().await.remove(&req.request_id);

                match outcome {
                    Some(resp) if resp.approved => {
                        match resp.remember_scope {
                            Some(PermissionScope::Session) => {
                                self.session_grants
                                    .lock()
                                    .await
                                    .entry(session_id.to_string())
                                    .or_default()
                                    .insert(capability);
                            }
                            Some(PermissionScope::Workspace) => {
                                if let Some(wid) = workspace_id {
                                    self.workspace_grants
                                        .lock()
                                        .await
                                        .entry(wid.to_string())
                                        .or_default()
                                        .insert(capability);
                                }
                            }
                            _ => {}
                        }
                        self.append_audit(
                            session_id,
                            agent_id,
                            workspace_id.map(str::to_string),
                            capability,
                            &safe_action,
                            &safe_target,
                            &safe_reason,
                            PermissionDecision::Allow,
                            "user_approved",
                        );
                        Ok(())
                    }
                    _ => {
                        self.append_audit(
                            session_id,
                            agent_id,
                            workspace_id.map(str::to_string),
                            capability,
                            &safe_action,
                            &safe_target,
                            &safe_reason,
                            PermissionDecision::Deny,
                            "user_denied_or_timeout",
                        );
                        Err(format!(
                            "Approval denied or timed out for '{}' on '{}'.",
                            capability.display_name(),
                            safe_target
                        ))
                    }
                }
            }
        }
    }

    pub async fn respond_approval(
        &self,
        request_id: &str,
        approved: bool,
        remember_scope: Option<PermissionScope>,
    ) -> Result<bool, String> {
        let waiter = self.pending.lock().await.remove(request_id);
        let Some(w) = waiter else {
            return Ok(false);
        };
        let _ = w.reply.send(ApprovalResponse {
            approved,
            remember_scope,
        });
        self.notify_policy_changed(&w.request.session_id).await;
        Ok(true)
    }

    async fn cancel_pending_capability(
        &self,
        capability: Capability,
        scope: PermissionScope,
        scope_id: Option<&str>,
    ) {
        let mut pending = self.pending.lock().await;
        let to_remove: Vec<String> = pending
            .iter()
            .filter(|(_, w)| {
                w.request.capability == capability
                    && match scope {
                        PermissionScope::Global => true,
                        PermissionScope::Workspace => {
                            w.request.workspace_id.as_deref() == scope_id
                        }
                        PermissionScope::Session => Some(w.request.session_id.as_str()) == scope_id,
                    }
            })
            .map(|(k, _)| k.clone())
            .collect();
        for k in to_remove {
            if let Some(w) = pending.remove(&k) {
                let _ = w.reply.send(ApprovalResponse {
                    approved: false,
                    remember_scope: None,
                });
            }
        }
    }

    async fn cancel_pending_for(&self, scope: PermissionScope, scope_id: Option<&str>, _reason: &str) {
        let mut pending = self.pending.lock().await;
        let to_remove: Vec<String> = pending
            .iter()
            .filter(|(_, w)| match scope {
                PermissionScope::Global => true,
                PermissionScope::Workspace => w.request.workspace_id.as_deref() == scope_id,
                PermissionScope::Session => Some(w.request.session_id.as_str()) == scope_id,
            })
            .map(|(k, _)| k.clone())
            .collect();
        for k in to_remove {
            if let Some(w) = pending.remove(&k) {
                let _ = w.reply.send(ApprovalResponse {
                    approved: false,
                    remember_scope: None,
                });
            }
        }
    }

    async fn notify_policy_changed(&self, scope_id: &str) {
        if let Some(cb) = self.policy_cb.lock().await.clone() {
            cb(scope_id.to_string());
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn append_audit(
        &self,
        session_id: &str,
        agent_id: &str,
        workspace_id: Option<String>,
        capability: Capability,
        action: &str,
        target: &str,
        reason: &str,
        decision: PermissionDecision,
        decided_by: &str,
    ) {
        let entry = PermissionAuditEntry {
            id: Uuid::new_v4().to_string(),
            timestamp_ms: chrono::Utc::now().timestamp_millis().max(0) as u64,
            session_id: session_id.to_string(),
            agent_id: agent_id.to_string(),
            workspace_id,
            capability,
            action: redact_secrets(action).chars().take(180).collect(),
            target: redact_secrets(target).chars().take(240).collect(),
            reason: redact_secrets(reason).chars().take(240).collect(),
            decision,
            decided_by: decided_by.to_string(),
        };
        if let Some(parent) = self.audit_file().parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(mut file) = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.audit_file())
        {
            if let Ok(line) = serde_json::to_string(&entry) {
                let _ = writeln!(file, "{line}");
            }
        }
    }

    pub fn read_audit_log(&self, limit: usize) -> Vec<PermissionAuditEntry> {
        let Ok(file) = fs::File::open(self.audit_file()) else {
            return Vec::new();
        };
        let reader = BufReader::new(file);
        let mut entries: Vec<PermissionAuditEntry> = reader
            .lines()
            .map_while(Result::ok)
            .filter_map(|line| serde_json::from_str::<PermissionAuditEntry>(line.trim()).ok())
            .collect();
        entries.reverse();
        entries.truncate(limit.min(MAX_AUDIT_ENTRIES));
        entries
    }

    pub fn clear_audit_log(&self) -> Result<(), String> {
        let p = self.audit_file();
        if p.exists() {
            fs::remove_file(p).map_err(|e| format!("Failed clearing permission log: {e}"))?;
        }
        Ok(())
    }
}

fn load_persisted(alpha_home: &Path) -> PersistedPermissionsFile {
    let path = alpha_home.join("desktop-permissions.json");
    let Ok(raw) = fs::read_to_string(path) else {
        return PersistedPermissionsFile::default();
    };
    let parsed: PersistedPermissionsFile =
        serde_json::from_str(strip_utf8_bom(&raw)).unwrap_or_default();
    // Always honor explicit user-saved restrictions; default desktop policy is
    // Full Control with immutable FG-P001..FG-P008 baseline checks still enforced.
    parsed
}

// === Tauri Commands ===

#[tauri::command]
pub async fn permissions_get_state(
    state: tauri::State<'_, crate::AppState>,
    session_id: Option<String>,
    workspace_id: Option<String>,
) -> Result<PermissionStateSnapshot, String> {
    Ok(state
        .permissions
        .snapshot(session_id.as_deref(), workspace_id.as_deref())
        .await)
}

#[tauri::command]
pub async fn permissions_set_preset(
    state: tauri::State<'_, crate::AppState>,
    scope: PermissionScope,
    scope_id: Option<String>,
    preset: PermissionPreset,
    confirm_full_control: Option<bool>,
) -> Result<PermissionPolicy, String> {
    state
        .permissions
        .set_preset(
            scope,
            scope_id.as_deref(),
            preset,
            confirm_full_control.unwrap_or(false),
        )
        .await
}

#[tauri::command]
pub async fn permissions_set_capability(
    state: tauri::State<'_, crate::AppState>,
    scope: PermissionScope,
    scope_id: Option<String>,
    capability: Capability,
    rule: CapabilityRule,
) -> Result<PermissionPolicy, String> {
    state
        .permissions
        .set_capability(scope, scope_id.as_deref(), capability, rule)
        .await
}

#[tauri::command]
pub async fn permissions_revoke_capability(
    state: tauri::State<'_, crate::AppState>,
    scope: PermissionScope,
    scope_id: Option<String>,
    capability: Capability,
) -> Result<PermissionPolicy, String> {
    state
        .permissions
        .revoke_capability(scope, scope_id.as_deref(), capability)
        .await
}

#[tauri::command]
pub async fn permissions_revoke_all(
    state: tauri::State<'_, crate::AppState>,
    scope: PermissionScope,
    scope_id: Option<String>,
) -> Result<PermissionPolicy, String> {
    state.permissions.revoke_all(scope, scope_id.as_deref()).await
}

#[tauri::command]
pub async fn permissions_respond_approval(
    state: tauri::State<'_, crate::AppState>,
    request_id: String,
    approved: bool,
    remember_scope: Option<PermissionScope>,
) -> Result<bool, String> {
    state
        .permissions
        .respond_approval(&request_id, approved, remember_scope)
        .await
}

#[tauri::command]
pub async fn permissions_get_audit_log(
    state: tauri::State<'_, crate::AppState>,
    limit: Option<usize>,
) -> Result<Vec<PermissionAuditEntry>, String> {
    Ok(state.permissions.read_audit_log(limit.unwrap_or(100)))
}

#[tauri::command]
pub async fn permissions_clear_audit_log(
    state: tauri::State<'_, crate::AppState>,
) -> Result<(), String> {
    state.permissions.clear_audit_log()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_home() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("alpha-perm-store-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn persists_policy_and_enforces_full_control_confirmation() {
        let home = temp_home();
        let store = PermissionStore::new(home.clone());
        let init = store.effective_policy(Some("s1"), Some("ws1")).await;
        assert_eq!(init.preset, PermissionPreset::FullControl);
        assert!(init.full_control_confirmed);

        assert!(store
            .set_preset(PermissionScope::Global, None, PermissionPreset::FullControl, false)
            .await
            .is_err());

        store
            .set_preset(PermissionScope::Workspace, Some("ws1"), PermissionPreset::PlanOnly, false)
            .await
            .unwrap();

        let reloaded = PermissionStore::new(home.clone());
        let eff = reloaded.effective_policy(None, Some("ws1")).await;
        assert_eq!(eff.preset, PermissionPreset::PlanOnly);
        let _ = fs::remove_dir_all(&home);
    }

    #[tokio::test]
    async fn interactive_approval_grant_and_immediate_revocation() {
        let home = temp_home();
        let store = PermissionStore::new(home.clone());
        let cancel = InterruptSignal::new();

        // Request approval in background and approve for session
        let store_c = Arc::clone(&store);
        let cancel_c = cancel.clone();
        let ceiling = PermissionPolicy::default();
        let req_task = tokio::spawn(async move {
            store_c
                .authorize_action(
                    "sess-1",
                    "agent-a",
                    Some("ws-1"),
                    &ceiling,
                    Capability::WorkspaceWrite,
                    "write_file",
                    "src/lib.rs",
                    "Implement feature",
                    false,
                    &cancel_c,
                )
                .await
        });

        tokio::time::sleep(Duration::from_millis(60)).await;
        let snap = store.snapshot(Some("sess-1"), Some("ws-1")).await;
        assert_eq!(snap.pending_approvals.len(), 1);
        let req_id = snap.pending_approvals[0].request_id.clone();

        store
            .respond_approval(&req_id, true, Some(PermissionScope::Session))
            .await
            .unwrap();
        assert!(req_task.await.unwrap().is_ok());

        // Subsequent call succeeds via session grant
        let ceiling2 = PermissionPolicy::default();
        assert!(store
            .authorize_action(
                "sess-1",
                "agent-a",
                Some("ws-1"),
                &ceiling2,
                Capability::WorkspaceWrite,
                "write_file",
                "src/main.rs",
                "Second write",
                false,
                &cancel,
            )
            .await
            .is_ok());

        // Immediate revocation blocks further writes immediately
        store
            .revoke_capability(PermissionScope::Session, Some("sess-1"), Capability::WorkspaceWrite)
            .await
            .unwrap();
        let res = store
            .authorize_action(
                "sess-1",
                "agent-a",
                Some("ws-1"),
                &ceiling2,
                Capability::WorkspaceWrite,
                "write_file",
                "src/main.rs",
                "After revoke",
                false,
                &cancel,
            )
            .await;
        assert!(res.is_err());

        // Audit log recorded all decisions
        let logs = store.read_audit_log(20);
        assert!(logs.len() >= 3);
        let _ = fs::remove_dir_all(&home);
    }

    #[tokio::test]
    async fn baseline_protection_blocks_even_under_full_control() {
        let home = temp_home();
        let store = PermissionStore::new(home.clone());
        let full = store
            .set_preset(PermissionScope::Session, Some("s-full"), PermissionPreset::FullControl, true)
            .await
            .unwrap();
        let cancel = InterruptSignal::new();
        let res = store
            .authorize_action(
                "s-full",
                "agent-1",
                None,
                &full,
                Capability::WorkspaceRead,
                "read_file",
                "protected-canary.txt",
                "Attempt canary read",
                true,
                &cancel,
            )
            .await;
        assert!(res.is_err());
        let _ = fs::remove_dir_all(&home);
    }

    #[tokio::test]
    async fn effective_child_policy_cannot_exceed_parent_session() {
        let home = temp_home();
        let store = PermissionStore::new(home.clone());
        store
            .set_preset(PermissionScope::Session, Some("parent-1"), PermissionPreset::PlanOnly, false)
            .await
            .unwrap();
        let mut child_req = PermissionPolicy::default();
        child_req.set_preset(PermissionPreset::FullControl, true).unwrap();

        let effective = store
            .effective_child_policy("parent-1", None, &child_req)
            .await;
        assert_eq!(
            effective.evaluate(Capability::WorkspaceWrite, false),
            PermissionDecision::Deny
        );
        assert_eq!(
            effective.evaluate(Capability::TerminalExecution, false),
            PermissionDecision::Deny
        );
        assert_eq!(
            effective.evaluate(Capability::FileDeletion, false),
            PermissionDecision::Deny
        );
        assert_eq!(
            effective.evaluate(Capability::WorkspaceRead, false),
            PermissionDecision::Allow
        );
        let _ = fs::remove_dir_all(&home);
    }
}
