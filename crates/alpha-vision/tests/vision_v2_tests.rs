use alpha_vision::AlphaVisionRuntime;
use alpha_vision::computer_use::{
    AppAdapterKind, ExtendedDesktopAction, ObservePlanActVerifyEngine, PermissionProfile,
    RiskLevel, VisionTaskRequest, classify_action_risk, detect_app_adapter,
    ground_element_by_label, validate_action_against_profile,
};
use alpha_vision::config::AlphaVisionConfig;
use alpha_vision::perception::{
    AccessibilityInspector, AccessibilityNode, AccessibilitySnapshot, OcrEngine, OcrResult,
    TesseractCliOcrEngine, UiElementKind, UiUnderstandingEngine,
};
use alpha_vision::platform::mock::MockDesktopBackend;
use alpha_vision::platform::{DesktopAction, Rect, WindowInfo};
use alpha_vision::ui_server::dispatch_request;
use std::sync::Arc;

struct StaticOcr {
    tsv: &'static str,
}

impl OcrEngine for StaticOcr {
    fn name(&self) -> &str {
        "static-test-ocr"
    }
    fn recognize_png(&self, _png_bytes: &[u8]) -> OcrResult {
        let (blocks, full_text) = TesseractCliOcrEngine::parse_tesseract_tsv(self.tsv);
        OcrResult {
            engine: "static-test-ocr".into(),
            available: true,
            status_message: "ok".into(),
            blocks,
            full_text,
            elapsed_ms: 1,
        }
    }
}

struct StaticA11y {
    root: Option<AccessibilityNode>,
}

impl AccessibilityInspector for StaticA11y {
    fn name(&self) -> &str {
        "static-test-a11y"
    }
    fn inspect_window(&self, window: Option<&WindowInfo>) -> AccessibilitySnapshot {
        let flat_count = self.root.as_ref().map(|r| r.count_nodes()).unwrap_or(0);
        AccessibilitySnapshot {
            engine: "static-test-a11y".into(),
            available: self.root.is_some(),
            status_message: "ok".into(),
            window_title: window.map(|w| w.title.clone()),
            root: self.root.clone(),
            flat_count,
            elapsed_ms: 1,
        }
    }
}

#[test]
fn parses_tesseract_tsv_and_prefers_accessibility_grounding() {
    let tsv = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
5\t1\t1\t1\t1\t1\t10\t20\t40\t16\t95\tSave\n\
5\t1\t1\t1\t2\t1\t10\t50\t80\t16\t91\tSettings\n";
    let (blocks, full) = TesseractCliOcrEngine::parse_tesseract_tsv(tsv);
    assert_eq!(blocks.len(), 2);
    assert_eq!(full, "Save\nSettings");
    assert!((blocks[0].confidence - 0.95).abs() < 0.01);

    let ocr = OcrResult {
        engine: "test".into(),
        available: true,
        status_message: "ok".into(),
        blocks,
        full_text: full,
        elapsed_ms: 1,
    };
    let a11y = AccessibilitySnapshot {
        engine: "test".into(),
        available: true,
        status_message: "ok".into(),
        window_title: Some("Local App - Chromium".into()),
        root: Some(AccessibilityNode {
            id: "btn-save".into(),
            name: "Save".into(),
            control_type: "ControlType.Button".into(),
            value: None,
            states: vec![],
            bbox: Rect { x: 100, y: 200, width: 80, height: 32 },
            is_enabled: true,
            is_focused: false,
            supports_click: true,
            supports_text: false,
            children: vec![],
        }),
        flat_count: 1,
        elapsed_ms: 1,
    };
    let els = UiUnderstandingEngine::analyze(None, &a11y, &ocr);
    let grounded = ground_element_by_label(&els, "save").unwrap();
    assert_eq!(grounded.source, "accessibility");
    assert_eq!(grounded.bbox.x, 100);
    assert_eq!(grounded.kind, UiElementKind::Button);
}

#[test]
fn classifies_risk_levels_and_enforces_permission_profiles() {
    let read_clip = ExtendedDesktopAction::ClipboardRead;
    assert_eq!(classify_action_risk(&read_clip, Some("Editor")).0, RiskLevel::Low);

    let rm_action = ExtendedDesktopAction::Core {
        action: DesktopAction::TypeText { text: "rm -rf /tmp/data".into() },
    };
    assert_eq!(classify_action_risk(&rm_action, Some("Terminal")).0, RiskLevel::Critical);
    let v_trusted = validate_action_against_profile(&rm_action, PermissionProfile::Trusted, Some("Terminal"));
    assert!(!v_trusted.allowed);
    assert!(v_trusted.requires_approval);

    let click_ro = validate_action_against_profile(
        &ExtendedDesktopAction::FindAndClickElement {
            label: "Open".into(),
            prefer_accessibility: true,
        },
        PermissionProfile::ReadOnly,
        Some("Browser"),
    );
    assert!(!click_ro.allowed);

    assert_eq!(detect_app_adapter(Some("Visual Studio Code")), AppAdapterKind::VsCode);
    assert_eq!(detect_app_adapter(Some("Windows PowerShell")), AppAdapterKind::Terminal);
    assert_eq!(detect_app_adapter(Some("Google Chrome")), AppAdapterKind::Browser);
}

#[test]
fn observe_plan_act_verify_detects_unexpected_error_dialog_and_target_mismatch() {
    let backend = Arc::new(MockDesktopBackend::new());
    let runtime = AlphaVisionRuntime::with_backend(AlphaVisionConfig::default(), backend);
    let ok_ocr = StaticOcr {
        tsv: "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
5\t1\t1\t1\t1\t1\t10\t20\t60\t16\t90\tReady\n",
    };
    let err_ocr = StaticOcr {
        tsv: "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n\
5\t1\t1\t1\t1\t1\t10\t20\t80\t16\t99\tError\n\
5\t1\t1\t1\t1\t2\t95\t20\t80\t16\t99\tfailed\n",
    };
    let a11y = StaticA11y {
        root: Some(AccessibilityNode {
            id: "btn-ok".into(),
            name: "Submit".into(),
            control_type: "ControlType.Button".into(),
            value: None,
            states: vec![],
            bbox: Rect { x: 100, y: 100, width: 80, height: 32 },
            is_enabled: true,
            is_focused: false,
            supports_click: true,
            supports_text: false,
            children: vec![],
        }),
    };

    // Target mismatch blocks without executing any action.
    let mismatch = ObservePlanActVerifyEngine::run_task(
        &runtime,
        &VisionTaskRequest {
            task_id: "vt-1".into(),
            objective: "Click Submit".into(),
            target_app: Some("NonExistentApp".into()),
            preconditions: vec![],
            permitted_actions: vec![ExtendedDesktopAction::FindAndClickElement {
                label: "Submit".into(),
                prefer_accessibility: true,
            }],
            expected_result: "Ready".into(),
            timeout_ms: 5000,
            verification_strategy: "ocr_match".into(),
            requester_agent_id: "qa_agent".into(),
        },
        PermissionProfile::ApprovalRequired,
        &ok_ocr,
        &a11y,
    );
    assert_eq!(mismatch.status, "blocked");

    // Unexpected error dialog fails verification honestly.
    let fail_res = ObservePlanActVerifyEngine::run_task(
        &runtime,
        &VisionTaskRequest {
            task_id: "vt-2".into(),
            objective: "Verify ready".into(),
            target_app: Some("Chromium".into()),
            preconditions: vec![],
            permitted_actions: vec![],
            expected_result: "Ready".into(),
            timeout_ms: 5000,
            verification_strategy: "ocr_match".into(),
            requester_agent_id: "qa_agent".into(),
        },
        PermissionProfile::ApprovalRequired,
        &err_ocr,
        &a11y,
    );
    assert_eq!(fail_res.status, "verification_failed");
    assert!(fail_res.verification.unwrap().unexpected_dialog_detected);

    // Passing read-only verification.
    let ok_res = ObservePlanActVerifyEngine::run_task(
        &runtime,
        &VisionTaskRequest {
            task_id: "vt-3".into(),
            objective: "Verify Chromium ready".into(),
            target_app: Some("Chromium".into()),
            preconditions: vec![],
            permitted_actions: vec![],
            expected_result: "Ready".into(),
            timeout_ms: 5000,
            verification_strategy: "ocr_match".into(),
            requester_agent_id: "qa_agent".into(),
        },
        PermissionProfile::ReadOnly,
        &ok_ocr,
        &a11y,
    );
    assert_eq!(ok_res.status, "completed");
    assert!(ok_res.verification.unwrap().passed);

    // Verify new HTTP REST endpoints & honest voice_mode echo.
    let (code_frames, _, body_frames) = dispatch_request(&runtime, "GET", "/api/frames", "");
    assert_eq!(code_frames, "200 OK");
    assert!(body_frames.contains("frame_id"));
    let (code_pol, _, body_pol) = dispatch_request(&runtime, "POST", "/api/policy", r#"{"permission_profile":"read_only","local_only":true}"#);
    assert_eq!(code_pol, "200 OK");
    assert!(body_pol.contains("read_only"));
    let (code_voice, _, body_voice) = dispatch_request(&runtime, "POST", "/api/voice", r#"{"mic_streaming":true}"#);
    assert_eq!(code_voice, "200 OK");
    assert!(body_voice.contains("\"mic_streaming\":false"));
}
