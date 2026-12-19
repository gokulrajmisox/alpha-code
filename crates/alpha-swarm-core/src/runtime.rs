use crate::MAX_SWARM_MEMBERS;
use alpha_plan::TaskCheckpoint;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

/// Structured role taxonomy for agents in an ALPHA CODE swarm.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentRoleKind {
    Coordinator,
    Worker,
    WorktreeManager,
    CodeReviewer,
    QaEngineer,
    SecurityAuditor,
    PerformanceAnalyst,
    IntegrationVerifier,
    VisionObserver,
    DesktopOperator,
    BrowserQaAgent,
    UiInspector,
    Custom(String),
}

impl AgentRoleKind {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Coordinator => "coordinator",
            Self::Worker => "worker",
            Self::WorktreeManager => "worktree_manager",
            Self::CodeReviewer => "code_reviewer",
            Self::QaEngineer => "qa_engineer",
            Self::SecurityAuditor => "security_auditor",
            Self::PerformanceAnalyst => "performance_analyst",
            Self::IntegrationVerifier => "integration_verifier",
            Self::VisionObserver => "vision_observer",
            Self::DesktopOperator => "desktop_operator",
            Self::BrowserQaAgent => "browser_qa_agent",
            Self::UiInspector => "ui_inspector",
            Self::Custom(s) => s.as_str(),
        }
    }
}

/// Explicit capability and permission set assigned to an agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentCapabilities {
    pub role: AgentRoleKind,
    #[serde(default)]
    pub skills: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_tools: Option<Vec<String>>,
    pub max_concurrent_tasks: usize,
    pub can_delegate: bool,
    pub can_mutate_plan: bool,
    pub can_manage_worktrees: bool,
}

impl Default for AgentCapabilities {
    fn default() -> Self {
        Self {
            role: AgentRoleKind::Worker,
            skills: Vec::new(),
            allowed_tools: None,
            max_concurrent_tasks: 1,
            can_delegate: false,
            can_mutate_plan: false,
            can_manage_worktrees: false,
        }
    }
}

impl AgentCapabilities {
    pub fn coordinator_default() -> Self {
        Self {
            role: AgentRoleKind::Coordinator,
            skills: vec!["orchestration".to_string(), "planning".to_string()],
            allowed_tools: None,
            max_concurrent_tasks: 8,
            can_delegate: true,
            can_mutate_plan: true,
            can_manage_worktrees: true,
        }
    }
}

/// Execution budget caps for one agent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionBudget {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_turns: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_wall_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tool_calls: Option<u32>,
}

/// Cumulative resource usage observed for an agent.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BudgetUsage {
    pub tokens_used: u64,
    pub turns_used: u32,
    pub wall_secs_elapsed: u64,
    pub tool_calls_used: u32,
}

/// Result of evaluating [`BudgetUsage`] against [`ExecutionBudget`].
#[derive(Clone, Debug, PartialEq)]
pub enum BudgetStatus {
    WithinBudget,
    SoftWarning { metric: &'static str, ratio: f32 },
    Exceeded { metric: &'static str, limit: u64, used: u64 },
}

impl ExecutionBudget {
    pub fn evaluate(&self, usage: &BudgetUsage) -> BudgetStatus {
        let checks: [(&'static str, Option<u64>, u64); 4] = [
            ("tokens", self.max_tokens, usage.tokens_used),
            ("turns", self.max_turns.map(u64::from), u64::from(usage.turns_used)),
            ("wall_secs", self.max_wall_secs, usage.wall_secs_elapsed),
            (
                "tool_calls",
                self.max_tool_calls.map(u64::from),
                u64::from(usage.tool_calls_used),
            ),
        ];

        for (metric, limit, used) in checks {
            if let Some(limit) = limit
                && limit > 0
                && used >= limit
            {
                return BudgetStatus::Exceeded { metric, limit, used };
            }
        }

        let mut worst_warning: Option<(&'static str, f32)> = None;
        for (metric, limit, used) in checks {
            if let Some(limit) = limit
                && limit > 0
            {
                let ratio = used as f32 / limit as f32;
                if ratio >= 0.8
                    && worst_warning.is_none_or(|(_, prev_ratio)| ratio > prev_ratio)
                {
                    worst_warning = Some((metric, ratio));
                }
            }
        }

        match worst_warning {
            Some((metric, ratio)) => BudgetStatus::SoftWarning { metric, ratio },
            None => BudgetStatus::WithinBudget,
        }
    }

    pub fn remaining_ratio(&self, usage: &BudgetUsage) -> f32 {
        let mut min_remaining = 1.0_f32;
        let checks: [(Option<u64>, u64); 4] = [
            (self.max_tokens, usage.tokens_used),
            (self.max_turns.map(u64::from), u64::from(usage.turns_used)),
            (self.max_wall_secs, usage.wall_secs_elapsed),
            (
                self.max_tool_calls.map(u64::from),
                u64::from(usage.tool_calls_used),
            ),
        ];
        for (limit, used) in checks {
            if let Some(limit) = limit
                && limit > 0
            {
                let rem = 1.0 - (used as f32 / limit as f32).min(1.0);
                min_remaining = min_remaining.min(rem);
            }
        }
        min_remaining
    }
}

/// Policy governing bounded hierarchical delegation and spawn recursion limits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelegationPolicy {
    pub max_depth: u8,
    pub max_children_per_agent: usize,
    pub max_total_agents: usize,
    pub allow_plan_delegation: bool,
}

impl Default for DelegationPolicy {
    fn default() -> Self {
        Self {
            max_depth: 2,
            max_children_per_agent: 8,
            max_total_agents: 32,
            allow_plan_delegation: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DelegationGrant {
    pub parent_session_id: String,
    pub child_depth: u8,
    pub granted_capabilities: AgentCapabilities,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DelegationError {
    CallerNotFound(String),
    CallerCannotDelegate(String),
    DepthLimitExceeded { depth: u8, max_depth: u8 },
    ChildLimitExceeded { current: usize, max: usize },
    SwarmCapacityExceeded { live: usize, max: usize },
    PlanMutationEscalationDenied,
    CapabilityEscalationDenied { detail: String },
    CycleDetected,
}

impl std::fmt::Display for DelegationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::CallerNotFound(id) => write!(f, "Parent agent '{id}' is not registered."),
            Self::CallerCannotDelegate(id) => {
                write!(f, "Agent '{id}' does not have delegation permission.")
            }
            Self::DepthLimitExceeded { depth, max_depth } => {
                write!(f, "Delegation depth {depth} exceeds max_depth {max_depth}.")
            }
            Self::ChildLimitExceeded { current, max } => {
                write!(f, "Agent already owns {current} active children (max {max}).")
            }
            Self::SwarmCapacityExceeded { live, max } => {
                write!(f, "Swarm has {live} live agents (max {max}).")
            }
            Self::PlanMutationEscalationDenied => {
                write!(f, "Cannot delegate shared plan mutation permission.")
            }
            Self::CapabilityEscalationDenied { detail } => {
                write!(f, "Capability escalation denied: {detail}")
            }
            Self::CycleDetected => write!(f, "Delegation cycle detected."),
        }
    }
}

/// Evaluate whether `parent_session_id` may spawn a child with
/// `requested_capabilities`, enforcing recursion bounds and permission
/// monotonicity.
pub fn evaluate_delegation(
    policy: &DelegationPolicy,
    parent: &ManagedAgentState,
    requested: &AgentCapabilities,
    live_agent_count: usize,
    active_children_of_parent: usize,
) -> Result<DelegationGrant, DelegationError> {
    if !parent.capabilities.can_delegate {
        return Err(DelegationError::CallerCannotDelegate(
            parent.session_id.clone(),
        ));
    }

    let child_depth = parent.depth.saturating_add(1);
    if child_depth > policy.max_depth {
        return Err(DelegationError::DepthLimitExceeded {
            depth: child_depth,
            max_depth: policy.max_depth,
        });
    }

    if active_children_of_parent >= policy.max_children_per_agent {
        return Err(DelegationError::ChildLimitExceeded {
            current: active_children_of_parent,
            max: policy.max_children_per_agent,
        });
    }

    let effective_cap = policy.max_total_agents.min(MAX_SWARM_MEMBERS);
    if effective_cap > 0 && live_agent_count >= effective_cap {
        return Err(DelegationError::SwarmCapacityExceeded {
            live: live_agent_count,
            max: effective_cap,
        });
    }

    if requested.can_mutate_plan && (!policy.allow_plan_delegation || !parent.capabilities.can_mutate_plan) {
        return Err(DelegationError::PlanMutationEscalationDenied);
    }

    if requested.can_manage_worktrees && !parent.capabilities.can_manage_worktrees {
        return Err(DelegationError::CapabilityEscalationDenied {
            detail: "parent cannot manage worktrees".to_string(),
        });
    }

    if let Some(parent_tools) = &parent.capabilities.allowed_tools {
        match &requested.allowed_tools {
            None => {
                return Err(DelegationError::CapabilityEscalationDenied {
                    detail: "child cannot request unrestricted tools when parent is restricted"
                        .to_string(),
                });
            }
            Some(child_tools) => {
                for tool in child_tools {
                    if !parent_tools.iter().any(|t| t == tool) {
                        return Err(DelegationError::CapabilityEscalationDenied {
                            detail: format!("tool '{tool}' not in parent's allowed_tools"),
                        });
                    }
                }
            }
        }
    }

    let mut granted = requested.clone();
    if child_depth >= policy.max_depth {
        granted.can_delegate = false;
    }

    Ok(DelegationGrant {
        parent_session_id: parent.session_id.clone(),
        child_depth,
        granted_capabilities: granted,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentHealth {
    Healthy,
    Degraded,
    Stalled,
    BudgetExhausted,
    TimedOut,
    Crashed,
    Idle,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SupervisorConfig {
    pub heartbeat_timeout_ms: u64,
    pub stall_after_ms: u64,
    pub default_task_timeout_ms: u64,
    pub idle_reap_after_ms: u64,
    pub delegation_policy: DelegationPolicy,
}

impl Default for SupervisorConfig {
    fn default() -> Self {
        Self {
            heartbeat_timeout_ms: 45_000,
            stall_after_ms: 600_000,
            default_task_timeout_ms: 900_000,
            idle_reap_after_ms: 1_800_000,
            delegation_policy: DelegationPolicy::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManagedAgentState {
    pub session_id: String,
    pub parent_session_id: Option<String>,
    pub depth: u8,
    pub capabilities: AgentCapabilities,
    pub budget: ExecutionBudget,
    pub usage: BudgetUsage,
    pub health: AgentHealth,
    pub active_task_id: Option<String>,
    pub started_at_unix_ms: u64,
    pub last_heartbeat_unix_ms: u64,
    pub last_completed_at_unix_ms: Option<u64>,
    pub task_deadline_unix_ms: Option<u64>,
    pub checkpoints: Vec<TaskCheckpoint>,
    pub crash_count: u32,
    pub cancelled: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SupervisorSweepReport {
    pub timed_out_sessions: Vec<String>,
    pub budget_exhausted_sessions: Vec<String>,
    pub stalled_sessions: Vec<String>,
    pub crashed_sessions: Vec<String>,
    pub idle_reap_sessions: Vec<String>,
}

/// Per-swarm agent lifecycle supervisor tracking capabilities, heartbeats,
/// execution budgets, checkpoints, delegation bounds, and crash recovery.
#[derive(Clone, Debug)]
pub struct AgentSupervisor {
    pub config: SupervisorConfig,
    agents: HashMap<String, ManagedAgentState>,
}

impl AgentSupervisor {
    pub fn new(config: SupervisorConfig) -> Self {
        Self {
            config,
            agents: HashMap::new(),
        }
    }

    pub fn register_agent(
        &mut self,
        session_id: String,
        parent_session_id: Option<String>,
        capabilities: AgentCapabilities,
        budget: ExecutionBudget,
        now_ms: u64,
    ) {
        let depth = parent_session_id
            .as_deref()
            .and_then(|pid| self.agents.get(pid))
            .map(|p| p.depth.saturating_add(1))
            .unwrap_or(0);

        self.agents.insert(
            session_id.clone(),
            ManagedAgentState {
                session_id,
                parent_session_id,
                depth,
                capabilities,
                budget,
                usage: BudgetUsage::default(),
                health: AgentHealth::Healthy,
                active_task_id: None,
                started_at_unix_ms: now_ms,
                last_heartbeat_unix_ms: now_ms,
                last_completed_at_unix_ms: None,
                task_deadline_unix_ms: None,
                checkpoints: Vec::new(),
                crash_count: 0,
                cancelled: false,
            },
        );
    }

    pub fn get(&self, session_id: &str) -> Option<&ManagedAgentState> {
        self.agents.get(session_id)
    }

    pub fn evaluate_delegation(
        &self,
        parent_session_id: &str,
        requested: &AgentCapabilities,
    ) -> Result<DelegationGrant, DelegationError> {
        let parent = self
            .agents
            .get(parent_session_id)
            .ok_or_else(|| DelegationError::CallerNotFound(parent_session_id.to_string()))?;

        // Check for cycle in parent chain.
        let mut seen = HashSet::new();
        let mut cursor = Some(parent_session_id);
        while let Some(id) = cursor {
            if !seen.insert(id) {
                return Err(DelegationError::CycleDetected);
            }
            cursor = self
                .agents
                .get(id)
                .and_then(|a| a.parent_session_id.as_deref());
        }

        let live_agent_count = self
            .agents
            .values()
            .filter(|a| !a.cancelled && a.health != AgentHealth::Crashed)
            .count();
        let active_children = self
            .agents
            .values()
            .filter(|a| {
                a.parent_session_id.as_deref() == Some(parent_session_id)
                    && !a.cancelled
                    && a.health != AgentHealth::Crashed
            })
            .count();

        evaluate_delegation(
            &self.config.delegation_policy,
            parent,
            requested,
            live_agent_count,
            active_children,
        )
    }

    pub fn start_task(&mut self, session_id: &str, task_id: String, now_ms: u64) {
        if let Some(agent) = self.agents.get_mut(session_id) {
            agent.active_task_id = Some(task_id);
            agent.health = AgentHealth::Healthy;
            agent.last_heartbeat_unix_ms = now_ms;
            agent.last_completed_at_unix_ms = None;
            agent.task_deadline_unix_ms =
                Some(now_ms.saturating_add(self.config.default_task_timeout_ms));
        }
    }

    pub fn record_heartbeat(&mut self, session_id: &str, now_ms: u64) {
        if let Some(agent) = self.agents.get_mut(session_id) {
            agent.last_heartbeat_unix_ms = now_ms;
            if matches!(agent.health, AgentHealth::Stalled | AgentHealth::Degraded) {
                agent.health = AgentHealth::Healthy;
            }
        }
    }

    pub fn record_usage(&mut self, session_id: &str, usage: BudgetUsage) -> Option<BudgetStatus> {
        let agent = self.agents.get_mut(session_id)?;
        agent.usage = usage;
        let status = agent.budget.evaluate(&agent.usage);
        match status {
            BudgetStatus::Exceeded { .. } => agent.health = AgentHealth::BudgetExhausted,
            BudgetStatus::SoftWarning { .. } if agent.health == AgentHealth::Healthy => {
                agent.health = AgentHealth::Degraded;
            }
            _ => {}
        }
        Some(status)
    }

    pub fn record_checkpoint(&mut self, session_id: &str, checkpoint: TaskCheckpoint) {
        if let Some(agent) = self.agents.get_mut(session_id) {
            agent.last_heartbeat_unix_ms = checkpoint.created_at_unix_ms;
            agent.checkpoints.push(checkpoint);
            if agent.checkpoints.len() > 32 {
                let drop_count = agent.checkpoints.len() - 32;
                agent.checkpoints.drain(0..drop_count);
            }
        }
    }

    pub fn mark_completed(&mut self, session_id: &str, now_ms: u64) {
        if let Some(agent) = self.agents.get_mut(session_id) {
            agent.active_task_id = None;
            agent.task_deadline_unix_ms = None;
            agent.health = AgentHealth::Idle;
            agent.last_completed_at_unix_ms = Some(now_ms);
        }
    }

    pub fn mark_crashed(&mut self, session_id: &str) -> Option<TaskCheckpoint> {
        let agent = self.agents.get_mut(session_id)?;
        agent.health = AgentHealth::Crashed;
        agent.crash_count += 1;
        agent.checkpoints.last().cloned()
    }

    pub fn cancel_agent(&mut self, session_id: &str) {
        if let Some(agent) = self.agents.get_mut(session_id) {
            agent.cancelled = true;
            agent.active_task_id = None;
            agent.task_deadline_unix_ms = None;
        }
    }

    pub fn sweep(&mut self, now_ms: u64) -> SupervisorSweepReport {
        let mut report = SupervisorSweepReport::default();
        for agent in self.agents.values_mut() {
            if agent.cancelled {
                continue;
            }
            if agent.health == AgentHealth::Crashed {
                report.crashed_sessions.push(agent.session_id.clone());
                continue;
            }
            if let BudgetStatus::Exceeded { .. } = agent.budget.evaluate(&agent.usage) {
                agent.health = AgentHealth::BudgetExhausted;
                report.budget_exhausted_sessions.push(agent.session_id.clone());
                continue;
            }
            if let Some(deadline) = agent.task_deadline_unix_ms
                && now_ms >= deadline
            {
                agent.health = AgentHealth::TimedOut;
                report.timed_out_sessions.push(agent.session_id.clone());
                continue;
            }
            if agent.active_task_id.is_some()
                && now_ms.saturating_sub(agent.last_heartbeat_unix_ms)
                    >= self.config.heartbeat_timeout_ms
            {
                agent.health = AgentHealth::Stalled;
                report.stalled_sessions.push(agent.session_id.clone());
                continue;
            }
            if agent.depth > 0
                && agent.health == AgentHealth::Idle
                && let Some(completed_at) = agent.last_completed_at_unix_ms
                && now_ms.saturating_sub(completed_at) >= self.config.idle_reap_after_ms
            {
                report.idle_reap_sessions.push(agent.session_id.clone());
            }
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delegation_enforces_depth_fanout_and_permission_monotonicity() {
        let mut sup = AgentSupervisor::new(SupervisorConfig {
            delegation_policy: DelegationPolicy {
                max_depth: 2,
                max_children_per_agent: 2,
                max_total_agents: 10,
                allow_plan_delegation: false,
            },
            ..Default::default()
        });

        sup.register_agent(
            "root".to_string(),
            None,
            AgentCapabilities::coordinator_default(),
            ExecutionBudget::default(),
            1_000,
        );

        let restricted_child = AgentCapabilities {
            role: AgentRoleKind::Worker,
            allowed_tools: Some(vec!["read".to_string(), "bash".to_string()]),
            can_delegate: true,
            ..Default::default()
        };

        let grant = sup.evaluate_delegation("root", &restricted_child).unwrap();
        assert_eq!(grant.child_depth, 1);
        assert!(grant.granted_capabilities.can_delegate);

        // Escalating plan mutation fails.
        let mut bad_plan_child = restricted_child.clone();
        bad_plan_child.can_mutate_plan = true;
        assert_eq!(
            sup.evaluate_delegation("root", &bad_plan_child),
            Err(DelegationError::PlanMutationEscalationDenied)
        );

        // Register child-1 at depth 1 with restricted tools.
        sup.register_agent(
            "child-1".to_string(),
            Some("root".to_string()),
            grant.granted_capabilities,
            ExecutionBudget::default(),
            1_000,
        );

        // Child-1 cannot grant a tool it does not have.
        let escalate_tool = AgentCapabilities {
            allowed_tools: Some(vec!["write".to_string()]),
            ..Default::default()
        };
        assert!(matches!(
            sup.evaluate_delegation("child-1", &escalate_tool),
            Err(DelegationError::CapabilityEscalationDenied { .. })
        ));

        // Child-1 spawning depth-2 grandchild strips can_delegate at max_depth.
        let valid_grandchild = AgentCapabilities {
            allowed_tools: Some(vec!["read".to_string()]),
            can_delegate: true,
            ..Default::default()
        };
        let gc_grant = sup
            .evaluate_delegation("child-1", &valid_grandchild)
            .unwrap();
        assert_eq!(gc_grant.child_depth, 2);
        assert!(!gc_grant.granted_capabilities.can_delegate);

        sup.register_agent(
            "gc-1".to_string(),
            Some("child-1".to_string()),
            gc_grant.granted_capabilities,
            ExecutionBudget::default(),
            1_000,
        );
        assert_eq!(
            sup.evaluate_delegation("gc-1", &AgentCapabilities::default()),
            Err(DelegationError::CallerCannotDelegate("gc-1".to_string()))
        );
    }

    #[test]
    fn supervisor_tracks_budgets_heartbeats_timeouts_checkpoints_and_idle_reap() {
        let mut sup = AgentSupervisor::new(SupervisorConfig {
            heartbeat_timeout_ms: 1_000,
            default_task_timeout_ms: 5_000,
            idle_reap_after_ms: 2_000,
            ..Default::default()
        });
        sup.register_agent(
            "root".to_string(),
            None,
            AgentCapabilities::coordinator_default(),
            ExecutionBudget::default(),
            0,
        );
        sup.register_agent(
            "w1".to_string(),
            Some("root".to_string()),
            AgentCapabilities::default(),
            ExecutionBudget {
                max_tokens: Some(1_000),
                ..Default::default()
            },
            0,
        );
        sup.start_task("w1", "task-1".to_string(), 100);
        sup.record_checkpoint(
            "w1",
            TaskCheckpoint {
                checkpoint_id: "cp-1".to_string(),
                created_at_unix_ms: 200,
                summary: "parsed AST".to_string(),
                touched_files: vec!["src/lib.rs".to_string()],
                ..Default::default()
            },
        );
        assert_eq!(
            sup.record_usage(
                "w1",
                BudgetUsage {
                    tokens_used: 850,
                    ..Default::default()
                }
            ),
            Some(BudgetStatus::SoftWarning {
                metric: "tokens",
                ratio: 0.85
            })
        );

        // Stalled after heartbeat timeout
        let sweep_stalled = sup.sweep(1_300);
        assert_eq!(sweep_stalled.stalled_sessions, vec!["w1".to_string()]);

        // Heartbeat recovers from stalled
        sup.record_heartbeat("w1", 1_400);
        assert_eq!(sup.get("w1").unwrap().health, AgentHealth::Healthy);

        // Exceeding budget flags BudgetExhausted
        let _ = sup.record_usage(
            "w1",
            BudgetUsage {
                tokens_used: 1_000,
                ..Default::default()
            },
        );
        let sweep_budget = sup.sweep(1_500);
        assert_eq!(
            sweep_budget.budget_exhausted_sessions,
            vec!["w1".to_string()]
        );

        // Crash returns latest checkpoint for resumption
        let cp = sup.mark_crashed("w1").unwrap();
        assert_eq!(cp.checkpoint_id, "cp-1");

        // Idle worker reaping
        sup.register_agent(
            "w2".to_string(),
            Some("root".to_string()),
            AgentCapabilities::default(),
            ExecutionBudget::default(),
            0,
        );
        sup.mark_completed("w2", 1_000);
        let sweep_idle = sup.sweep(3_500);
        assert_eq!(sweep_idle.idle_reap_sessions, vec!["w2".to_string()]);
    }
}
