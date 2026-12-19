use alpha_memory::AlphaMemoryEngine;
use alpha_product::{
    AttachedVisionVerification, DocKind, IntakeMode, ProductLifecycleEngine, ProductRoadmap,
    QualityGateKind, QualityGateState, RoadmapItem, RoadmapItemStatus, RoadmapTrack, Complexity,
    evaluate_release_readiness, record_scenario_c_vision_verification, roadmap_to_versioned_plan,
    run_scenario_a_repo_understanding, run_scenario_b_prepare_task_execution,
    run_scenario_d_failure_recovery, validate_roadmap,
};
use alpha_swarm_core::RetryPolicy;
use std::fs;
use tempfile::tempdir;

fn seed_sample_repo(dir: &std::path::Path) {
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"sample-app\"\nversion = \"1.2.3\"\n",
    )
    .unwrap();
    fs::write(dir.join("README.md"), "# Sample App\n\nReal sample.\n").unwrap();
    fs::write(dir.join("LICENSE"), "MIT License\n").unwrap();
    fs::write(
        dir.join("src/main.rs"),
        "pub fn auth_login() {}\n// TODO: tighten rate limit\nfn main() { auth_login(); }\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/api.rs"),
        "pub fn health() -> &'static str { \"ok\" }\n",
    )
    .unwrap();
    fs::write(
        dir.join("tests/app_test.rs"),
        "#[test]\nfn smoke() { assert_eq!(1, 1); }\n",
    )
    .unwrap();
}

#[test]
fn scenarios_a_b_c_d_end_to_end_lifecycle() {
    let repo = tempdir().unwrap();
    let alpha_home = tempdir().unwrap();
    seed_sample_repo(repo.path());

    let memory = AlphaMemoryEngine::open(&AlphaMemoryEngine::default_db_path(alpha_home.path())).unwrap();
    let product = ProductLifecycleEngine::new(alpha_home.path());

    // Scenario A: Repository understanding pipeline
    let scen_a = run_scenario_a_repo_understanding(
        &memory,
        &product,
        repo.path(),
        IntakeMode::ExistingRepository,
        None,
    )
    .unwrap();
    assert_eq!(scen_a.product_state.discovery.detected_version.as_deref(), Some("1.2.3"));
    assert_eq!(scen_a.product_state.discovery.debt_markers.len(), 1);
    assert!(!scen_a.initial_context.citations.is_empty());
    assert!(scen_a.product_state.release.requires_human_approval);
    assert!(!scen_a.product_state.release.ready_for_human_signoff);

    // Approve foundation item and verify Scenario B context assembly + graph links
    let pid = &scen_a.project_id;
    let updated = product.approve_item(pid, "rm-foundation-audit", true, Some(1)).unwrap();
    assert!(updated.roadmap.items[0].approved);

    let plan = product.export_plan(pid).unwrap();
    assert_eq!(plan.items.len(), 1);

    let scen_b = run_scenario_b_prepare_task_execution(
        &memory,
        &product,
        pid,
        "rm-foundation-audit",
        None,
    )
    .unwrap();
    assert_eq!(scen_b.owner_role, "architect");
    let graph = memory
        .query_graph(&alpha_memory::GraphQueryOptions {
            project_id: pid.clone(),
            relation: Some("owns_task".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(graph.edges.len(), 1);

    // Scenario C: Attach Vision verification & verify UxVerification gate updated
    let after_c = record_scenario_c_vision_verification(
        &memory,
        &product,
        pid,
        "rm-foundation-audit",
        AttachedVisionVerification {
            task_id: "vt-100".into(),
            passed: true,
            summary: "Verified clean startup screen".into(),
            pixel_diff_ratio: 0.14,
            unexpected_dialog_detected: false,
            verified_at: "2026-12-19T10:00:00Z".into(),
        },
    )
    .unwrap();
    let rm_item = after_c.roadmap.items.iter().find(|i| i.id == "rm-foundation-audit").unwrap();
    assert_eq!(rm_item.vision_verification.as_ref().unwrap().task_id, "vt-100");
    let ux_gate = rm_item.quality_gates.iter().find(|g| g.kind == QualityGateKind::UxVerification).unwrap();
    assert_eq!(ux_gate.state, QualityGateState::Passed);

    // Passing a gate without evidence MUST fail
    assert!(product
        .set_quality_gate(pid, "rm-foundation-audit", QualityGateKind::UnitTests, QualityGateState::Passed, None)
        .is_err());

    // Complete all remaining gates on rm-foundation-audit and verify Completed transition
    for g in QualityGateKind::all() {
        if g == QualityGateKind::UxVerification {
            continue;
        }
        product
            .set_quality_gate(pid, "rm-foundation-audit", g, QualityGateState::Passed, Some("verified".into()))
            .unwrap();
    }
    let done_state = product.load(pid).unwrap().unwrap();
    assert_eq!(
        done_state.roadmap.items.iter().find(|i| i.id == "rm-foundation-audit").unwrap().status,
        RoadmapItemStatus::Completed
    );

    // Scenario D: Context-aware failure recovery
    let policy = RetryPolicy::default();
    let rec1 = run_scenario_d_failure_recovery(
        &memory,
        pid,
        "rm-core-architecture",
        "connection timeout talking to sqlite wal",
        1,
        &policy,
        None,
    )
    .unwrap();
    assert!(rec1.safe_to_retry);
    assert!(rec1.backoff_ms > 0);
    assert!(rec1.similar_failures_found >= 1);

    let rec_dlq = run_scenario_d_failure_recovery(
        &memory,
        pid,
        "rm-core-architecture",
        "connection timeout talking to sqlite wal",
        policy.max_attempts,
        &policy,
        None,
    )
    .unwrap();
    assert!(!rec_dlq.safe_to_retry);
    assert_eq!(rec_dlq.recommended_action, "moved_to_dead_letter");

    // Docs generation & real artifact checksum
    let (_with_doc, readme_draft) = product.generate_doc(pid, DocKind::Readme).unwrap();
    assert!(readme_draft.contains("1.2.3"));
    assert!(readme_draft.contains("LICENSE"));
    let manifest_path = repo.path().join("Cargo.toml");
    let rel = evaluate_release_readiness(&done_state.discovery, &done_state.roadmap, &[manifest_path.as_path()], false);
    assert_eq!(rel.checksums.len(), 1);
    assert_eq!(rel.checksums[0].sha256.len(), 64);
    assert!(rel.requires_human_approval);
}

#[test]
fn detects_roadmap_cycles_and_parallel_file_scope_conflicts() {
    let roadmap = ProductRoadmap {
        items: vec![
            RoadmapItem {
                id: "a".into(),
                track: RoadmapTrack::CoreProduct,
                title: "A".into(),
                objective: "obj".into(),
                user_value: "val".into(),
                priority: 1,
                dependencies: vec!["b".into()],
                file_scope: vec!["src/shared.rs".into()],
                technical_scope: "".into(),
                acceptance_criteria: vec![],
                test_strategy: "".into(),
                risk: "".into(),
                complexity: Complexity::Small,
                approved: true,
                status: RoadmapItemStatus::Approved,
                owner_role: "developer".into(),
                quality_gates: RoadmapItem::default_gates(),
                vision_verification: None,
            },
            RoadmapItem {
                id: "b".into(),
                track: RoadmapTrack::CoreProduct,
                title: "B".into(),
                objective: "obj".into(),
                user_value: "val".into(),
                priority: 1,
                dependencies: vec!["a".into()],
                file_scope: vec!["src/shared.rs".into()],
                technical_scope: "".into(),
                acceptance_criteria: vec![],
                test_strategy: "".into(),
                risk: "".into(),
                complexity: Complexity::Small,
                approved: true,
                status: RoadmapItemStatus::Approved,
                owner_role: "developer".into(),
                quality_gates: RoadmapItem::default_gates(),
                vision_verification: None,
            },
            RoadmapItem {
                id: "c".into(),
                track: RoadmapTrack::Security,
                title: "C".into(),
                objective: "obj".into(),
                user_value: "val".into(),
                priority: 1,
                dependencies: vec![],
                file_scope: vec!["src/shared.rs".into()],
                technical_scope: "".into(),
                acceptance_criteria: vec![],
                test_strategy: "".into(),
                risk: "".into(),
                complexity: Complexity::Small,
                approved: true,
                status: RoadmapItemStatus::Approved,
                owner_role: "security_engineer".into(),
                quality_gates: RoadmapItem::default_gates(),
                vision_verification: None,
            },
        ],
        last_updated: "2026-12-19T00:00:00Z".into(),
    };
    let val = validate_roadmap(&roadmap);
    assert!(!val.valid);
    assert!(val.cycle_ids.contains(&"a".to_string()));
    assert!(!val.file_scope_conflicts.is_empty());
    assert!(roadmap_to_versioned_plan(&roadmap).is_err());
}
