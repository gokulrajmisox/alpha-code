use crate::chrome::clear_area;
use ratatui::prelude::*;
use ratatui::widgets::{Block, BorderType, Borders, Paragraph, Wrap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlCenterTab {
    Overview,
    Agents,
    Dag,
    Comms,
    Explorer,
    Git,
    Recovery,
    Analytics,
    Vision,
}

impl ControlCenterTab {
    pub const ALL: [Self; 9] = [
        Self::Overview,
        Self::Agents,
        Self::Dag,
        Self::Comms,
        Self::Explorer,
        Self::Git,
        Self::Recovery,
        Self::Analytics,
        Self::Vision,
    ];

    pub fn index(self) -> usize {
        match self {
            Self::Overview => 0,
            Self::Agents => 1,
            Self::Dag => 2,
            Self::Comms => 3,
            Self::Explorer => 4,
            Self::Git => 5,
            Self::Recovery => 6,
            Self::Analytics => 7,
            Self::Vision => 8,
        }
    }

    pub fn from_number_key(n: u8) -> Option<Self> {
        match n {
            1 => Some(Self::Overview),
            2 => Some(Self::Agents),
            3 => Some(Self::Dag),
            4 => Some(Self::Comms),
            5 => Some(Self::Explorer),
            6 => Some(Self::Git),
            7 => Some(Self::Recovery),
            8 => Some(Self::Analytics),
            9 => Some(Self::Vision),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Overview => "1:Overview",
            Self::Agents => "2:Agents",
            Self::Dag => "3:DAG",
            Self::Comms => "4:Comms",
            Self::Explorer => "5:Explorer",
            Self::Git => "6:Git",
            Self::Recovery => "7:Recovery",
            Self::Analytics => "8:Analytics",
            Self::Vision => "9:Vision",
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    pub fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AgentRow {
    pub session_id: String,
    pub label: String,
    pub role: String,
    pub status: String,
    pub depth: u8,
    pub active_task: Option<String>,
    pub heartbeat_age_secs: Option<u64>,
    pub budget_remaining_pct: Option<u8>,
    pub skills: Vec<String>,
    pub output_tail: Option<String>,
    pub todo_progress: Option<(u32, u32)>,
    pub context_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TaskNodeRow {
    pub id: String,
    pub content: String,
    pub status: String,
    pub priority: String,
    pub assigned_to: Option<String>,
    pub blocked_by: Vec<String>,
    pub checkpoint_summary: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CommFeedRow {
    pub seq: u64,
    pub from: String,
    pub scope: String,
    pub kind: String,
    pub preview: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorktreeRow {
    pub path: String,
    pub branch: String,
    pub manager: String,
    pub merge_status: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LeaseRow {
    pub lease_id: String,
    pub path: String,
    pub owner: String,
    pub exclusive: bool,
    pub symbols: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeadLetterRow {
    pub task_id: String,
    pub attempts: u32,
    pub last_error: String,
    pub last_session: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuditRow {
    pub seq: u64,
    pub kind: String,
    pub task_id: Option<String>,
    pub detail: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControlCenterSnapshot {
    pub swarm_id: String,
    pub swarm_label: Option<String>,
    pub coordinator_id: Option<String>,
    pub max_concurrent_agents: usize,
    pub agents: Vec<AgentRow>,
    pub tasks: Vec<TaskNodeRow>,
    pub comms: Vec<CommFeedRow>,
    pub worktrees: Vec<WorktreeRow>,
    pub leases: Vec<LeaseRow>,
    pub dead_letters: Vec<DeadLetterRow>,
    pub audit_entries: Vec<AuditRow>,
    pub memory_rss_mb: Option<f64>,
    pub verification_passed: usize,
    pub verification_pending: usize,
    pub verification_failed: usize,
    pub vision: Option<VisionPanelSnapshot>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VisionPanelSnapshot {
    pub state: String,
    pub controlling_agent: Option<String>,
    pub active_app: Option<String>,
    pub provider: String,
    pub local_only: bool,
    pub screen_capture_active: bool,
    pub mic_streaming: bool,
    pub pending_confirmation: Option<String>,
    pub recent_actions: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlCenterKeyAction {
    NextTab,
    PrevTab,
    SelectTab(u8),
    MoveUp,
    MoveDown,
    InspectSelected,
    Close,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControlCenterState {
    pub active_tab: ControlCenterTab,
    pub selected_agent_index: usize,
    pub selected_row: usize,
    pub dirty: bool,
}

impl Default for ControlCenterState {
    fn default() -> Self {
        Self {
            active_tab: ControlCenterTab::Overview,
            selected_agent_index: 0,
            selected_row: 0,
            dirty: true,
        }
    }
}

impl ControlCenterState {
    /// Handle a navigation action. Returns `true` when the user requested closing.
    pub fn handle_action(
        &mut self,
        action: ControlCenterKeyAction,
        snapshot: &ControlCenterSnapshot,
    ) -> bool {
        match action {
            ControlCenterKeyAction::Close => return true,
            ControlCenterKeyAction::NextTab => {
                self.active_tab = self.active_tab.next();
                self.selected_row = 0;
                self.dirty = true;
            }
            ControlCenterKeyAction::PrevTab => {
                self.active_tab = self.active_tab.prev();
                self.selected_row = 0;
                self.dirty = true;
            }
            ControlCenterKeyAction::SelectTab(num) => {
                if let Some(tab) = ControlCenterTab::from_number_key(num)
                    && tab != self.active_tab
                {
                    self.active_tab = tab;
                    self.selected_row = 0;
                    self.dirty = true;
                }
            }
            ControlCenterKeyAction::MoveUp => {
                if self.active_tab == ControlCenterTab::Agents {
                    if self.selected_agent_index > 0 {
                        self.selected_agent_index -= 1;
                        self.dirty = true;
                    }
                } else if self.selected_row > 0 {
                    self.selected_row -= 1;
                    self.dirty = true;
                }
            }
            ControlCenterKeyAction::MoveDown => {
                if self.active_tab == ControlCenterTab::Agents {
                    if self.selected_agent_index + 1 < snapshot.agents.len() {
                        self.selected_agent_index += 1;
                        self.dirty = true;
                    }
                } else {
                    self.selected_row = self.selected_row.saturating_add(1);
                    self.dirty = true;
                }
            }
            ControlCenterKeyAction::InspectSelected => {
                if !snapshot.agents.is_empty() {
                    if self.selected_agent_index >= snapshot.agents.len() {
                        self.selected_agent_index = 0;
                    }
                    self.active_tab = ControlCenterTab::Explorer;
                    self.dirty = true;
                }
            }
        }
        false
    }
}

pub fn render_control_center(
    frame: &mut Frame,
    area: Rect,
    snapshot: &ControlCenterSnapshot,
    state: &ControlCenterState,
) {
    clear_area(frame, area);
    if area.width < 12 || area.height < 6 {
        return;
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(2),
            Constraint::Length(1),
        ])
        .split(area);

    let title = match &snapshot.swarm_label {
        Some(lbl) => format!(" ALPHA CODE · Multi-Agent Control Center ({lbl}) "),
        None => format!(
            " ALPHA CODE · Multi-Agent Control Center ({}) ",
            snapshot.swarm_id
        ),
    };

    let tab_spans: Vec<Span<'static>> = ControlCenterTab::ALL
        .iter()
        .flat_map(|tab| {
            let style = if *tab == state.active_tab {
                Style::default()
                    .fg(Color::Rgb(9, 10, 12))
                    .bg(Color::Rgb(167, 181, 255))
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::Rgb(166, 173, 184))
            };
            vec![
                Span::styled(format!(" {} ", tab.label()), style),
                Span::raw(" "),
            ]
        })
        .collect();

    let header = Paragraph::new(Line::from(tab_spans)).block(
        Block::default()
            .title(title)
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(Color::Cyan)),
    );
    frame.render_widget(header, chunks[0]);

    let body_lines = build_tab_lines(snapshot, state);
    let body = Paragraph::new(body_lines)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .border_style(Style::default().fg(Color::Rgb(166, 173, 184))),
        )
        .wrap(Wrap { trim: false });
    frame.render_widget(body, chunks[1]);

    let footer = Paragraph::new(Line::from(Span::styled(
        " 1-9: View | Tab/Shift-Tab: Cycle | Up/Down: Select | Enter: Inspect Agent | Esc/q: Close",
        Style::default().fg(Color::Rgb(166, 173, 184)),
    )));
    frame.render_widget(footer, chunks[2]);
}

fn build_tab_lines(
    snapshot: &ControlCenterSnapshot,
    state: &ControlCenterState,
) -> Vec<Line<'static>> {
    match state.active_tab {
        ControlCenterTab::Overview => render_overview(snapshot),
        ControlCenterTab::Agents => render_agents(snapshot, state.selected_agent_index),
        ControlCenterTab::Dag => render_dag(snapshot),
        ControlCenterTab::Comms => render_comms(snapshot),
        ControlCenterTab::Explorer => render_explorer(snapshot, state.selected_agent_index),
        ControlCenterTab::Git => render_git(snapshot),
        ControlCenterTab::Recovery => render_recovery(snapshot),
        ControlCenterTab::Analytics => render_analytics(snapshot),
        ControlCenterTab::Vision => render_vision(snapshot),
    }
}

fn render_vision(s: &ControlCenterSnapshot) -> Vec<Line<'static>> {
    let mut lines = vec![Line::from(Span::styled(
        "ALPHA VISION — Desktop Computer-Use & Privacy Monitor",
        Style::default().fg(Color::Rgb(142, 164, 248)).add_modifier(Modifier::BOLD),
    ))];
    if let Some(v) = &s.vision {
        lines.push(Line::from(format!(
            "State: {}  |  Agent: {}  |  Active App: {}",
            v.state,
            v.controlling_agent.as_deref().unwrap_or("unassigned"),
            v.active_app.as_deref().unwrap_or("none"),
        )));
        lines.push(Line::from(format!(
            "Provider: {} ({})  |  Screen Capture: {}  |  Mic: {}",
            v.provider,
            if v.local_only { "local-only" } else { "configured" },
            if v.screen_capture_active { "ACTIVE" } else { "idle" },
            if v.mic_streaming { "STREAMING" } else { "off" },
        )));
        if let Some(pending) = &v.pending_confirmation {
            lines.push(Line::from(Span::styled(
                format!("REVIEWING (Physical Confirmation Required): {pending}"),
                Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
            )));
        }
        lines.push(Line::from("Recent Desktop Actions:"));
        if v.recent_actions.is_empty() {
            lines.push(Line::from("  (no desktop actions recorded yet)"));
        } else {
            for item in v.recent_actions.iter().take(6) {
                lines.push(Line::from(format!("  - {item}")));
            }
        }
    } else {
        lines.push(Line::from("ALPHA VISION is idle / disabled (enable via [vision].enabled or `alpha vision ui`)."));
    }
    lines
}

fn render_overview(s: &ControlCenterSnapshot) -> Vec<Line<'static>> {
    let running = s.agents.iter().filter(|a| a.status == "running").count();
    let ready = s
        .agents
        .iter()
        .filter(|a| matches!(a.status.as_str(), "ready" | "idle"))
        .count();
    let stalled = s
        .agents
        .iter()
        .filter(|a| a.status == "running_stale" || a.status == "stalled")
        .count();
    let failed = s
        .agents
        .iter()
        .filter(|a| matches!(a.status.as_str(), "failed" | "crashed"))
        .count();
    let done_tasks = s
        .tasks
        .iter()
        .filter(|t| matches!(t.status.as_str(), "completed" | "done"))
        .count();

    vec![
        Line::from(format!(
            "Coordinator: {}   Live Capacity: {}/{}",
            s.coordinator_id.as_deref().unwrap_or("none"),
            s.agents.len(),
            s.max_concurrent_agents
        )),
        Line::from(format!(
            "Agents: running={running}  ready={ready}  stalled={stalled}  failed={failed}"
        )),
        Line::from(format!(
            "DAG Tasks: {done_tasks}/{} completed   Worktrees: {}   Active Leases: {}",
            s.tasks.len(),
            s.worktrees.len(),
            s.leases.len()
        )),
        Line::from(format!(
            "Quality Gate: passed={}  pending={}  failed={}   Dead-Letter: {}",
            s.verification_passed,
            s.verification_pending,
            s.verification_failed,
            s.dead_letters.len()
        )),
    ]
}

fn render_agents(s: &ControlCenterSnapshot, selected: usize) -> Vec<Line<'static>> {
    if s.agents.is_empty() {
        return vec![Line::from("No agents registered in this swarm.")];
    }
    s.agents
        .iter()
        .enumerate()
        .map(|(idx, a)| {
            let marker = if idx == selected { ">" } else { " " };
            let hb = a
                .heartbeat_age_secs
                .map(|v| format!("{v}s"))
                .unwrap_or_else(|| "n/a".to_string());
            let budget = a
                .budget_remaining_pct
                .map(|v| format!("{v}%"))
                .unwrap_or_else(|| "unbounded".to_string());
            Line::from(format!(
                "{marker} [{}] {} ({}) d={} status={} hb={} budget={} task={}",
                a.role,
                a.label,
                &a.session_id[..a.session_id.len().min(8)],
                a.depth,
                a.status,
                hb,
                budget,
                a.active_task.as_deref().unwrap_or("-")
            ))
        })
        .collect()
}

fn render_dag(s: &ControlCenterSnapshot) -> Vec<Line<'static>> {
    if s.tasks.is_empty() {
        return vec![Line::from("No plan tasks in DAG.")];
    }
    s.tasks
        .iter()
        .map(|t| {
            let deps = if t.blocked_by.is_empty() {
                "root".to_string()
            } else {
                format!("<- {}", t.blocked_by.join(","))
            };
            let cp = t
                .checkpoint_summary
                .as_deref()
                .map(|c| format!(" [cp: {c}]"))
                .unwrap_or_default();
            Line::from(format!(
                "[{}] {} ({}) owner={} ({}) {}{}",
                t.status,
                t.id,
                t.priority,
                t.assigned_to.as_deref().unwrap_or("unassigned"),
                deps,
                t.content,
                cp
            ))
        })
        .collect()
}

fn render_comms(s: &ControlCenterSnapshot) -> Vec<Line<'static>> {
    if s.comms.is_empty() {
        return vec![Line::from("No communication events recorded yet.")];
    }
    s.comms
        .iter()
        .map(|c| {
            Line::from(format!(
                "#{} [{} | {}] {}: {}",
                c.seq, c.scope, c.kind, c.from, c.preview
            ))
        })
        .collect()
}

fn render_explorer(s: &ControlCenterSnapshot, selected: usize) -> Vec<Line<'static>> {
    let Some(agent) = s.agents.get(selected) else {
        return vec![Line::from("No agent selected.")];
    };
    let mut lines = vec![
        Line::from(format!(
            "Session: {} ({})  Role: {}  Status: {}",
            agent.label, agent.session_id, agent.role, agent.status
        )),
        Line::from(format!(
            "Skills: {}  Todo: {}",
            if agent.skills.is_empty() {
                "general".to_string()
            } else {
                agent.skills.join(", ")
            },
            agent
                .todo_progress
                .map(|(d, t)| format!("{d}/{t}"))
                .unwrap_or_else(|| "n/a".to_string())
        )),
        Line::from("Recent Output:"),
    ];
    if let Some(tail) = &agent.output_tail {
        for l in tail.lines().take(10) {
            lines.push(Line::from(format!("  {l}")));
        }
    } else {
        lines.push(Line::from("  (no output captured)"));
    }
    lines
}

fn render_git(s: &ControlCenterSnapshot) -> Vec<Line<'static>> {
    let mut lines = vec![Line::from(format!(
        "Worktrees ({}) | Active File Leases ({}):",
        s.worktrees.len(),
        s.leases.len()
    ))];
    for wt in &s.worktrees {
        lines.push(Line::from(format!(
            "  WT {} branch={} mgr={} merge={}",
            wt.path, wt.branch, wt.manager, wt.merge_status
        )));
    }
    for l in &s.leases {
        let mode = if l.exclusive { "EXCL" } else { "SHARED" };
        let syms = if l.symbols.is_empty() {
            "*".to_string()
        } else {
            l.symbols.join(",")
        };
        lines.push(Line::from(format!(
            "  LEASE [{} {}] {} owner={} syms=[{}]",
            l.lease_id, mode, l.path, l.owner, syms
        )));
    }
    if s.worktrees.is_empty() && s.leases.is_empty() {
        lines.push(Line::from("  Shared workspace clean; no active leases."));
    }
    lines
}

fn render_recovery(s: &ControlCenterSnapshot) -> Vec<Line<'static>> {
    let mut lines = vec![Line::from(format!(
        "Dead-Letter Queue ({}) | Recovery Audit Entries ({}):",
        s.dead_letters.len(),
        s.audit_entries.len()
    ))];
    for d in &s.dead_letters {
        lines.push(Line::from(format!(
            "  [DLQ] task={} attempts={} worker={} err={}",
            d.task_id, d.attempts, d.last_session, d.last_error
        )));
    }
    for a in &s.audit_entries {
        lines.push(Line::from(format!(
            "  #{} [{}] task={} {}",
            a.seq,
            a.kind,
            a.task_id.as_deref().unwrap_or("-"),
            a.detail
        )));
    }
    if s.dead_letters.is_empty() && s.audit_entries.is_empty() {
        lines.push(Line::from("  No failures or recovery events recorded."));
    }
    lines
}

fn render_analytics(s: &ControlCenterSnapshot) -> Vec<Line<'static>> {
    let total_ctx: u64 = s.agents.iter().filter_map(|a| a.context_tokens).sum();
    let total_out: u64 = s.agents.iter().filter_map(|a| a.output_tokens).sum();
    let rss = s
        .memory_rss_mb
        .map(|mb| format!("{mb:.1} MB"))
        .unwrap_or_else(|| "n/a".to_string());

    let mut lines = vec![
        Line::from(format!(
            "Total Context Tokens: {total_ctx}   Total Output Tokens: {total_out}   Daemon RSS: {rss}"
        )),
        Line::from("Per-Agent Token Usage:"),
    ];
    for a in &s.agents {
        lines.push(Line::from(format!(
            "  {} ({}): ctx={} out={}",
            a.label,
            a.role,
            a.context_tokens
                .map(|v| v.to_string())
                .unwrap_or_else(|| "n/a".to_string()),
            a.output_tokens
                .map(|v| v.to_string())
                .unwrap_or_else(|| "n/a".to_string()),
        )));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn all_eight_control_center_views_render_and_navigate_without_panicking() {
        let snapshot = ControlCenterSnapshot {
            swarm_id: "swarm-alpha".into(),
            swarm_label: Some("alpha-2.0".into()),
            coordinator_id: Some("coord-1".into()),
            max_concurrent_agents: 16,
            agents: vec![AgentRow {
                session_id: "w1-session".into(),
                label: "fox".into(),
                role: "worker".into(),
                status: "running".into(),
                depth: 1,
                active_task: Some("t1".into()),
                heartbeat_age_secs: Some(3),
                budget_remaining_pct: Some(90),
                skills: vec!["rust".into()],
                output_tail: Some("compiling crates".into()),
                todo_progress: Some((1, 2)),
                context_tokens: Some(4200),
                output_tokens: Some(850),
            }],
            tasks: vec![TaskNodeRow {
                id: "t1".into(),
                content: "Build scheduler".into(),
                status: "running".into(),
                priority: "high".into(),
                assigned_to: Some("fox".into()),
                blocked_by: vec![],
                checkpoint_summary: Some("DAG done".into()),
            }],
            ..Default::default()
        };

        let mut state = ControlCenterState::default();
        for (idx, tab) in ControlCenterTab::ALL.iter().enumerate() {
            assert!(!state.handle_action(
                ControlCenterKeyAction::SelectTab((idx + 1) as u8),
                &snapshot
            ));
            assert_eq!(state.active_tab, *tab);

            for (w, h) in [(120, 36), (60, 16)] {
                let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
                terminal
                    .draw(|frame| {
                        render_control_center(frame, frame.area(), &snapshot, &state);
                    })
                    .unwrap();
            }
        }

        // Enter jumps to Explorer for selected agent
        assert!(!state.handle_action(ControlCenterKeyAction::SelectTab(2), &snapshot));
        assert!(!state.handle_action(ControlCenterKeyAction::InspectSelected, &snapshot));
        assert_eq!(state.active_tab, ControlCenterTab::Explorer);
        // Esc closes
        assert!(state.handle_action(ControlCenterKeyAction::Close, &snapshot));
    }
}
