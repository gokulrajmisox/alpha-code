use alpha_plan::{
    AdaptiveScheduler, PlanItem, PlanItemMeta, TaskCheckpoint, VersionedPlan, WorkerCandidate,
    decompose_task, plan_reassignments_for_unhealthy_workers,
};
use alpha_swarm_core::{
    AgentCapabilities, AgentRoleKind, AgentSupervisor, BroadcastScope, CheckExecutionResult,
    CollaborationCoordinator, CommRosterMember, CompletionGatePolicy, CompletionVerdict,
    DelegationError, DelegationPolicy, ExecutionBudget, FailureRecoveryAction, FileAccessIntentMode,
    FileIntentRecord, FindingSeverity, LeaseAcquisitionResult, QualityEngine, QualityFinding,
    ResilienceManager, ResilienceSnapshot, RetryPolicy, SupervisorConfig, SwarmCommHub,
    SwarmEnvelope, SwarmLifecycleStatus, SwarmMemberRecord, SwarmMessagePayload, SwarmRole,
    VerificationCheckKind, VerificationSubmission, extract_symbols_in_range, inspect_unified_diff,
    verifier_profiles,
};
use std::collections::HashSet;
use std::process::Command;
use std::time::Instant;

fn make_item(id: &str, priority: &str, blocked_by: &[&str], scope: &[&str]) -> PlanItem {
    PlanItem {
        id: id.into(),
        content: format!("Task {id}"),
        status: "queued".into(),
        priority: priority.into(),
        subsystem: None,
        file_scope: scope.iter().map(|s| s.to_string()).collect(),
        blocked_by: blocked_by.iter().map(|s| s.to_string()).collect(),
        assigned_to: None,
    }
}

fn make_worker(id: &str, caps: &[&str], active: usize) -> WorkerCandidate {
    WorkerCandidate {
        session_id: id.into(),
        status: "ready".into(),
        capabilities: caps.iter().map(|s| s.to_string()).collect(),
        active_task_count: active,
        max_concurrent_tasks: 2,
        subsystem_affinity: vec![],
        touched_files: vec![],
        health_score: 100,
        budget_remaining_ratio: 1.0,
    }
}

#[test]
fn test_01_parallel_task_execution() {
    let mut plan = VersionedPlan::new();
    plan.items = vec![
        make_item("a", "high", &[], &["src/a.rs"]),
        make_item("b", "high", &[], &["src/b.rs"]),
        make_item("c", "medium", &["a", "b"], &["src/c.rs"]),
    ];
    let workers = vec![make_worker("w1", &[], 0), make_worker("w2", &[], 0)];
    let wave = AdaptiveScheduler::schedule_wave(&plan, &workers, 4, 1_000);
    assert_eq!(wave.assignments.len(), 2);
    assert_ne!(wave.assignments[0].session_id, wave.assignments[1].session_id);
    assert!(!wave.assignments.iter().any(|a| a.task_id == "c"));
}

#[test]
fn test_02_dynamic_spawning() {
    let mut plan = VersionedPlan::new();
    plan.items = vec![
        make_item("t1", "high", &[], &[]),
        make_item("t2", "high", &[], &[]),
        make_item("t3", "high", &[], &[]),
        make_item("t4", "high", &[], &[]),
    ];
    let workers = vec![make_worker("w1", &[], 0)]; // capacity 2
    let wave = AdaptiveScheduler::schedule_wave(&plan, &workers, 3, 1_000);
    assert_eq!(wave.assignments.len(), 2);
    assert_eq!(wave.spawn_recommendations.len(), 2);
}

#[test]
fn test_03_nested_delegation_limits() {
    let mut sup = AgentSupervisor::new(SupervisorConfig {
        delegation_policy: DelegationPolicy {
            max_depth: 2,
            max_children_per_agent: 2,
            max_total_agents: 8,
            allow_plan_delegation: false,
        },
        ..Default::default()
    });
    sup.register_agent(
        "root".into(),
        None,
        AgentCapabilities::coordinator_default(),
        ExecutionBudget::default(),
        0,
    );
    let child_caps = AgentCapabilities {
        allowed_tools: Some(vec!["read".into()]),
        can_delegate: true,
        ..Default::default()
    };
    let g1 = sup.evaluate_delegation("root", &child_caps).unwrap();
    sup.register_agent(
        "d1".into(),
        Some("root".into()),
        g1.granted_capabilities,
        ExecutionBudget::default(),
        0,
    );
    let g2 = sup.evaluate_delegation("d1", &child_caps).unwrap();
    assert!(!g2.granted_capabilities.can_delegate);
    sup.register_agent(
        "d2".into(),
        Some("d1".into()),
        g2.granted_capabilities,
        ExecutionBudget::default(),
        0,
    );
    assert_eq!(
        sup.evaluate_delegation("d2", &AgentCapabilities::default()),
        Err(DelegationError::CallerCannotDelegate("d2".into()))
    );
}

#[test]
fn test_04_message_delivery_ordering_and_non_blocking() {
    let mut hub = SwarmCommHub::new();
    let roster = vec![
        CommRosterMember {
            session_id: "coord".into(),
            parent_session_id: None,
            role: AgentRoleKind::Coordinator,
            worktree_path: None,
        },
        CommRosterMember {
            session_id: "w1".into(),
            parent_session_id: Some("coord".into()),
            role: AgentRoleKind::Worker,
            worktree_path: Some("/wt/1".into()),
        },
        CommRosterMember {
            session_id: "w2".into(),
            parent_session_id: Some("coord".into()),
            role: AgentRoleKind::Worker,
            worktree_path: Some("/wt/1".into()),
        },
    ];
    hub.subscribe_topic("w1", "s1", "ci");
    hub.subscribe_topic("w2", "s1", "ci");

    let e1 = SwarmEnvelope {
        envelope_id: "e1".into(),
        idempotency_key: Some("k1".into()),
        swarm_id: "s1".into(),
        from_session_id: "w1".into(),
        seq: 0,
        timestamp_unix_ms: 100,
        urgent: false,
        payload: SwarmMessagePayload::Topic {
            topic: "ci".into(),
            body: "build ok".into(),
            tldr: None,
        },
    };
    let out1 = hub.publish(e1.clone(), &roster);
    assert!(!out1.deduplicated);
    assert_eq!(out1.seq, 1);
    assert_eq!(out1.delivered_recipients, vec!["w2".to_string()]);

    let out_dup = hub.publish(e1, &roster);
    assert!(out_dup.deduplicated);

    let out2 = hub.publish(
        SwarmEnvelope {
            envelope_id: "e2".into(),
            idempotency_key: None,
            swarm_id: "s1".into(),
            from_session_id: "w1".into(),
            seq: 0,
            timestamp_unix_ms: 110,
            urgent: false,
            payload: SwarmMessagePayload::ScopedBroadcast {
                scope: BroadcastScope::Worktree("/wt/1".into()),
                body: "sync".into(),
                tldr: None,
            },
        },
        &roster,
    );
    assert_eq!(out2.seq, 2);
}

#[test]
fn test_05_agent_crash_recovery_and_lease_release() {
    let mut sup = AgentSupervisor::new(SupervisorConfig::default());
    sup.register_agent(
        "w1".into(),
        None,
        AgentCapabilities::default(),
        ExecutionBudget::default(),
        0,
    );
    sup.start_task("w1", "t1".into(), 10);
    sup.record_checkpoint(
        "w1",
        TaskCheckpoint {
            checkpoint_id: "cp-crash".into(),
            created_at_unix_ms: 50,
            summary: "index built".into(),
            ..Default::default()
        },
    );
    let mut collab = CollaborationCoordinator::new();
    let _ = collab.acquire_lease("w1", "src/lib.rs", true, None, vec![], 10_000, 10);

    let cp = sup.mark_crashed("w1").unwrap();
    assert_eq!(cp.checkpoint_id, "cp-crash");
    assert_eq!(collab.release_all_for_session("w1"), 1);

    let mut plan = VersionedPlan::new();
    let mut t1 = make_item("t1", "high", &[], &[]);
    t1.status = "running".into();
    t1.assigned_to = Some("w1".into());
    plan.items.push(t1);
    let mut dead = HashSet::new();
    dead.insert("w1".into());
    let reassignments =
        plan_reassignments_for_unhealthy_workers(&plan, &dead, &[make_worker("w2", &[], 0)], 100);
    assert_eq!(reassignments.len(), 1);
    assert_eq!(reassignments[0].session_id, "w2");
}

#[test]
fn test_06_coordinator_crash_preserves_workers_and_ownership() {
    let mut mgr = ResilienceManager::new("s1");
    let mut plan = VersionedPlan::new();
    let mut t_live = make_item("t-live", "high", &[], &[]);
    t_live.status = "running".into();
    t_live.assigned_to = Some("w-live".into());
    plan.items.push(t_live);

    let mut members = vec![SwarmMemberRecord {
        session_id: "w-live".into(),
        working_dir: None,
        swarm_id: Some("s1".into()),
        swarm_enabled: true,
        status: SwarmLifecycleStatus::Running,
        detail: None,
        task_label: None,
        friendly_name: None,
        report_back_to_session_id: Some("coord-old".into()),
        latest_completion_report: None,
        role: SwarmRole::Agent,
        is_headless: true,
    }];
    let outcome = mgr.recover_coordinator_restart(
        &mut plan,
        &mut members,
        Some("coord-old"),
        "coord-new",
        500,
    );
    assert_eq!(outcome.reattached_worker_ids, vec!["w-live".to_string()]);
    assert_eq!(outcome.preserved_task_assignments, vec!["t-live".to_string()]);
}

#[test]
fn test_07_recovery_backoff_dlq_and_checkpoint_resumption() {
    let mut mgr = ResilienceManager::new("s1");
    let mut plan = VersionedPlan::new();
    plan.items.push(make_item("t1", "high", &[], &[]));
    let policy = RetryPolicy {
        max_attempts: 1,
        base_delay_ms: 500,
        max_delay_ms: 5_000,
        backoff_multiplier: 2,
        jitter_ms: 0,
    };
    assert!(matches!(
        mgr.handle_task_failure(&mut plan, "t1", "w1", "e1", &policy, 100)
            .unwrap(),
        FailureRecoveryAction::ScheduleRetry { .. }
    ));
    assert!(matches!(
        mgr.handle_task_failure(&mut plan, "t1", "w2", "e2", &policy, 1_000)
            .unwrap(),
        FailureRecoveryAction::MovedToDeadLetter(_)
    ));
    let snap: ResilienceSnapshot = mgr.snapshot();
    assert_eq!(snap.dead_letter_queue.len(), 1);
}

#[test]
fn test_08_simultaneous_file_edits_and_symbol_conflicts() {
    let mut collab = CollaborationCoordinator::new();
    let syms = extract_symbols_in_range("src/a.rs", "pub fn foo() {}\npub fn bar() {}\n", None);
    assert_eq!(syms.len(), 2);

    assert!(matches!(
        collab.acquire_lease("w1", "src/a.rs", true, None, vec!["foo".into()], 5_000, 100),
        LeaseAcquisitionResult::Granted(_)
    ));
    assert!(matches!(
        collab.acquire_lease("w2", "src/a.rs", true, None, vec!["bar".into()], 5_000, 100),
        LeaseAcquisitionResult::Granted(_)
    ));
    let conflicts = collab.declare_intent(
        FileIntentRecord {
            session_id: "w1".into(),
            path: "src/a.rs".into(),
            mode: FileAccessIntentMode::Write,
            line_range: Some((1, 1)),
            symbols: vec!["foo".into()],
            intent: None,
            declared_at_unix_ms: 100,
            expires_at_unix_ms: 5_000,
        },
        100,
    );
    assert!(conflicts.is_empty());
}

#[test]
fn test_09_real_git_merge_conflict_validation() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let run_git = |args: &[&str]| {
        let out = Command::new("git").current_dir(dir).args(args).output().unwrap();
        assert!(out.status.success(), "git {:?} failed", args);
        out
    };
    run_git(&["init", "-b", "main"]);
    run_git(&["config", "user.name", "Alpha Test"]);
    run_git(&["config", "user.email", "alpha@example.invalid"]);
    std::fs::write(dir.join("shared.txt"), "line1\n").unwrap();
    run_git(&["add", "shared.txt"]);
    run_git(&["commit", "-m", "init"]);

    run_git(&["checkout", "-b", "b1"]);
    std::fs::write(dir.join("shared.txt"), "branch1\n").unwrap();
    run_git(&["commit", "-am", "b1"]);

    run_git(&["checkout", "main"]);
    run_git(&["checkout", "-b", "b2"]);
    std::fs::write(dir.join("shared.txt"), "branch2\n").unwrap();
    run_git(&["commit", "-am", "b2"]);

    let merge_tree = Command::new("git")
        .current_dir(dir)
        .args(["merge-tree", "--write-tree", "b1", "b2"])
        .output()
        .unwrap();
    assert!(!merge_tree.status.success(), "expected merge conflict");

    let diff = inspect_unified_diff("+++ b/shared.txt\n+<<<<<<< HEAD\n+branch1\n");
    assert!(diff.conflict_markers_found);
}

#[test]
fn test_10_task_dependency_scheduling_decomposition_and_cycles() {
    let mut plan = VersionedPlan::new();
    plan.items.push(make_item("root", "high", &[], &[]));
    let err = decompose_task(
        &mut plan,
        "root",
        vec![
            (make_item("s1", "high", &["s2"], &[]), PlanItemMeta::default()),
            (make_item("s2", "high", &["s1"], &[]), PlanItemMeta::default()),
        ],
        Some(0),
    )
    .unwrap_err();
    assert!(err.contains("cycle"));

    let v1 = decompose_task(
        &mut plan,
        "root",
        vec![
            (make_item("s1", "high", &[], &[]), PlanItemMeta::default()),
            (make_item("s2", "high", &["s1"], &[]), PlanItemMeta::default()),
        ],
        Some(0),
    )
    .unwrap();
    assert_eq!(v1, 1);
}

#[test]
fn test_11_independent_verification_and_corrective_tasks() {
    assert_eq!(verifier_profiles().len(), 5);
    let mut engine = QualityEngine::new();
    engine.register_task("t1", "w1", CompletionGatePolicy::default());
    assert!(
        engine
            .submit_verification(VerificationSubmission {
                task_id: "t1".into(),
                implementer_session_id: "w1".into(),
                verifier_session_id: "w1".into(),
                verifier_role: AgentRoleKind::CodeReviewer,
                checks: vec![],
                findings: vec![],
                approved: true,
                submitted_at_unix_ms: 100,
            })
            .is_err()
    );

    engine
        .submit_verification(VerificationSubmission {
            task_id: "t1".into(),
            implementer_session_id: "w1".into(),
            verifier_session_id: "qa-1".into(),
            verifier_role: AgentRoleKind::QaEngineer,
            checks: vec![CheckExecutionResult {
                check_kind: VerificationCheckKind::UnitTest,
                command: "cargo test".into(),
                exit_code: 1,
                passed: false,
                duration_ms: 100,
                summary_tail: "failed".into(),
            }],
            findings: vec![QualityFinding {
                finding_id: "q1".into(),
                role: AgentRoleKind::SecurityAuditor,
                check_kind: VerificationCheckKind::SecurityAudit,
                severity: FindingSeverity::High,
                path: Some("src/lib.rs".into()),
                line: Some(10),
                title: "Issue".into(),
                description: "Fix".into(),
                suggested_fix: None,
            }],
            approved: false,
            submitted_at_unix_ms: 200,
        })
        .unwrap();

    let verdict = engine.evaluate_completion("t1");
    assert!(matches!(verdict, CompletionVerdict::Failed { .. }));
    let mut plan = VersionedPlan::new();
    plan.items.push(make_item("t1", "high", &[], &[]));
    let injected = QualityEngine::inject_corrective_tasks(&mut plan, "t1", &verdict).unwrap();
    assert_eq!(injected.len(), 2);
}

#[test]
fn test_12_long_running_swarm_stability_and_performance_benchmark() {
    let mut plan = VersionedPlan::new();
    for i in 0..200 {
        plan.items
            .push(make_item(&format!("task-{i}"), "high", &[], &[]));
    }
    let workers: Vec<WorkerCandidate> = (0..64)
        .map(|i| make_worker(&format!("w-{i}"), &[], 0))
        .collect();

    let t_sched = Instant::now();
    let wave = AdaptiveScheduler::schedule_wave(&plan, &workers, 64, 1_000);
    let sched_us = t_sched.elapsed().as_micros();
    assert_eq!(wave.assignments.len(), 128);

    let mut hub = SwarmCommHub::new();
    let roster: Vec<CommRosterMember> = (0..64)
        .map(|i| CommRosterMember {
            session_id: format!("w-{i}"),
            parent_session_id: Some("coord".into()),
            role: AgentRoleKind::Worker,
            worktree_path: None,
        })
        .collect();
    let t_comms = Instant::now();
    for i in 0..1200 {
        hub.publish(
            SwarmEnvelope {
                envelope_id: format!("e-{i}"),
                idempotency_key: Some(format!("id-{i}")),
                swarm_id: "bench".into(),
                from_session_id: format!("w-{}", i % 64),
                seq: 0,
                timestamp_unix_ms: i as u64,
                urgent: false,
                payload: SwarmMessagePayload::Direct {
                    to_session_id: "w-0".into(),
                    body: "ping".into(),
                    tldr: None,
                },
            },
            &roster,
        );
    }
    let comms_us = t_comms.elapsed().as_micros();
    assert!(hub.recent_feed(1000).len() <= 512);

    let mut sup = AgentSupervisor::new(SupervisorConfig::default());
    for i in 0..64 {
        sup.register_agent(
            format!("w-{i}"),
            None,
            AgentCapabilities::default(),
            ExecutionBudget::default(),
            0,
        );
    }
    let t_sweep = Instant::now();
    let _ = sup.sweep(10_000);
    let sweep_us = t_sweep.elapsed().as_micros();

    println!(
        "ALPHA_BENCHMARK: schedule_wave_200_tasks_64_workers={}us publish_1200_msgs={}us supervisor_sweep_64_agents={}us",
        sched_us, comms_us, sweep_us
    );
}
