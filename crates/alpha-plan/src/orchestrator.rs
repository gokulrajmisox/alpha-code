use crate::{
    MAX_PLAN_ITEMS, PlanItem, SwarmTaskProgress, VersionedPlan, completed_item_ids,
    cycle_item_ids, is_active_status, is_completed_status, is_runnable_status, is_unblocked,
    priority_rank,
};
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

/// Placement policy for a swarm task's workspace.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorktreePolicy {
    /// Use shared workspace when file scopes are disjoint, and isolate in a
    /// dedicated Git worktree when scopes overlap or are marked risky.
    #[default]
    Auto,
    /// Explicitly run in the shared workspace.
    Shared,
    /// Explicitly isolate in a dedicated Git worktree.
    Isolated,
}

/// Extended orchestration metadata for a [`PlanItem`], stored on
/// [`VersionedPlan::item_metadata`] so existing `PlanItem` constructors and
/// serialized payloads remain backward-compatible.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PlanItemMeta {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_capabilities: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_task_id: Option<String>,
    #[serde(default)]
    pub worktree_policy: WorktreePolicy,
    #[serde(default)]
    pub verification_required: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_retries: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimated_complexity: Option<u8>,
}

/// Durable checkpoint recorded by a worker for crash/timeout resumption.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct TaskCheckpoint {
    pub checkpoint_id: String,
    pub created_at_unix_ms: u64,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub touched_files: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artifact_refs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume_cursor: Option<String>,
}

/// Snapshot of a candidate worker considered by [`AdaptiveScheduler`].
#[derive(Clone, Debug, PartialEq)]
pub struct WorkerCandidate {
    pub session_id: String,
    pub status: String,
    pub capabilities: Vec<String>,
    pub active_task_count: usize,
    pub max_concurrent_tasks: usize,
    pub subsystem_affinity: Vec<String>,
    pub touched_files: Vec<String>,
    /// 0..=100 health score (100 = healthy, lower = degraded).
    pub health_score: u8,
    /// Remaining execution budget ratio in `0.0..=1.0`.
    pub budget_remaining_ratio: f32,
}

impl WorkerCandidate {
    pub fn is_eligible_for(&self, required_capabilities: &[String]) -> bool {
        let healthy_status = matches!(self.status.as_str(), "ready" | "completed" | "running");
        if !healthy_status || self.health_score == 0 || self.budget_remaining_ratio <= 0.0 {
            return false;
        }
        if self.active_task_count >= self.max_concurrent_tasks.max(1) {
            return false;
        }
        required_capabilities
            .iter()
            .all(|req| self.capabilities.iter().any(|cap| cap == req))
    }
}

/// A single task-to-worker assignment decision produced by [`AdaptiveScheduler`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedAssignment {
    pub task_id: String,
    pub session_id: String,
    pub recommended_worktree: WorktreePolicy,
    pub critical_path_depth: usize,
    pub reason: String,
}

/// Recommendation to spawn a new worker when runnable DAG parallelism exceeds
/// current eligible worker capacity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpawnRecommendation {
    pub for_task_id: String,
    pub required_capabilities: Vec<String>,
    pub recommended_worktree: WorktreePolicy,
    pub priority: String,
}

/// Output of one adaptive scheduling wave.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SchedulingWave {
    pub assignments: Vec<PlannedAssignment>,
    pub spawn_recommendations: Vec<SpawnRecommendation>,
    pub deferred_task_ids: Vec<String>,
}

/// Dynamically decompose `parent_task_id` into `subtasks`, enforcing optimistic
/// version CAS, `MAX_PLAN_ITEMS`, unique IDs, and acyclicity.
///
/// The parent task's `blocked_by` is updated to depend on all newly inserted
/// subtasks that have no downstream sibling in the same batch, ensuring the
/// parent task only unblocks once its subtasks complete.
pub fn decompose_task(
    plan: &mut VersionedPlan,
    parent_task_id: &str,
    subtasks: Vec<(PlanItem, PlanItemMeta)>,
    expected_version: Option<u64>,
) -> Result<u64, String> {
    if subtasks.is_empty() {
        return Err("Cannot decompose a task into an empty subtask list.".to_string());
    }

    plan.apply_versioned_mutation(expected_version, |plan| {
        if !plan.items.iter().any(|item| item.id == parent_task_id) {
            return Err(format!("Parent task '{}' does not exist.", parent_task_id));
        }
        if plan.items.len() + subtasks.len() > MAX_PLAN_ITEMS {
            return Err(format!(
                "Decomposing '{}' would exceed MAX_PLAN_ITEMS ({}).",
                parent_task_id, MAX_PLAN_ITEMS
            ));
        }

        let mut existing_ids: HashSet<String> =
            plan.items.iter().map(|item| item.id.clone()).collect();
        let mut new_ids = Vec::with_capacity(subtasks.len());
        for (item, _) in &subtasks {
            if item.id.trim().is_empty() {
                return Err("Subtask id cannot be empty.".to_string());
            }
            if !existing_ids.insert(item.id.clone()) {
                return Err(format!("Duplicate task id '{}' in decomposition.", item.id));
            }
            new_ids.push(item.id.clone());
        }

        let mut candidate_items = plan.items.clone();
        let mut new_metas = Vec::with_capacity(subtasks.len());
        let mut depended_on_by_siblings: HashSet<String> = HashSet::new();
        for (item, mut meta) in subtasks {
            for dep in &item.blocked_by {
                if new_ids.iter().any(|id| id == dep) {
                    depended_on_by_siblings.insert(dep.clone());
                }
            }
            if meta.parent_task_id.is_none() {
                meta.parent_task_id = Some(parent_task_id.to_string());
            }
            new_metas.push((item.id.clone(), meta));
            candidate_items.push(item);
        }

        let leaf_subtask_ids: Vec<String> = new_ids
            .iter()
            .filter(|id| !depended_on_by_siblings.contains(*id))
            .cloned()
            .collect();

        if let Some(parent) = candidate_items
            .iter_mut()
            .find(|item| item.id == parent_task_id)
        {
            for leaf_id in leaf_subtask_ids {
                if !parent.blocked_by.contains(&leaf_id) {
                    parent.blocked_by.push(leaf_id);
                }
            }
        }

        let cycles = cycle_item_ids(&candidate_items);
        if !cycles.is_empty() {
            return Err(format!(
                "Decomposition rejected due to dependency cycle(s): {}",
                cycles.join(", ")
            ));
        }

        plan.items = candidate_items;
        for (id, meta) in new_metas {
            plan.item_metadata.insert(id, meta);
        }
        Ok(())
    })
}

fn task_is_in_backoff(progress: Option<&SwarmTaskProgress>, now_ms: u64) -> bool {
    let Some(progress) = progress else {
        return false;
    };
    if progress.dead_lettered.unwrap_or(false) {
        return true;
    }
    progress
        .next_retry_after_unix_ms
        .is_some_and(|retry_at| retry_at > now_ms)
}

fn scopes_overlap(a: &[String], b: &[String]) -> bool {
    if a.is_empty() || b.is_empty() {
        return false;
    }
    a.iter()
        .any(|pa| b.iter().any(|pb| pa == pb || pa.starts_with(pb) || pb.starts_with(pa)))
}

fn compute_critical_path_depths(items: &[PlanItem]) -> HashMap<String, usize> {
    let mut dependents: HashMap<&str, Vec<&str>> = HashMap::new();
    for item in items {
        for dep in &item.blocked_by {
            dependents
                .entry(dep.as_str())
                .or_default()
                .push(item.id.as_str());
        }
    }

    fn dfs(
        id: &str,
        dependents: &HashMap<&str, Vec<&str>>,
        memo: &mut HashMap<String, usize>,
        visiting: &mut HashSet<String>,
    ) -> usize {
        if let Some(&cached) = memo.get(id) {
            return cached;
        }
        if !visiting.insert(id.to_string()) {
            return 0;
        }
        let max_child = dependents
            .get(id)
            .into_iter()
            .flat_map(|children| children.iter())
            .map(|child| 1 + dfs(child, dependents, memo, visiting))
            .max()
            .unwrap_or(0);
        visiting.remove(id);
        memo.insert(id.to_string(), max_child);
        max_child
    }

    let mut memo = HashMap::new();
    let mut visiting = HashSet::new();
    for item in items {
        dfs(item.id.as_str(), &dependents, &mut memo, &mut visiting);
    }
    memo
}

pub struct AdaptiveScheduler;

impl AdaptiveScheduler {
    /// Compute the next parallel scheduling wave for unblocked runnable tasks.
    pub fn schedule_wave(
        plan: &VersionedPlan,
        workers: &[WorkerCandidate],
        max_total_workers: usize,
        now_ms: u64,
    ) -> SchedulingWave {
        let known_ids: HashSet<&str> = plan.items.iter().map(|item| item.id.as_str()).collect();
        let completed_owned = completed_item_ids(&plan.items);
        let completed_ids: HashSet<&str> = completed_owned.iter().map(String::as_str).collect();
        let critical_depths = compute_critical_path_depths(&plan.items);

        // Track file scopes already held by active tasks so overlapping tasks
        // are isolated into worktrees while disjoint tasks share workspaces.
        let mut occupied_scopes: Vec<Vec<String>> = plan
            .items
            .iter()
            .filter(|item| is_active_status(&item.status) && !item.file_scope.is_empty())
            .map(|item| item.file_scope.clone())
            .collect();

        let mut runnable: Vec<&PlanItem> = plan
            .items
            .iter()
            .filter(|item| {
                item.assigned_to.is_none()
                    && is_runnable_status(&item.status)
                    && is_unblocked(item, &known_ids, &completed_ids)
                    && !task_is_in_backoff(plan.task_progress.get(&item.id), now_ms)
            })
            .collect();

        runnable.sort_by(|left, right| {
            let left_depth = critical_depths.get(&left.id).copied().unwrap_or(0);
            let right_depth = critical_depths.get(&right.id).copied().unwrap_or(0);
            priority_rank(&left.priority)
                .cmp(&priority_rank(&right.priority))
                .then_with(|| Reverse(left_depth).cmp(&Reverse(right_depth)))
                .then_with(|| left.id.cmp(&right.id))
        });

        let mut local_loads: HashMap<String, usize> = workers
            .iter()
            .map(|w| (w.session_id.clone(), w.active_task_count))
            .collect();

        let mut wave = SchedulingWave::default();
        let mut planned_spawns = 0usize;
        let current_live_workers = workers
            .iter()
            .filter(|w| matches!(w.status.as_str(), "ready" | "running" | "spawned"))
            .count();

        for item in runnable {
            let meta = plan.item_metadata.get(&item.id);
            let required_caps = meta
                .map(|m| m.required_capabilities.as_slice())
                .unwrap_or(&[]);

            let overlaps = occupied_scopes
                .iter()
                .any(|scope| scopes_overlap(scope, &item.file_scope));
            let recommended_worktree = match meta.map(|m| m.worktree_policy).unwrap_or_default() {
                WorktreePolicy::Auto => {
                    if overlaps {
                        WorktreePolicy::Isolated
                    } else {
                        WorktreePolicy::Shared
                    }
                }
                explicit => explicit,
            };
            if !item.file_scope.is_empty() {
                occupied_scopes.push(item.file_scope.clone());
            }

            let mut eligible: Vec<&WorkerCandidate> = workers
                .iter()
                .filter(|w| {
                    let load = local_loads.get(&w.session_id).copied().unwrap_or(0);
                    let mut adjusted = (*w).clone();
                    adjusted.active_task_count = load;
                    adjusted.is_eligible_for(required_caps)
                })
                .collect();

            eligible.sort_by(|left, right| {
                let left_load = local_loads.get(&left.session_id).copied().unwrap_or(0);
                let right_load = local_loads.get(&right.session_id).copied().unwrap_or(0);
                let left_sub_match = item
                    .subsystem
                    .as_ref()
                    .is_some_and(|s| left.subsystem_affinity.contains(s));
                let right_sub_match = item
                    .subsystem
                    .as_ref()
                    .is_some_and(|s| right.subsystem_affinity.contains(s));
                let left_file_match = scopes_overlap(&left.touched_files, &item.file_scope);
                let right_file_match = scopes_overlap(&right.touched_files, &item.file_scope);

                left_load
                    .cmp(&right_load)
                    .then_with(|| right_sub_match.cmp(&left_sub_match))
                    .then_with(|| right_file_match.cmp(&left_file_match))
                    .then_with(|| right.health_score.cmp(&left.health_score))
                    .then_with(|| left.session_id.cmp(&right.session_id))
            });

            let depth = critical_depths.get(&item.id).copied().unwrap_or(0);
            if let Some(worker) = eligible.first() {
                *local_loads.entry(worker.session_id.clone()).or_insert(0) += 1;
                wave.assignments.push(PlannedAssignment {
                    task_id: item.id.clone(),
                    session_id: worker.session_id.clone(),
                    recommended_worktree,
                    critical_path_depth: depth,
                    reason: format!(
                        "priority={} depth={} worktree={:?}",
                        item.priority, depth, recommended_worktree
                    ),
                });
            } else if current_live_workers + planned_spawns < max_total_workers {
                planned_spawns += 1;
                wave.spawn_recommendations.push(SpawnRecommendation {
                    for_task_id: item.id.clone(),
                    required_capabilities: required_caps.to_vec(),
                    recommended_worktree,
                    priority: item.priority.clone(),
                });
            } else {
                wave.deferred_task_ids.push(item.id.clone());
            }
        }

        wave
    }
}

/// Identify non-terminal tasks held by `unhealthy_session_ids` and match them
/// to healthy workers for automatic reassignment.
pub fn plan_reassignments_for_unhealthy_workers(
    plan: &VersionedPlan,
    unhealthy_session_ids: &HashSet<String>,
    healthy_workers: &[WorkerCandidate],
    now_ms: u64,
) -> Vec<PlannedAssignment> {
    let mut assignments = Vec::new();
    let mut local_loads: HashMap<String, usize> = healthy_workers
        .iter()
        .map(|w| (w.session_id.clone(), w.active_task_count))
        .collect();

    for item in &plan.items {
        if is_completed_status(&item.status) {
            continue;
        }
        let Some(assignee) = item.assigned_to.as_ref() else {
            continue;
        };
        if !unhealthy_session_ids.contains(assignee) {
            continue;
        }
        if task_is_in_backoff(plan.task_progress.get(&item.id), now_ms) {
            continue;
        }
        let meta = plan.item_metadata.get(&item.id);
        let required_caps = meta
            .map(|m| m.required_capabilities.as_slice())
            .unwrap_or(&[]);
        if let Some(worker) = healthy_workers
            .iter()
            .filter(|w| !unhealthy_session_ids.contains(&w.session_id))
            .filter(|w| {
                let load = local_loads.get(&w.session_id).copied().unwrap_or(0);
                let mut adjusted = (*w).clone();
                adjusted.active_task_count = load;
                adjusted.is_eligible_for(required_caps)
            })
            .min_by_key(|w| {
                (
                    local_loads.get(&w.session_id).copied().unwrap_or(0),
                    Reverse(w.health_score),
                    w.session_id.clone(),
                )
            })
        {
            *local_loads.entry(worker.session_id.clone()).or_insert(0) += 1;
            assignments.push(PlannedAssignment {
                task_id: item.id.clone(),
                session_id: worker.session_id.clone(),
                recommended_worktree: meta.map(|m| m.worktree_policy).unwrap_or_default(),
                critical_path_depth: 0,
                reason: format!("reassigned from unhealthy worker {}", assignee),
            });
        }
    }

    assignments
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, priority: &str, blocked_by: &[&str], scope: &[&str]) -> PlanItem {
        PlanItem {
            id: id.to_string(),
            content: format!("Task {id}"),
            status: "queued".to_string(),
            priority: priority.to_string(),
            subsystem: None,
            file_scope: scope.iter().map(|s| s.to_string()).collect(),
            blocked_by: blocked_by.iter().map(|s| s.to_string()).collect(),
            assigned_to: None,
        }
    }

    fn worker(id: &str, caps: &[&str], active: usize) -> WorkerCandidate {
        WorkerCandidate {
            session_id: id.to_string(),
            status: "ready".to_string(),
            capabilities: caps.iter().map(|s| s.to_string()).collect(),
            active_task_count: active,
            max_concurrent_tasks: 2,
            subsystem_affinity: Vec::new(),
            touched_files: Vec::new(),
            health_score: 100,
            budget_remaining_ratio: 1.0,
        }
    }

    #[test]
    fn adaptive_scheduler_balances_parallel_wave_and_isolates_overlapping_scopes() {
        let mut plan = VersionedPlan::new();
        plan.items = vec![
            item("t1", "high", &[], &["src/a.rs"]),
            item("t2", "high", &[], &["src/b.rs"]),
            item("t3", "medium", &[], &["src/a.rs"]),
            item("t4", "high", &["t1"], &["src/c.rs"]),
        ];

        let workers = vec![worker("w1", &[], 0), worker("w2", &[], 0)];
        let wave = AdaptiveScheduler::schedule_wave(&plan, &workers, 4, 1_000);

        assert_eq!(wave.assignments.len(), 3);
        assert_eq!(wave.assignments[0].task_id, "t1");
        assert_eq!(wave.assignments[0].recommended_worktree, WorktreePolicy::Shared);
        assert_eq!(wave.assignments[1].task_id, "t2");
        assert_eq!(wave.assignments[1].recommended_worktree, WorktreePolicy::Shared);
        assert_eq!(wave.assignments[2].task_id, "t3");
        assert_eq!(
            wave.assignments[2].recommended_worktree,
            WorktreePolicy::Isolated
        );
        // t4 is blocked by t1 so it must not be scheduled yet.
        assert!(!wave.assignments.iter().any(|a| a.task_id == "t4"));
    }

    #[test]
    fn adaptive_scheduler_recommends_spawn_when_capacity_exhausted() {
        let mut plan = VersionedPlan::new();
        plan.items = vec![
            item("t1", "high", &[], &[]),
            item("t2", "high", &[], &[]),
        ];
        plan.item_metadata.insert(
            "t2".to_string(),
            PlanItemMeta {
                required_capabilities: vec!["security".to_string()],
                ..Default::default()
            },
        );
        let workers = vec![worker("w1", &[], 0)];
        let wave = AdaptiveScheduler::schedule_wave(&plan, &workers, 4, 1_000);
        assert_eq!(wave.assignments.len(), 1);
        assert_eq!(wave.assignments[0].task_id, "t1");
        assert_eq!(wave.spawn_recommendations.len(), 1);
        assert_eq!(wave.spawn_recommendations[0].for_task_id, "t2");
        assert_eq!(
            wave.spawn_recommendations[0].required_capabilities,
            vec!["security".to_string()]
        );
    }

    #[test]
    fn decompose_task_wires_parent_dependency_and_rejects_stale_version() {
        let mut plan = VersionedPlan::new();
        plan.items = vec![item("root", "high", &[], &[])];
        plan.version = 3;

        let err = decompose_task(
            &mut plan,
            "root",
            vec![(item("sub-1", "high", &[], &[]), PlanItemMeta::default())],
            Some(2),
        )
        .unwrap_err();
        assert!(err.contains("version mismatch"));

        let new_ver = decompose_task(
            &mut plan,
            "root",
            vec![
                (item("sub-1", "high", &[], &[]), PlanItemMeta::default()),
                (item("sub-2", "high", &["sub-1"], &[]), PlanItemMeta::default()),
            ],
            Some(3),
        )
        .unwrap();
        assert_eq!(new_ver, 4);
        let root = plan.items.iter().find(|i| i.id == "root").unwrap();
        assert_eq!(root.blocked_by, vec!["sub-2".to_string()]);
        assert_eq!(
            plan.item_metadata.get("sub-1").unwrap().parent_task_id.as_deref(),
            Some("root")
        );
    }

    #[test]
    fn backoff_and_dead_letter_tasks_are_skipped_until_ready() {
        let mut plan = VersionedPlan::new();
        plan.items = vec![
            item("t-backoff", "high", &[], &[]),
            item("t-dlq", "high", &[], &[]),
        ];
        plan.task_progress.insert(
            "t-backoff".to_string(),
            SwarmTaskProgress {
                next_retry_after_unix_ms: Some(5_000),
                ..Default::default()
            },
        );
        plan.task_progress.insert(
            "t-dlq".to_string(),
            SwarmTaskProgress {
                dead_lettered: Some(true),
                ..Default::default()
            },
        );

        let workers = vec![worker("w1", &[], 0)];
        let early = AdaptiveScheduler::schedule_wave(&plan, &workers, 4, 2_000);
        assert!(early.assignments.is_empty());

        let ready = AdaptiveScheduler::schedule_wave(&plan, &workers, 4, 6_000);
        assert_eq!(ready.assignments.len(), 1);
        assert_eq!(ready.assignments[0].task_id, "t-backoff");
    }

    #[test]
    fn unhealthy_worker_tasks_are_reassigned() {
        let mut plan = VersionedPlan::new();
        let mut t1 = item("t1", "high", &[], &[]);
        t1.assigned_to = Some("dead-w".to_string());
        t1.status = "running".to_string();
        plan.items = vec![t1];

        let mut unhealthy = HashSet::new();
        unhealthy.insert("dead-w".to_string());
        let workers = vec![worker("healthy-w", &[], 0)];

        let reassignments =
            plan_reassignments_for_unhealthy_workers(&plan, &unhealthy, &workers, 1_000);
        assert_eq!(reassignments.len(), 1);
        assert_eq!(reassignments[0].task_id, "t1");
        assert_eq!(reassignments[0].session_id, "healthy-w");
    }
}
