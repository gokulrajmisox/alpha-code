use crate::SwarmMemberRecord;
use alpha_plan::{TaskCheckpoint, VersionedPlan, is_completed_status};
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};

const MAX_AUDIT_ENTRIES: usize = 512;
const MAX_IDEMPOTENCY_KEYS: usize = 2048;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetryPolicy {
    pub max_attempts: u32,
    pub base_delay_ms: u64,
    pub max_delay_ms: u64,
    pub backoff_multiplier: u32,
    pub jitter_ms: u64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            base_delay_ms: 1_000,
            max_delay_ms: 60_000,
            backoff_multiplier: 2,
            jitter_ms: 250,
        }
    }
}

impl RetryPolicy {
    pub fn compute_backoff_delay_ms(&self, attempt: u32, jitter_seed: u64) -> u64 {
        let exp = attempt.saturating_sub(1).min(16);
        let mult = u64::from(self.backoff_multiplier.max(1)).saturating_pow(exp);
        let raw = self.base_delay_ms.saturating_mul(mult);
        let capped = raw.min(self.max_delay_ms);
        let jitter = if self.jitter_ms > 0 {
            jitter_seed % (self.jitter_ms + 1)
        } else {
            0
        };
        capped.saturating_add(jitter).min(self.max_delay_ms)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeadLetterEntry {
    pub task_id: String,
    pub attempts: u32,
    pub last_error: String,
    pub last_session_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_checkpoint: Option<TaskCheckpoint>,
    pub dead_lettered_at_unix_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecoveryEventKind {
    TaskRetried,
    TaskDeadLettered,
    StaleTaskDetected,
    AgentCrashRecovered,
    AgentReplaced,
    CheckpointRestored,
    CoordinatorRecovered,
    IdempotentDispatchSkipped,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryAuditEntry {
    pub seq: u64,
    pub timestamp_unix_ms: u64,
    pub swarm_id: String,
    pub kind: RecoveryEventKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FailureRecoveryAction {
    ScheduleRetry {
        attempt: u32,
        retry_at_unix_ms: u64,
        checkpoint: Option<TaskCheckpoint>,
    },
    MovedToDeadLetter(DeadLetterEntry),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoordinatorRecoveryOutcome {
    pub new_coordinator_session_id: String,
    pub reattached_worker_ids: Vec<String>,
    pub preserved_task_assignments: Vec<String>,
    pub reclaimed_dead_worker_tasks: Vec<String>,
    pub stale_tasks_detected: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ResilienceSnapshot {
    pub dead_letter_queue: Vec<DeadLetterEntry>,
    pub audit_trail: Vec<RecoveryAuditEntry>,
    pub executed_idempotency_keys: Vec<String>,
    pub next_audit_seq: u64,
}

#[derive(Clone, Debug)]
pub struct ResilienceManager {
    swarm_id: String,
    dead_letter_queue: Vec<DeadLetterEntry>,
    audit_trail: VecDeque<RecoveryAuditEntry>,
    idempotency_ring: VecDeque<String>,
    idempotency_set: HashSet<String>,
    next_audit_seq: u64,
}

impl ResilienceManager {
    pub fn new(swarm_id: impl Into<String>) -> Self {
        Self {
            swarm_id: swarm_id.into(),
            dead_letter_queue: Vec::new(),
            audit_trail: VecDeque::new(),
            idempotency_ring: VecDeque::new(),
            idempotency_set: HashSet::new(),
            next_audit_seq: 0,
        }
    }

    fn record_audit(
        &mut self,
        kind: RecoveryEventKind,
        task_id: Option<String>,
        session_id: Option<String>,
        detail: impl Into<String>,
        now_ms: u64,
    ) {
        self.next_audit_seq += 1;
        if self.audit_trail.len() >= MAX_AUDIT_ENTRIES {
            self.audit_trail.pop_front();
        }
        self.audit_trail.push_back(RecoveryAuditEntry {
            seq: self.next_audit_seq,
            timestamp_unix_ms: now_ms,
            swarm_id: self.swarm_id.clone(),
            kind,
            task_id,
            session_id,
            detail: detail.into(),
        });
    }

    pub fn claim_idempotent_execution(
        &mut self,
        idempotency_key: &str,
        task_id: &str,
        session_id: &str,
        now_ms: u64,
    ) -> Result<(), String> {
        if self.idempotency_set.contains(idempotency_key) {
            self.record_audit(
                RecoveryEventKind::IdempotentDispatchSkipped,
                Some(task_id.to_string()),
                Some(session_id.to_string()),
                format!("Skipped duplicate execution for key '{idempotency_key}'."),
                now_ms,
            );
            return Err(format!(
                "Duplicate idempotent execution skipped for key '{idempotency_key}'."
            ));
        }

        if self.idempotency_ring.len() >= MAX_IDEMPOTENCY_KEYS
            && let Some(old) = self.idempotency_ring.pop_front()
        {
            self.idempotency_set.remove(&old);
        }
        self.idempotency_set.insert(idempotency_key.to_string());
        self.idempotency_ring.push_back(idempotency_key.to_string());
        Ok(())
    }

    pub fn handle_task_failure(
        &mut self,
        plan: &mut VersionedPlan,
        task_id: &str,
        failed_session_id: &str,
        error: &str,
        policy: &RetryPolicy,
        now_ms: u64,
    ) -> Result<FailureRecoveryAction, String> {
        let item = plan
            .items
            .iter_mut()
            .find(|i| i.id == task_id)
            .ok_or_else(|| format!("Unknown task '{task_id}'."))?;

        let progress = plan.task_progress.entry(task_id.to_string()).or_default();
        let attempt = progress.retry_count.unwrap_or(0).saturating_add(1);
        progress.retry_count = Some(attempt);
        let checkpoint = progress.latest_checkpoint.clone();

        if attempt <= policy.max_attempts {
            let delay = policy.compute_backoff_delay_ms(attempt, now_ms);
            let retry_at = now_ms.saturating_add(delay);
            progress.next_retry_after_unix_ms = Some(retry_at);
            progress.stale_since_unix_ms = None;
            item.status = "queued".to_string();
            item.assigned_to = None;
            plan.version += 1;

            self.record_audit(
                RecoveryEventKind::TaskRetried,
                Some(task_id.to_string()),
                Some(failed_session_id.to_string()),
                format!("Attempt {attempt}/{} scheduled in {delay}ms: {error}", policy.max_attempts),
                now_ms,
            );
            Ok(FailureRecoveryAction::ScheduleRetry {
                attempt,
                retry_at_unix_ms: retry_at,
                checkpoint,
            })
        } else {
            progress.dead_lettered = Some(true);
            progress.dead_letter_reason = Some(error.to_string());
            progress.next_retry_after_unix_ms = None;
            item.status = "failed".to_string();
            plan.version += 1;

            let entry = DeadLetterEntry {
                task_id: task_id.to_string(),
                attempts: attempt,
                last_error: error.to_string(),
                last_session_id: failed_session_id.to_string(),
                last_checkpoint: checkpoint,
                dead_lettered_at_unix_ms: now_ms,
            };
            self.dead_letter_queue.push(entry.clone());
            self.record_audit(
                RecoveryEventKind::TaskDeadLettered,
                Some(task_id.to_string()),
                Some(failed_session_id.to_string()),
                format!("Moved to dead-letter queue after {attempt} attempts: {error}"),
                now_ms,
            );
            Ok(FailureRecoveryAction::MovedToDeadLetter(entry))
        }
    }

    pub fn build_checkpoint_resumption_prompt(
        &mut self,
        plan: &VersionedPlan,
        task_id: &str,
        replacement_session_id: &str,
        now_ms: u64,
    ) -> Option<String> {
        let cp = plan
            .task_progress
            .get(task_id)
            .and_then(|p| p.latest_checkpoint.as_ref())?;

        self.record_audit(
            RecoveryEventKind::CheckpointRestored,
            Some(task_id.to_string()),
            Some(replacement_session_id.to_string()),
            format!("Restored checkpoint '{}' ({})", cp.checkpoint_id, cp.summary),
            now_ms,
        );

        let mut prompt = format!(
            "Resume task `{task_id}` from checkpoint `{}`:\nSummary: {}",
            cp.checkpoint_id, cp.summary
        );
        if !cp.touched_files.is_empty() {
            prompt.push_str(&format!("\nTouched files: {}", cp.touched_files.join(", ")));
        }
        if let Some(cursor) = &cp.resume_cursor {
            prompt.push_str(&format!("\nResume cursor: {cursor}"));
        }
        Some(prompt)
    }

    pub fn detect_and_mark_stale_tasks(
        &mut self,
        plan: &mut VersionedPlan,
        stale_after_ms: u64,
        now_ms: u64,
    ) -> Vec<String> {
        let mut stale = Vec::new();
        for item in &mut plan.items {
            if item.status != "running" {
                continue;
            }
            let last_activity = plan
                .task_progress
                .get(&item.id)
                .and_then(|p| p.last_heartbeat_unix_ms.or(p.started_at_unix_ms).or(p.assigned_at_unix_ms))
                .unwrap_or(0);
            if now_ms.saturating_sub(last_activity) >= stale_after_ms {
                item.status = "running_stale".to_string();
                let progress = plan.task_progress.entry(item.id.clone()).or_default();
                progress.stale_since_unix_ms.get_or_insert(now_ms);
                stale.push(item.id.clone());
            }
        }
        if !stale.is_empty() {
            plan.version += 1;
            for task_id in &stale {
                self.record_audit(
                    RecoveryEventKind::StaleTaskDetected,
                    Some(task_id.clone()),
                    None,
                    format!("Task silent for >= {stale_after_ms}ms"),
                    now_ms,
                );
            }
        }
        stale
    }

    pub fn recover_coordinator_restart(
        &mut self,
        plan: &mut VersionedPlan,
        members: &mut [SwarmMemberRecord],
        old_coordinator_id: Option<&str>,
        new_coordinator_id: &str,
        now_ms: u64,
    ) -> CoordinatorRecoveryOutcome {
        let mut outcome = CoordinatorRecoveryOutcome {
            new_coordinator_session_id: new_coordinator_id.to_string(),
            ..Default::default()
        };

        let mut live_workers = HashSet::new();
        let mut dead_workers = HashSet::new();

        for member in members.iter_mut() {
            if member.session_id == new_coordinator_id {
                continue;
            }
            let status = member.status.as_str();
            let is_dead = matches!(status.as_ref(), "failed" | "stopped" | "crashed" | "closed");
            if is_dead {
                dead_workers.insert(member.session_id.clone());
                continue;
            }
            live_workers.insert(member.session_id.clone());
            if member.report_back_to_session_id.as_deref() == old_coordinator_id
                || member.report_back_to_session_id.is_none()
            {
                member.report_back_to_session_id = Some(new_coordinator_id.to_string());
                outcome.reattached_worker_ids.push(member.session_id.clone());
            }
        }

        for item in &mut plan.items {
            if is_completed_status(&item.status) {
                continue;
            }
            let Some(assignee) = item.assigned_to.clone() else {
                continue;
            };
            if live_workers.contains(&assignee) {
                outcome.preserved_task_assignments.push(item.id.clone());
            } else if dead_workers.contains(&assignee) {
                item.status = "queued".to_string();
                item.assigned_to = None;
                outcome.reclaimed_dead_worker_tasks.push(item.id.clone());
            }
        }

        plan.participants.insert(new_coordinator_id.to_string());
        plan.version += 1;

        self.record_audit(
            RecoveryEventKind::CoordinatorRecovered,
            None,
            Some(new_coordinator_id.to_string()),
            format!(
                "Reattached {} live worker(s), preserved {} assignment(s), reclaimed {} dead-worker task(s).",
                outcome.reattached_worker_ids.len(),
                outcome.preserved_task_assignments.len(),
                outcome.reclaimed_dead_worker_tasks.len()
            ),
            now_ms,
        );

        outcome
    }

    pub fn dead_letter_queue(&self) -> &[DeadLetterEntry] {
        &self.dead_letter_queue
    }

    pub fn recent_audit_trail(&self, limit: usize) -> Vec<RecoveryAuditEntry> {
        let count = limit.min(self.audit_trail.len());
        self.audit_trail
            .iter()
            .skip(self.audit_trail.len() - count)
            .cloned()
            .collect()
    }

    pub fn snapshot(&self) -> ResilienceSnapshot {
        ResilienceSnapshot {
            dead_letter_queue: self.dead_letter_queue.clone(),
            audit_trail: self.audit_trail.iter().cloned().collect(),
            executed_idempotency_keys: self.idempotency_ring.iter().cloned().collect(),
            next_audit_seq: self.next_audit_seq,
        }
    }

    pub fn from_snapshot(swarm_id: impl Into<String>, snapshot: ResilienceSnapshot) -> Self {
        let idempotency_ring: VecDeque<String> =
            snapshot.executed_idempotency_keys.into_iter().collect();
        let idempotency_set = idempotency_ring.iter().cloned().collect();
        Self {
            swarm_id: swarm_id.into(),
            dead_letter_queue: snapshot.dead_letter_queue,
            audit_trail: snapshot.audit_trail.into_iter().collect(),
            idempotency_ring,
            idempotency_set,
            next_audit_seq: snapshot.next_audit_seq,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SwarmLifecycleStatus, SwarmRole};
    use alpha_plan::{PlanItem, SwarmTaskProgress};

    fn item(id: &str, status: &str, assigned: Option<&str>) -> PlanItem {
        PlanItem {
            id: id.into(),
            content: format!("Task {id}"),
            status: status.into(),
            priority: "high".into(),
            subsystem: None,
            file_scope: vec![],
            blocked_by: vec![],
            assigned_to: assigned.map(str::to_string),
        }
    }

    #[test]
    fn retry_backoff_and_dead_letter_queue_work() {
        let mut mgr = ResilienceManager::new("swarm-1");
        let mut plan = VersionedPlan::new();
        plan.items.push(item("t1", "running", Some("w1")));
        plan.task_progress.insert(
            "t1".into(),
            SwarmTaskProgress {
                latest_checkpoint: Some(TaskCheckpoint {
                    checkpoint_id: "cp-1".into(),
                    created_at_unix_ms: 500,
                    summary: "halfway".into(),
                    touched_files: vec!["src/a.rs".into()],
                    ..Default::default()
                }),
                ..Default::default()
            },
        );
        let policy = RetryPolicy {
            max_attempts: 2,
            base_delay_ms: 1_000,
            max_delay_ms: 10_000,
            backoff_multiplier: 2,
            jitter_ms: 0,
        };

        let a1 = mgr
            .handle_task_failure(&mut plan, "t1", "w1", "timeout", &policy, 1_000)
            .unwrap();
        assert!(matches!(
            a1,
            FailureRecoveryAction::ScheduleRetry {
                attempt: 1,
                retry_at_unix_ms: 2_000,
                ..
            }
        ));

        let a2 = mgr
            .handle_task_failure(&mut plan, "t1", "w2", "timeout2", &policy, 2_500)
            .unwrap();
        assert!(matches!(
            a2,
            FailureRecoveryAction::ScheduleRetry {
                attempt: 2,
                retry_at_unix_ms: 4_500,
                ..
            }
        ));

        let dlq = mgr
            .handle_task_failure(&mut plan, "t1", "w3", "fatal", &policy, 5_000)
            .unwrap();
        assert!(matches!(dlq, FailureRecoveryAction::MovedToDeadLetter(_)));
        assert_eq!(mgr.dead_letter_queue().len(), 1);
        assert!(plan.task_progress["t1"].dead_lettered.unwrap());

        let resume_prompt = mgr
            .build_checkpoint_resumption_prompt(&plan, "t1", "w4", 6_000)
            .unwrap();
        assert!(resume_prompt.contains("cp-1"));
        assert!(resume_prompt.contains("halfway"));
    }

    #[test]
    fn coordinator_restart_reattaches_live_workers_and_preserves_ownership() {
        let mut mgr = ResilienceManager::new("swarm-1");
        let mut plan = VersionedPlan::new();
        plan.items = vec![
            item("t-live", "running", Some("w-live")),
            item("t-dead", "running", Some("w-dead")),
        ];
        let mut members = vec![
            SwarmMemberRecord {
                session_id: "w-live".into(),
                working_dir: None,
                swarm_id: Some("swarm-1".into()),
                swarm_enabled: true,
                status: SwarmLifecycleStatus::Running,
                detail: None,
                task_label: None,
                friendly_name: None,
                report_back_to_session_id: Some("coord-old".into()),
                latest_completion_report: None,
                role: SwarmRole::Agent,
                is_headless: true,
            },
            SwarmMemberRecord {
                session_id: "w-dead".into(),
                working_dir: None,
                swarm_id: Some("swarm-1".into()),
                swarm_enabled: true,
                status: SwarmLifecycleStatus::Crashed,
                detail: None,
                task_label: None,
                friendly_name: None,
                report_back_to_session_id: Some("coord-old".into()),
                latest_completion_report: None,
                role: SwarmRole::Agent,
                is_headless: true,
            },
        ];

        let outcome = mgr.recover_coordinator_restart(
            &mut plan,
            &mut members,
            Some("coord-old"),
            "coord-new",
            9_000,
        );
        assert_eq!(outcome.reattached_worker_ids, vec!["w-live".to_string()]);
        assert_eq!(outcome.preserved_task_assignments, vec!["t-live".to_string()]);
        assert_eq!(outcome.reclaimed_dead_worker_tasks, vec!["t-dead".to_string()]);
        assert_eq!(
            members[0].report_back_to_session_id.as_deref(),
            Some("coord-new")
        );
        assert_eq!(plan.items[0].assigned_to.as_deref(), Some("w-live"));
        assert_eq!(plan.items[1].status, "queued");
        assert_eq!(plan.items[1].assigned_to, None);
    }

    #[test]
    fn idempotent_claim_and_snapshot_roundtrip_work() {
        let mut mgr = ResilienceManager::new("swarm-1");
        assert!(mgr.claim_idempotent_execution("key-1", "t1", "w1", 100).is_ok());
        assert!(mgr.claim_idempotent_execution("key-1", "t1", "w1", 200).is_err());

        let snap = mgr.snapshot();
        let mut restored = ResilienceManager::from_snapshot("swarm-1", snap);
        assert!(restored.claim_idempotent_execution("key-1", "t1", "w1", 300).is_err());
        assert!(!restored.recent_audit_trail(10).is_empty());
    }
}
