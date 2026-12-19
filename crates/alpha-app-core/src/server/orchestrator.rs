//! Server-side bridge connecting live swarm state (`SwarmMember`, `VersionedPlan`)
//! to the adaptive DAG scheduler (`alpha_plan::orchestrator`) and bounded agent
//! supervisor (`alpha_swarm_core::runtime`).

use super::{SwarmMember, VersionedPlan};
use crate::plan::{
    AdaptiveScheduler, PlanItem, PlanItemMeta, SchedulingWave, TaskCheckpoint, WorkerCandidate,
    decompose_task,
};
use alpha_swarm_core::{
    AgentCapabilities, AgentHealth, AgentSupervisor, BudgetStatus, BudgetUsage, DelegationError,
    DelegationGrant, DelegationPolicy, ExecutionBudget, SupervisorConfig, SupervisorSweepReport,
};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

fn supervisor_config_from_app_config() -> SupervisorConfig {
    let cfg = &crate::config::config().agents;
    SupervisorConfig {
        heartbeat_timeout_ms: super::swarm::swarm_task_stale_after().as_millis() as u64,
        stall_after_ms: cfg.swarm_stall_after_secs.saturating_mul(1000),
        default_task_timeout_ms: cfg.swarm_default_task_timeout_secs.saturating_mul(1000),
        idle_reap_after_ms: cfg.swarm_idle_reap_after_secs.saturating_mul(1000),
        delegation_policy: DelegationPolicy {
            max_depth: cfg.swarm_max_delegation_depth,
            max_children_per_agent: cfg.swarm_max_children_per_agent,
            max_total_agents: cfg.swarm_max_concurrent_agents,
            allow_plan_delegation: false,
        },
    }
}

/// Server-owned orchestrator and runtime supervisor registry keyed by `swarm_id`.
#[derive(Clone, Default)]
pub(crate) struct ServerOrchestrator {
    supervisors: Arc<RwLock<HashMap<String, AgentSupervisor>>>,
}

impl ServerOrchestrator {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) async fn register_agent(
        &self,
        swarm_id: &str,
        session_id: String,
        parent_session_id: Option<String>,
        capabilities: AgentCapabilities,
        budget: Option<ExecutionBudget>,
    ) {
        let now_ms = super::swarm::now_unix_ms();
        let default_budget = ExecutionBudget {
            max_tokens: crate::config::config().agents.swarm_default_token_budget,
            ..Default::default()
        };
        let mut supervisors = self.supervisors.write().await;
        let supervisor = supervisors
            .entry(swarm_id.to_string())
            .or_insert_with(|| AgentSupervisor::new(supervisor_config_from_app_config()));
        supervisor.register_agent(
            session_id,
            parent_session_id,
            capabilities,
            budget.unwrap_or(default_budget),
            now_ms,
        );
    }

    pub(crate) async fn evaluate_delegation(
        &self,
        swarm_id: &str,
        parent_session_id: &str,
        requested: &AgentCapabilities,
    ) -> Result<DelegationGrant, DelegationError> {
        let supervisors = self.supervisors.read().await;
        let supervisor = supervisors
            .get(swarm_id)
            .ok_or_else(|| DelegationError::CallerNotFound(parent_session_id.to_string()))?;
        supervisor.evaluate_delegation(parent_session_id, requested)
    }

    pub(crate) async fn record_heartbeat(&self, swarm_id: &str, session_id: &str) {
        let now_ms = super::swarm::now_unix_ms();
        let mut supervisors = self.supervisors.write().await;
        if let Some(supervisor) = supervisors.get_mut(swarm_id) {
            supervisor.record_heartbeat(session_id, now_ms);
        }
    }

    pub(crate) async fn record_usage(
        &self,
        swarm_id: &str,
        session_id: &str,
        usage: BudgetUsage,
    ) -> Option<BudgetStatus> {
        let mut supervisors = self.supervisors.write().await;
        supervisors
            .get_mut(swarm_id)
            .and_then(|s| s.record_usage(session_id, usage))
    }

    pub(crate) async fn record_checkpoint(
        &self,
        swarm_id: &str,
        session_id: &str,
        checkpoint: TaskCheckpoint,
    ) {
        let mut supervisors = self.supervisors.write().await;
        if let Some(supervisor) = supervisors.get_mut(swarm_id) {
            supervisor.record_checkpoint(session_id, checkpoint);
        }
    }

    pub(crate) async fn sweep_swarm(&self, swarm_id: &str) -> Option<SupervisorSweepReport> {
        let now_ms = super::swarm::now_unix_ms();
        let mut supervisors = self.supervisors.write().await;
        supervisors
            .get_mut(swarm_id)
            .map(|supervisor| supervisor.sweep(now_ms))
    }

    pub(crate) async fn decompose_plan_task(
        &self,
        swarm_id: &str,
        plan: &mut VersionedPlan,
        parent_task_id: &str,
        subtasks: Vec<(PlanItem, PlanItemMeta)>,
        expected_version: Option<u64>,
    ) -> Result<u64, String> {
        let _ = swarm_id;
        decompose_task(plan, parent_task_id, subtasks, expected_version)
    }

    pub(crate) async fn schedule_next_wave(
        &self,
        swarm_id: &str,
        plan: &VersionedPlan,
        members: &HashMap<String, SwarmMember>,
        max_total_workers: usize,
    ) -> SchedulingWave {
        let now_ms = super::swarm::now_unix_ms();
        let supervisors = self.supervisors.read().await;
        let supervisor = supervisors.get(swarm_id);

        let mut active_counts: HashMap<&str, usize> = HashMap::new();
        for item in &plan.items {
            if crate::plan::is_active_status(&item.status)
                && let Some(assignee) = item.assigned_to.as_deref()
            {
                *active_counts.entry(assignee).or_insert(0) += 1;
            }
        }

        let workers: Vec<WorkerCandidate> = members
            .values()
            .filter(|m| m.swarm_id.as_deref() == Some(swarm_id) && m.role != "coordinator")
            .map(|m| {
                let managed = supervisor.and_then(|s| s.get(&m.session_id));
                let health_score = match managed.map(|a| a.health) {
                    Some(AgentHealth::Healthy) | None => 100,
                    Some(AgentHealth::Idle) => 100,
                    Some(AgentHealth::Degraded) => 60,
                    Some(AgentHealth::Stalled) => 10,
                    Some(AgentHealth::BudgetExhausted | AgentHealth::TimedOut | AgentHealth::Crashed) => 0,
                };
                let budget_remaining_ratio = managed
                    .map(|a| a.budget.remaining_ratio(&a.usage))
                    .unwrap_or(1.0);
                let capabilities = managed
                    .map(|a| a.capabilities.skills.clone())
                    .unwrap_or_default();
                let max_concurrent_tasks = managed
                    .map(|a| a.capabilities.max_concurrent_tasks)
                    .unwrap_or(1);
                WorkerCandidate {
                    session_id: m.session_id.clone(),
                    status: m.status.clone(),
                    capabilities,
                    active_task_count: active_counts.get(m.session_id.as_str()).copied().unwrap_or(0),
                    max_concurrent_tasks,
                    subsystem_affinity: Vec::new(),
                    touched_files: Vec::new(),
                    health_score,
                    budget_remaining_ratio,
                }
            })
            .collect();

        AdaptiveScheduler::schedule_wave(plan, &workers, max_total_workers, now_ms)
    }
}
