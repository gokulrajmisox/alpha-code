use alpha_vision::AlphaVisionRuntime;
use alpha_vision::agents::{build_desktop_qa_workflow_plan, vision_specialist_profiles};
use alpha_vision::config::AlphaVisionConfig;
use alpha_vision::platform::linux_wayland::linux_wayland_capabilities;
use alpha_vision::platform::linux_x11::linux_x11_capabilities;
use alpha_vision::platform::macos::macos_capabilities;
use alpha_vision::platform::mock::MockDesktopBackend;
use alpha_vision::platform::windows::windows_capabilities;
use alpha_vision::safety::SessionState;
use alpha_vision::ui_server::dispatch_request;
use alpha_plan::cycle_item_ids;
use alpha_plan::orchestrator::{AdaptiveScheduler, WorkerCandidate};
use alpha_swarm_core::AgentRoleKind;
use serde_json::{Value, json};
use std::sync::Arc;

#[test]
fn platform_capabilities_report_honestly_across_oses() {
    let win = windows_capabilities();
    assert!(win.screen_capture && win.mouse_control && win.hud_exclusion);

    let x11 = linux_x11_capabilities(true);
    assert!(x11.screen_capture && x11.mouse_control);

    let wayland = linux_wayland_capabilities(true);
    assert!(wayland.screen_capture);
    // Wayland must honestly report synthetic mouse/keyboard control is unsupported
    assert!(!wayland.mouse_control);
    assert!(!wayland.keyboard_control);
    assert!(!wayland.unsupported_reasons.is_empty());

    let mac = macos_capabilities(true);
    assert!(mac.screen_capture && mac.hud_exclusion);
}

#[test]
fn multi_agent_9_step_desktop_qa_dag_requires_independent_verification() {
    let profiles = vision_specialist_profiles();
    assert_eq!(profiles.len(), 5);
    let operator = profiles
        .iter()
        .find(|p| p.role == AgentRoleKind::DesktopOperator)
        .unwrap();
    assert!(operator.can_mutate_desktop);
    for ro in profiles.iter().filter(|p| p.role != AgentRoleKind::DesktopOperator) {
        assert!(!ro.can_mutate_desktop);
    }

    let mut plan = build_desktop_qa_workflow_plan("Checkout UI", "http://127.0.0.1:3000");
    assert_eq!(plan.items.len(), 9);
    assert!(cycle_item_ids(&plan.items).is_empty());

    let make_worker = |id: &str, caps: Vec<&str>| WorkerCandidate {
        session_id: id.to_string(),
        status: "ready".to_string(),
        capabilities: caps.into_iter().map(str::to_string).collect(),
        active_task_count: 0,
        max_concurrent_tasks: 2,
        subsystem_affinity: vec!["alpha_vision_qa".to_string()],
        touched_files: vec![],
        health_score: 100,
        budget_remaining_ratio: 1.0,
    };

    let workers = vec![
        make_worker("frontend_1", vec!["frontend", "ui"]),
        make_worker("browser_qa_1", vec!["browser_qa"]),
        make_worker("vision_obs_1", vec!["vision_observe"]),
        make_worker("ui_insp_1", vec!["ui_inspection"]),
        make_worker("desk_op_1", vec!["desktop_act"]),
        make_worker("verifier_1", vec!["verification", "visual_qa"]),
    ];

    // Step through the 9-stage DAG wave by wave; t9_verify_final cannot run until t1..t8 are done
    for step in 0..9 {
        let wave = AdaptiveScheduler::schedule_wave(&plan, &workers, 8, 0);
        assert_eq!(wave.assignments.len(), 1, "expected single ready wave at step {step}");
        let assigned_id = wave.assignments[0].task_id.clone();
        if step < 8 {
            assert_ne!(assigned_id, "t9_verify_final");
        } else {
            assert_eq!(assigned_id, "t9_verify_final");
        }
        plan.items
            .iter_mut()
            .find(|i| i.id == assigned_id)
            .unwrap()
            .status = "done".to_string();
    }
}

#[test]
fn ui_server_api_routes_support_observe_confirm_and_emergency_stop() {
    let mut cfg = AlphaVisionConfig::default();
    cfg.enabled = true;
    let rt = Arc::new(AlphaVisionRuntime::with_backend(
        cfg,
        Arc::new(MockDesktopBackend::new()),
    ));

    let (code, _, html) = dispatch_request(&rt, "GET", "/", "");
    assert_eq!(code, "200 OK");
    assert!(html.contains("ALPHA VISION"));
    assert!(html.contains("Physical Human Confirmation Required"));

    let (code, _, obs_body) = dispatch_request(&rt, "POST", "/api/observe", "");
    assert_eq!(code, "200 OK");
    let obs_json: Value = serde_json::from_str(&obs_body).unwrap();
    assert!(obs_json["preview_data_url"]
        .as_str()
        .unwrap()
        .starts_with("data:image/png;base64,"));

    let (code, _, _) = dispatch_request(
        &rt,
        "POST",
        "/api/command",
        &json!({"text":"type echo ok","destructive":true}).to_string(),
    );
    assert_eq!(code, "409 Conflict");
    let ticket_id = rt.status().safety.pending_confirmation.unwrap().ticket_id;

    let (code, _, _) = dispatch_request(
        &rt,
        "POST",
        "/api/confirm",
        &json!({"ticket_id": ticket_id}).to_string(),
    );
    assert_eq!(code, "200 OK");
    assert_eq!(rt.status().safety.state, SessionState::Idle);

    let (code, _, _) = dispatch_request(&rt, "POST", "/api/stop", "");
    assert_eq!(code, "200 OK");
    assert_eq!(rt.status().safety.state, SessionState::Stopped);
}
