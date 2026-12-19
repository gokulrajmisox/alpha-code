use alpha_plan::{PlanItem, PlanItemMeta, VersionedPlan};
use alpha_swarm_core::{AgentCapabilities, AgentRoleKind};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisionSpecialistProfile {
    pub role: AgentRoleKind,
    pub capabilities: AgentCapabilities,
    pub can_mutate_desktop: bool,
    pub mandate: &'static str,
}

/// Specialist profiles for ALPHA VISION multi-agent desktop workflows.
/// Note: Only `DesktopOperator` is granted desktop action mutation; observers,
/// inspectors, and verifiers are strictly read-only on desktop actions.
pub fn vision_specialist_profiles() -> Vec<VisionSpecialistProfile> {
    vec![
        VisionSpecialistProfile {
            role: AgentRoleKind::VisionObserver,
            capabilities: AgentCapabilities {
                role: AgentRoleKind::VisionObserver,
                skills: vec!["vision_observe".into(), "ocr".into(), "ui_state".into()],
                allowed_tools: Some(vec![
                    "alpha_vision".into(),
                    "communicate".into(),
                    "read".into(),
                ]),
                max_concurrent_tasks: 2,
                can_delegate: false,
                can_mutate_plan: false,
                can_manage_worktrees: false,
            },
            can_mutate_desktop: false,
            mandate: "Capture and interpret desktop/application screenshots and active UI state.",
        },
        VisionSpecialistProfile {
            role: AgentRoleKind::DesktopOperator,
            capabilities: AgentCapabilities {
                role: AgentRoleKind::DesktopOperator,
                skills: vec!["desktop_act".into(), "reproduce_steps".into()],
                allowed_tools: Some(vec!["alpha_vision".into(), "communicate".into()]),
                max_concurrent_tasks: 1,
                can_delegate: false,
                can_mutate_plan: false,
                can_manage_worktrees: false,
            },
            can_mutate_desktop: true,
            mandate: "Execute safety-gated mouse, keyboard, scroll, and window-focus interactions under single-controller lease.",
        },
        VisionSpecialistProfile {
            role: AgentRoleKind::BrowserQaAgent,
            capabilities: AgentCapabilities {
                role: AgentRoleKind::BrowserQaAgent,
                skills: vec!["browser_qa".into(), "repro".into()],
                allowed_tools: Some(vec![
                    "browser".into(),
                    "alpha_vision".into(),
                    "communicate".into(),
                ]),
                max_concurrent_tasks: 1,
                can_delegate: false,
                can_mutate_plan: false,
                can_manage_worktrees: false,
            },
            can_mutate_desktop: false,
            mandate: "Open local web apps, reproduce browser bugs, and coordinate visual verification.",
        },
        VisionSpecialistProfile {
            role: AgentRoleKind::UiInspector,
            capabilities: AgentCapabilities {
                role: AgentRoleKind::UiInspector,
                skills: vec!["ui_inspection".into(), "layout_audit".into()],
                allowed_tools: Some(vec![
                    "alpha_vision".into(),
                    "communicate".into(),
                    "read".into(),
                ]),
                max_concurrent_tasks: 2,
                can_delegate: false,
                can_mutate_plan: false,
                can_manage_worktrees: false,
            },
            can_mutate_desktop: false,
            mandate: "Identify layout, spacing, contrast, clipping, and rendering defects from observed frames.",
        },
        VisionSpecialistProfile {
            role: AgentRoleKind::IntegrationVerifier,
            capabilities: AgentCapabilities {
                role: AgentRoleKind::IntegrationVerifier,
                skills: vec!["verification".into(), "visual_qa".into()],
                allowed_tools: Some(vec![
                    "alpha_vision".into(),
                    "read".into(),
                    "bash".into(),
                    "communicate".into(),
                ]),
                max_concurrent_tasks: 1,
                can_delegate: false,
                can_mutate_plan: false,
                can_manage_worktrees: false,
            },
            can_mutate_desktop: false,
            mandate: "Independently verify that desktop/UI fixes succeeded before the orchestrator marks completion.",
        },
    ]
}

/// Build the canonical 9-step multi-agent desktop QA DAG in `VersionedPlan`.
/// The final step (`t9_verify_final`) cannot become runnable until all preceding
/// build, observation, inspection, reproduction, and fix tasks complete.
pub fn build_desktop_qa_workflow_plan(feature_title: &str, app_target: &str) -> VersionedPlan {
    let mut plan = VersionedPlan::new();
    let specs: Vec<(&str, String, &str, Vec<&str>, Vec<&str>)> = vec![
        (
            "t1_implement_ui",
            format!("Frontend agent implements UI feature: {feature_title}"),
            "high",
            vec![],
            vec!["frontend", "ui"],
        ),
        (
            "t2_open_app",
            format!("Browser QA agent opens local application: {app_target}"),
            "high",
            vec!["t1_implement_ui"],
            vec!["browser_qa"],
        ),
        (
            "t3_vision_observe",
            "Vision Observer inspects rendered interface via desktop_observe".to_string(),
            "high",
            vec!["t2_open_app"],
            vec!["vision_observe"],
        ),
        (
            "t4_ui_inspect",
            "UI Inspector identifies layout, spacing, and rendering defects".to_string(),
            "high",
            vec!["t3_vision_observe"],
            vec!["ui_inspection"],
        ),
        (
            "t5_deliver_findings",
            "Deliver structured visual findings to Frontend agent".to_string(),
            "medium",
            vec!["t4_ui_inspect"],
            vec!["frontend"],
        ),
        (
            "t6_reproduce_interactions",
            "Desktop Operator reproduces relevant interactions under safety lease".to_string(),
            "medium",
            vec!["t5_deliver_findings"],
            vec!["desktop_act"],
        ),
        (
            "t7_fix_defects",
            "Frontend agent fixes identified visual and interaction defects".to_string(),
            "high",
            vec!["t6_reproduce_interactions"],
            vec!["frontend"],
        ),
        (
            "t8_post_fix_observe",
            "Vision Observer captures post-fix verification frame".to_string(),
            "high",
            vec!["t7_fix_defects"],
            vec!["vision_observe"],
        ),
        (
            "t9_verify_final",
            "Verification Agent independently verifies final desktop & UI result".to_string(),
            "high",
            vec!["t8_post_fix_observe"],
            vec!["verification", "visual_qa"],
        ),
    ];

    for (id, content, priority, deps, skills) in specs {
        let item = PlanItem {
            id: id.to_string(),
            content,
            status: "queued".to_string(),
            priority: priority.to_string(),
            subsystem: Some("alpha_vision_qa".to_string()),
            file_scope: Vec::new(),
            blocked_by: deps.into_iter().map(str::to_string).collect(),
            assigned_to: None,
        };
        plan.items.push(item);
        plan.item_metadata.insert(
            id.to_string(),
            PlanItemMeta {
                required_capabilities: skills.into_iter().map(str::to_string).collect(),
                verification_required: id == "t9_verify_final",
                ..PlanItemMeta::default()
            },
        );
    }
    plan.version = 1;
    plan
}
