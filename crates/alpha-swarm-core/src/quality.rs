use crate::{AgentCapabilities, AgentRoleKind};
use alpha_plan::{PlanItem, PlanItemMeta, VersionedPlan, decompose_task};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationCheckKind {
    Compile,
    TypeCheck,
    Lint,
    UnitTest,
    RegressionTest,
    SecurityAudit,
    PerformanceBenchmark,
    IntegrationTest,
    VisualInspection,
    BrowserQa,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifierProfile {
    pub role: AgentRoleKind,
    pub capabilities: AgentCapabilities,
    pub default_checks: Vec<VerificationCheckKind>,
    pub mandate: &'static str,
}

/// Canonical profiles for the five independent verification roles.
pub fn verifier_profiles() -> Vec<VerifierProfile> {
    vec![
        VerifierProfile {
            role: AgentRoleKind::CodeReviewer,
            capabilities: AgentCapabilities {
                role: AgentRoleKind::CodeReviewer,
                skills: vec!["code_review".into(), "lint".into()],
                allowed_tools: Some(vec!["read".into(), "grep".into(), "bash".into()]),
                max_concurrent_tasks: 2,
                can_delegate: false,
                can_mutate_plan: false,
                can_manage_worktrees: false,
            },
            default_checks: vec![VerificationCheckKind::Lint, VerificationCheckKind::TypeCheck],
            mandate: "Review diff quality, invariants, modularity, and lint compliance.",
        },
        VerifierProfile {
            role: AgentRoleKind::QaEngineer,
            capabilities: AgentCapabilities {
                role: AgentRoleKind::QaEngineer,
                skills: vec!["qa".into(), "testing".into(), "regression".into()],
                allowed_tools: Some(vec!["read".into(), "grep".into(), "bash".into()]),
                max_concurrent_tasks: 2,
                can_delegate: false,
                can_mutate_plan: false,
                can_manage_worktrees: false,
            },
            default_checks: vec![
                VerificationCheckKind::UnitTest,
                VerificationCheckKind::RegressionTest,
            ],
            mandate: "Execute automated unit and regression suites; verify edge cases.",
        },
        VerifierProfile {
            role: AgentRoleKind::SecurityAuditor,
            capabilities: AgentCapabilities {
                role: AgentRoleKind::SecurityAuditor,
                skills: vec!["security".into(), "audit".into()],
                allowed_tools: Some(vec!["read".into(), "grep".into(), "bash".into()]),
                max_concurrent_tasks: 2,
                can_delegate: false,
                can_mutate_plan: false,
                can_manage_worktrees: false,
            },
            default_checks: vec![VerificationCheckKind::SecurityAudit],
            mandate: "Audit secrets, injection vectors, unsafe blocks, and auth boundaries.",
        },
        VerifierProfile {
            role: AgentRoleKind::PerformanceAnalyst,
            capabilities: AgentCapabilities {
                role: AgentRoleKind::PerformanceAnalyst,
                skills: vec!["performance".into(), "benchmark".into()],
                allowed_tools: Some(vec!["read".into(), "grep".into(), "bash".into()]),
                max_concurrent_tasks: 2,
                can_delegate: false,
                can_mutate_plan: false,
                can_manage_worktrees: false,
            },
            default_checks: vec![VerificationCheckKind::PerformanceBenchmark],
            mandate: "Measure CPU, RAM, latency, and allocation regressions.",
        },
        VerifierProfile {
            role: AgentRoleKind::IntegrationVerifier,
            capabilities: AgentCapabilities {
                role: AgentRoleKind::IntegrationVerifier,
                skills: vec!["integration".into(), "compile".into()],
                allowed_tools: Some(vec!["read".into(), "grep".into(), "bash".into()]),
                max_concurrent_tasks: 2,
                can_delegate: false,
                can_mutate_plan: false,
                can_manage_worktrees: false,
            },
            default_checks: vec![
                VerificationCheckKind::Compile,
                VerificationCheckKind::IntegrationTest,
            ],
            mandate: "Verify cross-module compilation, merge safety, and integration tests.",
        },
    ]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingSeverity {
    Info,
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QualityFinding {
    pub finding_id: String,
    pub role: AgentRoleKind,
    pub check_kind: VerificationCheckKind,
    pub severity: FindingSeverity,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u64>,
    pub title: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_fix: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckExecutionResult {
    pub check_kind: VerificationCheckKind,
    pub command: String,
    pub exit_code: i32,
    pub passed: bool,
    pub duration_ms: u64,
    pub summary_tail: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationSubmission {
    pub task_id: String,
    pub implementer_session_id: String,
    pub verifier_session_id: String,
    pub verifier_role: AgentRoleKind,
    pub checks: Vec<CheckExecutionResult>,
    pub findings: Vec<QualityFinding>,
    pub approved: bool,
    pub submitted_at_unix_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompletionGatePolicy {
    pub require_independent_verifier: bool,
    pub required_checks: Vec<VerificationCheckKind>,
    pub required_roles: Vec<AgentRoleKind>,
    pub block_on_min_severity: FindingSeverity,
}

impl Default for CompletionGatePolicy {
    fn default() -> Self {
        Self {
            require_independent_verifier: true,
            required_checks: vec![
                VerificationCheckKind::Compile,
                VerificationCheckKind::UnitTest,
            ],
            required_roles: vec![AgentRoleKind::CodeReviewer, AgentRoleKind::QaEngineer],
            block_on_min_severity: FindingSeverity::High,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompletionVerdict {
    VerifiedComplete {
        verifier_sessions: Vec<String>,
        checks_passed: usize,
    },
    RejectedSelfVerification {
        reason: String,
    },
    PendingVerification {
        missing_roles: Vec<AgentRoleKind>,
        missing_checks: Vec<VerificationCheckKind>,
    },
    Failed {
        blocking_findings: Vec<QualityFinding>,
        failed_checks: Vec<CheckExecutionResult>,
        corrective_tasks: Vec<(PlanItem, PlanItemMeta)>,
    },
}

#[derive(Clone, Debug, Default)]
struct TaskQualityRecord {
    implementer_session_id: String,
    policy: CompletionGatePolicy,
    submissions: Vec<VerificationSubmission>,
}

#[derive(Clone, Debug, Default)]
pub struct QualityEngine {
    tasks: HashMap<String, TaskQualityRecord>,
}

impl QualityEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_task(
        &mut self,
        task_id: impl Into<String>,
        implementer_session_id: impl Into<String>,
        policy: CompletionGatePolicy,
    ) {
        self.tasks.insert(
            task_id.into(),
            TaskQualityRecord {
                implementer_session_id: implementer_session_id.into(),
                policy,
                submissions: Vec::new(),
            },
        );
    }

    pub fn submit_verification(&mut self, submission: VerificationSubmission) -> Result<(), String> {
        let record = self
            .tasks
            .get_mut(&submission.task_id)
            .ok_or_else(|| format!("Unknown task '{}' in QualityEngine.", submission.task_id))?;

        if record.policy.require_independent_verifier
            && submission.verifier_session_id == record.implementer_session_id
        {
            return Err(format!(
                "Self-verification rejected: session '{}' cannot verify its own task '{}'.",
                submission.verifier_session_id, submission.task_id
            ));
        }
        if submission.verifier_session_id == submission.implementer_session_id
            && record.policy.require_independent_verifier
        {
            return Err("Independent verifier required.".to_string());
        }

        record.submissions.push(submission);
        Ok(())
    }

    pub fn evaluate_completion(&self, task_id: &str) -> CompletionVerdict {
        let Some(record) = self.tasks.get(task_id) else {
            return CompletionVerdict::RejectedSelfVerification {
                reason: format!("Task '{task_id}' has no registered verification gate."),
            };
        };

        if record.submissions.is_empty() {
            return CompletionVerdict::PendingVerification {
                missing_roles: record.policy.required_roles.clone(),
                missing_checks: record.policy.required_checks.clone(),
            };
        }

        let mut failed_checks = Vec::new();
        let mut blocking_findings = Vec::new();
        let mut passed_checks = HashSet::new();
        let mut approved_roles = HashSet::new();
        let mut verifier_sessions = HashSet::new();
        let mut any_unapproved = false;

        for sub in &record.submissions {
            if record.policy.require_independent_verifier
                && sub.verifier_session_id == record.implementer_session_id
            {
                return CompletionVerdict::RejectedSelfVerification {
                    reason: format!(
                        "Session '{}' attempted to self-verify '{}'.",
                        sub.verifier_session_id, task_id
                    ),
                };
            }
            verifier_sessions.insert(sub.verifier_session_id.clone());
            if sub.approved {
                approved_roles.insert(sub.verifier_role.clone());
            } else {
                any_unapproved = true;
            }
            for check in &sub.checks {
                if check.passed {
                    passed_checks.insert(check.check_kind);
                } else {
                    failed_checks.push(check.clone());
                }
            }
            for finding in &sub.findings {
                if finding.severity >= record.policy.block_on_min_severity {
                    blocking_findings.push(finding.clone());
                }
            }
        }

        if !failed_checks.is_empty() || !blocking_findings.is_empty() || any_unapproved {
            let corrective_tasks =
                build_corrective_tasks(task_id, &failed_checks, &blocking_findings);
            return CompletionVerdict::Failed {
                blocking_findings,
                failed_checks,
                corrective_tasks,
            };
        }

        let missing_roles: Vec<AgentRoleKind> = record
            .policy
            .required_roles
            .iter()
            .filter(|r| !approved_roles.contains(*r))
            .cloned()
            .collect();
        let missing_checks: Vec<VerificationCheckKind> = record
            .policy
            .required_checks
            .iter()
            .filter(|c| !passed_checks.contains(*c))
            .cloned()
            .collect();

        if !missing_roles.is_empty() || !missing_checks.is_empty() {
            return CompletionVerdict::PendingVerification {
                missing_roles,
                missing_checks,
            };
        }

        let mut sessions: Vec<String> = verifier_sessions.into_iter().collect();
        sessions.sort();
        CompletionVerdict::VerifiedComplete {
            verifier_sessions: sessions,
            checks_passed: passed_checks.len(),
        }
    }

    pub fn inject_corrective_tasks(
        plan: &mut VersionedPlan,
        parent_task_id: &str,
        verdict: &CompletionVerdict,
    ) -> Result<Vec<String>, String> {
        let CompletionVerdict::Failed {
            corrective_tasks, ..
        } = verdict
        else {
            return Ok(Vec::new());
        };
        if corrective_tasks.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<String> = corrective_tasks
            .iter()
            .map(|(item, _)| item.id.clone())
            .collect();
        let expected_version = Some(plan.version);
        decompose_task(plan, parent_task_id, corrective_tasks.clone(), expected_version)?;
        Ok(ids)
    }
}

fn build_corrective_tasks(
    parent_task_id: &str,
    failed_checks: &[CheckExecutionResult],
    blocking_findings: &[QualityFinding],
) -> Vec<(PlanItem, PlanItemMeta)> {
    let mut tasks = Vec::new();
    for (idx, check) in failed_checks.iter().enumerate() {
        let id = format!("{parent_task_id}-fix-check-{}", idx + 1);
        tasks.push((
            PlanItem {
                id,
                content: format!(
                    "Fix failed {:?} check (`{}` exit {}): {}",
                    check.check_kind, check.command, check.exit_code, check.summary_tail
                ),
                status: "queued".to_string(),
                priority: "high".to_string(),
                subsystem: Some("quality".to_string()),
                file_scope: Vec::new(),
                blocked_by: Vec::new(),
                assigned_to: None,
            },
            PlanItemMeta {
                parent_task_id: Some(parent_task_id.to_string()),
                verification_required: true,
                ..Default::default()
            },
        ));
    }
    for (idx, finding) in blocking_findings.iter().enumerate() {
        let id = format!("{parent_task_id}-fix-finding-{}", idx + 1);
        let scope = finding.path.iter().cloned().collect();
        tasks.push((
            PlanItem {
                id,
                content: format!(
                    "Resolve [{:?}] {}: {}",
                    finding.severity, finding.title, finding.description
                ),
                status: "queued".to_string(),
                priority: "high".to_string(),
                subsystem: Some("quality".to_string()),
                file_scope: scope,
                blocked_by: Vec::new(),
                assigned_to: None,
            },
            PlanItemMeta {
                parent_task_id: Some(parent_task_id.to_string()),
                verification_required: true,
                ..Default::default()
            },
        ));
    }
    if tasks.is_empty() {
        tasks.push((
            PlanItem {
                id: format!("{parent_task_id}-fix-review-1"),
                content: format!("Address verifier rejection for task '{parent_task_id}'."),
                status: "queued".to_string(),
                priority: "high".to_string(),
                subsystem: Some("quality".to_string()),
                file_scope: Vec::new(),
                blocked_by: Vec::new(),
                assigned_to: None,
            },
            PlanItemMeta {
                parent_task_id: Some(parent_task_id.to_string()),
                verification_required: true,
                ..Default::default()
            },
        ));
    }
    tasks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_five_independent_verifier_profiles_exist() {
        let profiles = verifier_profiles();
        assert_eq!(profiles.len(), 5);
        let roles: HashSet<_> = profiles.into_iter().map(|p| p.role).collect();
        assert!(roles.contains(&AgentRoleKind::CodeReviewer));
        assert!(roles.contains(&AgentRoleKind::QaEngineer));
        assert!(roles.contains(&AgentRoleKind::SecurityAuditor));
        assert!(roles.contains(&AgentRoleKind::PerformanceAnalyst));
        assert!(roles.contains(&AgentRoleKind::IntegrationVerifier));
    }

    #[test]
    fn self_verification_is_rejected_and_independent_passes() {
        let mut engine = QualityEngine::new();
        engine.register_task("t1", "worker-1", CompletionGatePolicy::default());

        let self_sub = VerificationSubmission {
            task_id: "t1".into(),
            implementer_session_id: "worker-1".into(),
            verifier_session_id: "worker-1".into(),
            verifier_role: AgentRoleKind::CodeReviewer,
            checks: vec![],
            findings: vec![],
            approved: true,
            submitted_at_unix_ms: 100,
        };
        assert!(engine.submit_verification(self_sub).is_err());

        engine
            .submit_verification(VerificationSubmission {
                task_id: "t1".into(),
                implementer_session_id: "worker-1".into(),
                verifier_session_id: "rev-1".into(),
                verifier_role: AgentRoleKind::CodeReviewer,
                checks: vec![CheckExecutionResult {
                    check_kind: VerificationCheckKind::Compile,
                    command: "cargo check".into(),
                    exit_code: 0,
                    passed: true,
                    duration_ms: 1200,
                    summary_tail: "ok".into(),
                }],
                findings: vec![],
                approved: true,
                submitted_at_unix_ms: 200,
            })
            .unwrap();

        // Still missing QaEngineer and UnitTest
        assert!(matches!(
            engine.evaluate_completion("t1"),
            CompletionVerdict::PendingVerification { .. }
        ));

        engine
            .submit_verification(VerificationSubmission {
                task_id: "t1".into(),
                implementer_session_id: "worker-1".into(),
                verifier_session_id: "qa-1".into(),
                verifier_role: AgentRoleKind::QaEngineer,
                checks: vec![CheckExecutionResult {
                    check_kind: VerificationCheckKind::UnitTest,
                    command: "cargo test".into(),
                    exit_code: 0,
                    passed: true,
                    duration_ms: 2500,
                    summary_tail: "ok".into(),
                }],
                findings: vec![],
                approved: true,
                submitted_at_unix_ms: 300,
            })
            .unwrap();

        assert_eq!(
            engine.evaluate_completion("t1"),
            CompletionVerdict::VerifiedComplete {
                verifier_sessions: vec!["qa-1".into(), "rev-1".into()],
                checks_passed: 2,
            }
        );
    }

    #[test]
    fn failed_check_generates_and_injects_corrective_tasks() {
        let mut engine = QualityEngine::new();
        engine.register_task("t1", "worker-1", CompletionGatePolicy::default());
        engine
            .submit_verification(VerificationSubmission {
                task_id: "t1".into(),
                implementer_session_id: "worker-1".into(),
                verifier_session_id: "qa-1".into(),
                verifier_role: AgentRoleKind::QaEngineer,
                checks: vec![CheckExecutionResult {
                    check_kind: VerificationCheckKind::UnitTest,
                    command: "cargo test".into(),
                    exit_code: 101,
                    passed: false,
                    duration_ms: 900,
                    summary_tail: "1 failed".into(),
                }],
                findings: vec![QualityFinding {
                    finding_id: "f1".into(),
                    role: AgentRoleKind::SecurityAuditor,
                    check_kind: VerificationCheckKind::SecurityAudit,
                    severity: FindingSeverity::Critical,
                    path: Some("src/auth.rs".into()),
                    line: Some(42),
                    title: "Missing signature check".into(),
                    description: "Verify HMAC before trusting token".into(),
                    suggested_fix: None,
                }],
                approved: false,
                submitted_at_unix_ms: 200,
            })
            .unwrap();

        let verdict = engine.evaluate_completion("t1");
        assert!(matches!(verdict, CompletionVerdict::Failed { .. }));

        let mut plan = VersionedPlan::new();
        plan.items.push(PlanItem {
            id: "t1".into(),
            content: "Implement auth".into(),
            status: "running".into(),
            priority: "high".into(),
            subsystem: None,
            file_scope: vec!["src/auth.rs".into()],
            blocked_by: vec![],
            assigned_to: Some("worker-1".into()),
        });
        let injected = QualityEngine::inject_corrective_tasks(&mut plan, "t1", &verdict).unwrap();
        assert_eq!(injected.len(), 2);
        assert_eq!(plan.items.len(), 3);
    }
}
