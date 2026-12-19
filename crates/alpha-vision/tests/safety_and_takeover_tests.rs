use alpha_vision::AlphaVisionRuntime;
use alpha_vision::config::{AlphaVisionConfig, VisionProviderKind};
use alpha_vision::platform::{CaptureTarget, DesktopAction, DesktopBackend, MouseButton, Rect, mock::MockDesktopBackend};
use alpha_vision::providers::{VisionModelRouter, VisionPlannerRequest};
use alpha_vision::safety::{ActionExecutionContext, PhysicalConfirmationGate, SafetyError, SessionState};
use std::sync::Arc;

fn make_runtime() -> (AlphaVisionRuntime, Arc<MockDesktopBackend>) {
    let backend = Arc::new(MockDesktopBackend::new());
    let mut cfg = AlphaVisionConfig::default();
    cfg.enabled = true;
    let rt = AlphaVisionRuntime::with_backend(cfg, backend.clone());
    (rt, backend)
}

#[test]
fn state_machine_observe_act_and_lease_coordination() {
    let (rt, backend) = make_runtime();
    assert_eq!(rt.status().safety.state, SessionState::Idle);

    rt.acquire_lease("desktop_operator").unwrap();
    // Another uncoordinated agent cannot steal control while lease is active
    let conflict = rt.acquire_lease("rogue_agent").unwrap_err();
    assert!(matches!(conflict, SafetyError::LeaseConflict { .. }));

    let frame = rt
        .observe("desktop_operator", CaptureTarget::PrimaryMonitor, None)
        .unwrap();
    assert!(frame.byte_len > 0);
    assert_eq!(rt.status().safety.state, SessionState::Idle);

    let fg = backend.foreground_window().unwrap();
    let state = rt
        .act(
            DesktopAction::Click {
                x: 320,
                y: 240,
                button: MouseButton::Left,
                double: false,
            },
            ActionExecutionContext {
                agent_id: "desktop_operator".to_string(),
                reference_frame_id: Some(frame.frame_id),
                expected_window_id: Some(fg.id),
                expected_window_rect: Some(fg.rect),
                explicit_destructive: false,
            },
            None,
        )
        .unwrap();
    assert_eq!(state, SessionState::Idle);
    assert_eq!(backend.recorded_actions().len(), 1);

    // Explicit handoff succeeds
    rt.handoff_lease("desktop_operator", "verification_agent")
        .unwrap();
}

#[test]
fn physical_human_takeover_pauses_and_releases_inputs() {
    let (rt, backend) = make_runtime();
    let frame = rt.observe("agent_1", CaptureTarget::PrimaryMonitor, None).unwrap();
    let fg = backend.foreground_window().unwrap();

    // First synthetic move sets baseline cursor
    rt.act(
        DesktopAction::MoveMouse { x: 320, y: 240 },
        ActionExecutionContext {
            agent_id: "agent_1".to_string(),
            reference_frame_id: Some(frame.frame_id),
            expected_window_id: Some(fg.id),
            expected_window_rect: Some(fg.rect),
            explicit_destructive: false,
        },
        None,
    )
    .unwrap();

    // Physical human moves mouse significantly
    backend.simulate_physical_mouse_move(900, 600);

    let err = rt
        .act(
            DesktopAction::Click {
                x: 320,
                y: 240,
                button: MouseButton::Left,
                double: false,
            },
            ActionExecutionContext {
                agent_id: "agent_1".to_string(),
                reference_frame_id: Some(frame.frame_id),
                expected_window_id: Some(fg.id),
                expected_window_rect: Some(fg.rect),
                explicit_destructive: false,
            },
            None,
        )
        .unwrap_err();
    assert!(matches!(err, SafetyError::PhysicalTakeoverDetected(_)));
    assert_eq!(rt.status().safety.state, SessionState::Paused);
    assert!(backend.released_inputs_count() >= 1);
}

#[test]
fn double_escape_triggers_emergency_stop_and_releases_inputs() {
    let (rt, backend) = make_runtime();
    assert!(!rt.record_escape_press(1000));
    assert!(rt.record_escape_press(1350));
    assert_eq!(rt.status().safety.state, SessionState::Stopped);
    assert!(backend.released_inputs_count() >= 1);

    let err = rt.resume("agent_1").unwrap_err();
    assert!(matches!(err, SafetyError::EmergencyStopActive(_)));
}

#[test]
fn destructive_action_enters_reviewing_and_cannot_be_bypassed() {
    let (rt, backend) = make_runtime();
    let frame = rt.observe("agent_1", CaptureTarget::PrimaryMonitor, None).unwrap();
    let fg = backend.foreground_window().unwrap();

    let err = rt
        .act(
            DesktopAction::KeyCombo {
                keys: vec!["Alt".to_string(), "F4".to_string()],
            },
            ActionExecutionContext {
                agent_id: "agent_1".to_string(),
                reference_frame_id: Some(frame.frame_id),
                expected_window_id: Some(fg.id),
                expected_window_rect: Some(fg.rect),
                explicit_destructive: false,
            },
            None,
        )
        .unwrap_err();
    assert!(matches!(err, SafetyError::PhysicalConfirmationRequired(_)));
    assert_eq!(rt.status().safety.state, SessionState::Reviewing);
    let ticket_id = rt.status().safety.pending_confirmation.unwrap().ticket_id;

    // Cannot bypass via resume()
    assert!(matches!(
        rt.resume("agent_1"),
        Err(SafetyError::PhysicalConfirmationRequired(_))
    ));
    // Cannot bypass via false physical flag
    assert!(PhysicalConfirmationGate::mint_physical_approval(ticket_id, false).is_err());

    // Physical confirmation succeeds
    let final_state = rt.confirm_pending_physically(ticket_id, true).unwrap();
    assert_eq!(final_state, SessionState::Idle);
    assert_eq!(backend.recorded_actions().len(), 1);
}

#[test]
fn stale_coordinates_and_changed_window_geometry_are_rejected() {
    let (rt, backend) = make_runtime();
    let frame = rt.observe("agent_1", CaptureTarget::PrimaryMonitor, None).unwrap();
    let fg = backend.foreground_window().unwrap();

    // Window moves before action executes
    backend.move_foreground_window(Rect {
        x: 200,
        y: 120,
        width: 1024,
        height: 700,
    });
    let err = rt
        .act(
            DesktopAction::Click {
                x: 100,
                y: 100,
                button: MouseButton::Left,
                double: false,
            },
            ActionExecutionContext {
                agent_id: "agent_1".to_string(),
                reference_frame_id: Some(frame.frame_id),
                expected_window_id: Some(fg.id),
                expected_window_rect: Some(fg.rect),
                explicit_destructive: false,
            },
            None,
        )
        .unwrap_err();
    assert!(matches!(err, SafetyError::WindowGeometryChanged(_)));

    // Missing reference_frame_id is rejected
    let err2 = rt
        .act(
            DesktopAction::Click {
                x: 100,
                y: 100,
                button: MouseButton::Left,
                double: false,
            },
            ActionExecutionContext {
                agent_id: "agent_1".to_string(),
                reference_frame_id: None,
                expected_window_id: None,
                expected_window_rect: None,
                explicit_destructive: false,
            },
            None,
        )
        .unwrap_err();
    assert!(matches!(err2, SafetyError::StaleCoordinates(_)));
}

#[test]
fn sensitive_app_blocked_and_privacy_redacted_and_local_only_enforced() {
    let (rt, backend) = make_runtime();
    let frame = rt.observe("agent_1", CaptureTarget::PrimaryMonitor, None).unwrap();
    // 1Password window (id 202) in MockDesktopBackend should be masked in redacted_regions
    assert!(!frame.redacted_regions.is_empty());

    // Focusing 1Password blocks actions against it
    backend.focus_sensitive_window(202);
    let err = rt
        .act(
            DesktopAction::TypeText {
                text: "secret".to_string(),
            },
            ActionExecutionContext {
                agent_id: "agent_1".to_string(),
                reference_frame_id: Some(frame.frame_id),
                expected_window_id: None,
                expected_window_rect: None,
                explicit_destructive: false,
            },
            None,
        )
        .unwrap_err();
    assert!(matches!(err, SafetyError::SensitiveAppBlocked(_)));

    // Local-only privacy policy blocks remote DeepSeek endpoint
    let mut cfg = AlphaVisionConfig::default();
    cfg.provider = VisionProviderKind::DeepSeek;
    cfg.privacy.local_only = true;
    let router = VisionModelRouter::new(cfg);
    let err = router
        .build_payload(
            &VisionPlannerRequest {
                instruction: "inspect".to_string(),
                session_active: true,
                active_window_title: None,
                annotations: vec![],
            },
            &frame,
        )
        .unwrap_err();
    assert!(err.to_string().contains("local_only"));
}
