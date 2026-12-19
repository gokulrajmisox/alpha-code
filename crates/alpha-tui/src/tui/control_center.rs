use crate::plan::PlanItem;
use crate::protocol::SwarmMemberStatus;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
pub use alpha_tui_render::control_center::{
    AgentRow, AuditRow, CommFeedRow, ControlCenterKeyAction, ControlCenterSnapshot,
    ControlCenterState, ControlCenterTab, DeadLetterRow, LeaseRow, TaskNodeRow, WorktreeRow,
    render_control_center,
};

pub fn snapshot_from_swarm(
    swarm_id: &str,
    swarm_label: Option<&str>,
    coordinator_id: Option<&str>,
    max_concurrent_agents: usize,
    members: &[SwarmMemberStatus],
    plan_items: &[PlanItem],
    memory_rss_mb: Option<f64>,
) -> ControlCenterSnapshot {
    let agents = members
        .iter()
        .map(|m| {
            let role = m.role.clone().unwrap_or_else(|| "worker".to_string());
            let depth = u8::from(role != "coordinator");
            AgentRow {
                session_id: m.session_id.clone(),
                label: m
                    .friendly_name
                    .clone()
                    .unwrap_or_else(|| m.session_id.chars().take(8).collect()),
                role,
                status: m.status.clone(),
                depth,
                active_task: m.task_label.clone(),
                heartbeat_age_secs: m.status_age_secs,
                budget_remaining_pct: None,
                skills: Vec::new(),
                output_tail: m.output_tail.clone(),
                todo_progress: m.todo_progress,
                context_tokens: m.runtime.context_tokens,
                output_tokens: m.runtime.output_tokens,
            }
        })
        .collect();

    let tasks = plan_items
        .iter()
        .map(|t| TaskNodeRow {
            id: t.id.clone(),
            content: t.content.clone(),
            status: t.status.clone(),
            priority: t.priority.clone(),
            assigned_to: t.assigned_to.clone(),
            blocked_by: t.blocked_by.clone(),
            checkpoint_summary: None,
        })
        .collect();

    ControlCenterSnapshot {
        swarm_id: swarm_id.to_string(),
        swarm_label: swarm_label.map(str::to_string),
        coordinator_id: coordinator_id.map(str::to_string),
        max_concurrent_agents,
        agents,
        tasks,
        memory_rss_mb,
        ..Default::default()
    }
}

pub fn key_event_to_action(key: KeyEvent) -> Option<ControlCenterKeyAction> {
    match (key.code, key.modifiers) {
        (KeyCode::Esc, _) | (KeyCode::Char('q'), KeyModifiers::NONE) => {
            Some(ControlCenterKeyAction::Close)
        }
        (KeyCode::Tab, KeyModifiers::NONE) | (KeyCode::Right, _) | (KeyCode::Char('l'), _) => {
            Some(ControlCenterKeyAction::NextTab)
        }
        (KeyCode::BackTab, _) | (KeyCode::Left, _) | (KeyCode::Char('h'), _) => {
            Some(ControlCenterKeyAction::PrevTab)
        }
        (KeyCode::Up, _) | (KeyCode::Char('k'), _) => Some(ControlCenterKeyAction::MoveUp),
        (KeyCode::Down, _) | (KeyCode::Char('j'), _) => Some(ControlCenterKeyAction::MoveDown),
        (KeyCode::Enter, _) => Some(ControlCenterKeyAction::InspectSelected),
        (KeyCode::Char(c @ '1'..='8'), KeyModifiers::NONE) => {
            Some(ControlCenterKeyAction::SelectTab((c as u8) - b'0'))
        }
        _ => None,
    }
}
