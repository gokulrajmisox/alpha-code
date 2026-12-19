//! Server-side durable resilience engine wrapping [`ResilienceManager`] with
//! atomic disk persistence for dead-letter queues, idempotency keys, and
//! recovery audit trails.

use crate::plan::VersionedPlan;
use crate::storage;
use alpha_swarm_core::{
    CoordinatorRecoveryOutcome, DeadLetterEntry, FailureRecoveryAction, RecoveryAuditEntry,
    ResilienceManager, ResilienceSnapshot, RetryPolicy, SwarmMemberRecord,
};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;

fn resilience_state_path(swarm_id: &str) -> PathBuf {
    let sanitized: String = swarm_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    storage::durable_state_dir()
        .join("resilience")
        .join(format!("{sanitized}.json"))
}

pub(crate) fn persist_swarm_resilience(swarm_id: &str, snapshot: &ResilienceSnapshot) {
    let path = resilience_state_path(swarm_id);
    if let Err(err) = storage::write_json(&path, snapshot) {
        crate::logging::warn(&format!(
            "Failed to persist swarm resilience state for {swarm_id}: {err}"
        ));
    }
}

pub(crate) fn load_swarm_resilience(swarm_id: &str) -> ResilienceManager {
    let path = resilience_state_path(swarm_id);
    if path.exists()
        && let Ok(snapshot) = storage::read_json::<ResilienceSnapshot>(&path)
    {
        return ResilienceManager::from_snapshot(swarm_id, snapshot);
    }
    ResilienceManager::new(swarm_id)
}

#[derive(Clone, Default)]
pub(crate) struct ServerResilienceEngine {
    managers: Arc<RwLock<HashMap<String, ResilienceManager>>>,
}

impl ServerResilienceEngine {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) async fn claim_idempotent_execution(
        &self,
        swarm_id: &str,
        idempotency_key: &str,
        task_id: &str,
        session_id: &str,
    ) -> Result<(), String> {
        let now_ms = super::swarm::now_unix_ms();
        let mut map = self.managers.write().await;
        let mgr = map
            .entry(swarm_id.to_string())
            .or_insert_with(|| load_swarm_resilience(swarm_id));
        let res = mgr.claim_idempotent_execution(idempotency_key, task_id, session_id, now_ms);
        persist_swarm_resilience(swarm_id, &mgr.snapshot());
        res
    }

    pub(crate) async fn handle_task_failure(
        &self,
        swarm_id: &str,
        plan: &mut VersionedPlan,
        task_id: &str,
        failed_session_id: &str,
        error: &str,
        policy: &RetryPolicy,
    ) -> Result<FailureRecoveryAction, String> {
        let now_ms = super::swarm::now_unix_ms();
        let mut map = self.managers.write().await;
        let mgr = map
            .entry(swarm_id.to_string())
            .or_insert_with(|| load_swarm_resilience(swarm_id));
        let action =
            mgr.handle_task_failure(plan, task_id, failed_session_id, error, policy, now_ms)?;
        persist_swarm_resilience(swarm_id, &mgr.snapshot());
        Ok(action)
    }

    pub(crate) async fn recover_coordinator_restart(
        &self,
        swarm_id: &str,
        plan: &mut VersionedPlan,
        members: &mut [SwarmMemberRecord],
        old_coordinator_id: Option<&str>,
        new_coordinator_id: &str,
    ) -> CoordinatorRecoveryOutcome {
        let now_ms = super::swarm::now_unix_ms();
        let mut map = self.managers.write().await;
        let mgr = map
            .entry(swarm_id.to_string())
            .or_insert_with(|| load_swarm_resilience(swarm_id));
        let outcome = mgr.recover_coordinator_restart(
            plan,
            members,
            old_coordinator_id,
            new_coordinator_id,
            now_ms,
        );
        persist_swarm_resilience(swarm_id, &mgr.snapshot());
        outcome
    }

    pub(crate) async fn dead_letter_queue(&self, swarm_id: &str) -> Vec<DeadLetterEntry> {
        let mut map = self.managers.write().await;
        let mgr = map
            .entry(swarm_id.to_string())
            .or_insert_with(|| load_swarm_resilience(swarm_id));
        mgr.dead_letter_queue().to_vec()
    }

    pub(crate) async fn recent_audit_trail(
        &self,
        swarm_id: &str,
        limit: usize,
    ) -> Vec<RecoveryAuditEntry> {
        let mut map = self.managers.write().await;
        let mgr = map
            .entry(swarm_id.to_string())
            .or_insert_with(|| load_swarm_resilience(swarm_id));
        mgr.recent_audit_trail(limit)
    }
}
