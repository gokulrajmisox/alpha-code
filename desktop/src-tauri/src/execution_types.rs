//! Authoritative deterministic execution state machine, budgets, metrics,
//! roles, finish reasons, error classes, and structured event envelope.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ExecutionStatus {
    Created,
    Queued,
    Initializing,
    Running,
    Thinking,
    ToolCalling,
    WaitingForTool,
    Finalizing,
    Completed,
    Failed,
    Cancelled,
    TimedOut,
    BudgetExceeded,
}

impl ExecutionStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Created => "CREATED",
            Self::Queued => "QUEUED",
            Self::Initializing => "INITIALIZING",
            Self::Running => "RUNNING",
            Self::Thinking => "THINKING",
            Self::ToolCalling => "TOOL_CALLING",
            Self::WaitingForTool => "WAITING_FOR_TOOL",
            Self::Finalizing => "FINALIZING",
            Self::Completed => "COMPLETED",
            Self::Failed => "FAILED",
            Self::Cancelled => "CANCELLED",
            Self::TimedOut => "TIMED_OUT",
            Self::BudgetExceeded => "BUDGET_EXCEEDED",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_uppercase().as_str() {
            "CREATED" => Self::Created,
            "QUEUED" => Self::Queued,
            "INITIALIZING" => Self::Initializing,
            "RUNNING" => Self::Running,
            "THINKING" => Self::Thinking,
            "TOOL_CALLING" => Self::ToolCalling,
            "WAITING_FOR_TOOL" => Self::WaitingForTool,
            "FINALIZING" => Self::Finalizing,
            "COMPLETED" => Self::Completed,
            "CANCELLED" | "CANCELED" => Self::Cancelled,
            "TIMED_OUT" => Self::TimedOut,
            "BUDGET_EXCEEDED" => Self::BudgetExceeded,
            _ => Self::Failed,
        }
    }

    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Completed
                | Self::Failed
                | Self::Cancelled
                | Self::TimedOut
                | Self::BudgetExceeded
        )
    }

    /// Strict authoritative transition graph.
    /// Terminal states are strictly immutable: no transition out of a terminal
    /// state is ever valid.
    pub fn can_transition_to(&self, next: Self) -> bool {
        if self.is_terminal() {
            return false;
        }
        // Any non-terminal state may transition to a terminal failure/cancel/timeout/budget state.
        if matches!(
            next,
            Self::Failed | Self::Cancelled | Self::TimedOut | Self::BudgetExceeded
        ) {
            return true;
        }
        use ExecutionStatus::*;
        matches!(
            (*self, next),
            (Created, Queued)
                | (Queued, Initializing)
                | (Initializing, Running)
                | (Initializing, Finalizing)
                | (Running, Thinking)
                | (Running, ToolCalling)
                | (Running, Finalizing)
                | (Thinking, Running)
                | (Thinking, ToolCalling)
                | (Thinking, Finalizing)
                | (ToolCalling, WaitingForTool)
                | (ToolCalling, Running)
                | (ToolCalling, Finalizing)
                | (WaitingForTool, Running)
                | (WaitingForTool, ToolCalling)
                | (WaitingForTool, Finalizing)
                | (Finalizing, Completed)
        )
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExecutionBudget {
    pub max_iterations: usize,
    pub max_tool_calls: usize,
    pub max_parallel_agents: usize,
    pub tool_timeout_secs: u64,
    pub model_timeout_secs: u64,
    pub total_timeout_secs: u64,
    pub max_retries: u32,
    pub max_consecutive_identical_tool_calls: u32,
    pub max_no_progress_rounds: u32,
    pub max_delegation_depth: u32,
    /// Optional millisecond overrides used by deterministic timeout tests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_timeout_ms_override: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_timeout_ms_override: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_timeout_ms_override: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_base_delay_ms_override: Option<u64>,
}

impl Default for ExecutionBudget {
    fn default() -> Self {
        Self {
            max_iterations: 20,
            max_tool_calls: 40,
            max_parallel_agents: 4,
            tool_timeout_secs: 60,
            model_timeout_secs: 180,
            total_timeout_secs: 900,
            max_retries: 2,
            max_consecutive_identical_tool_calls: 3,
            max_no_progress_rounds: 3,
            max_delegation_depth: 2,
            tool_timeout_ms_override: None,
            model_timeout_ms_override: None,
            total_timeout_ms_override: None,
            retry_base_delay_ms_override: None,
        }
    }
}

impl ExecutionBudget {
    pub fn tool_timeout(&self) -> std::time::Duration {
        match self.tool_timeout_ms_override {
            Some(ms) => std::time::Duration::from_millis(ms.max(1)),
            None => std::time::Duration::from_secs(self.tool_timeout_secs.max(1)),
        }
    }

    pub fn model_timeout(&self) -> std::time::Duration {
        match self.model_timeout_ms_override {
            Some(ms) => std::time::Duration::from_millis(ms.max(1)),
            None => std::time::Duration::from_secs(self.model_timeout_secs.max(1)),
        }
    }

    pub fn total_timeout(&self) -> std::time::Duration {
        match self.total_timeout_ms_override {
            Some(ms) => std::time::Duration::from_millis(ms.max(1)),
            None => std::time::Duration::from_secs(self.total_timeout_secs.max(1)),
        }
    }

    pub fn retry_base_delay_ms(&self) -> u64 {
        self.retry_base_delay_ms_override.unwrap_or(500).max(1)
    }

    pub fn sanitized(mut self) -> Self {
        self.max_iterations = self.max_iterations.clamp(1, 100);
        self.max_tool_calls = self.max_tool_calls.clamp(1, 200);
        self.max_parallel_agents = self.max_parallel_agents.clamp(1, 16);
        self.tool_timeout_secs = self.tool_timeout_secs.clamp(1, 600);
        self.model_timeout_secs = self.model_timeout_secs.clamp(1, 600);
        self.total_timeout_secs = self.total_timeout_secs.clamp(1, 3600);
        self.max_retries = self.max_retries.min(5);
        self.max_consecutive_identical_tool_calls = self.max_consecutive_identical_tool_calls.clamp(1, 10);
        self.max_no_progress_rounds = self.max_no_progress_rounds.clamp(1, 10);
        self.max_delegation_depth = self.max_delegation_depth.clamp(1, 5);
        self
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ExecutionMetrics {
    pub iterations: usize,
    pub tool_calls: usize,
    pub retries: u32,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub elapsed_ms: u64,
    pub agents_spawned: usize,
    pub identical_tool_streak: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionRole {
    Planner,
    Researcher,
    Coder,
    Reviewer,
    Tester,
    Debugger,
    Executor,
}

impl ExecutionRole {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Planner => "planner",
            Self::Researcher => "researcher",
            Self::Coder => "coder",
            Self::Reviewer => "reviewer",
            Self::Tester => "tester",
            Self::Debugger => "debugger",
            Self::Executor => "executor",
        }
    }

    pub fn from_str_lossy(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "planner" | "architect" => Self::Planner,
            "researcher" | "research" => Self::Researcher,
            "coder" | "developer" => Self::Coder,
            "reviewer" | "review" => Self::Reviewer,
            "tester" | "qa" => Self::Tester,
            "debugger" | "debug" => Self::Debugger,
            _ => Self::Executor,
        }
    }

    pub fn system_prompt(&self) -> &'static str {
        match self {
            Self::Planner => "You are the Planner agent in ALPHA CODE. Break down the task concisely with clear acceptance criteria and stop when complete.",
            Self::Researcher => "You are the Researcher agent in ALPHA CODE. Gather factual workspace context using read-only tools and summarize concisely.",
            Self::Coder => "You are the Coder agent in ALPHA CODE. Make minimal, clean, well-typed changes and report exactly what changed.",
            Self::Reviewer => "You are the Reviewer agent in ALPHA CODE. Audit changes for bugs, security risks, edge cases, and regressions.",
            Self::Tester => "You are the Tester agent in ALPHA CODE. Verify behavior with targeted checks and report exact results.",
            Self::Debugger => "You are the Debugger agent in ALPHA CODE. Isolate root causes from evidence before proposing or applying minimal fixes.",
            Self::Executor => "You are the ALPHA CODE engineering assistant. Answer directly for simple questions; use tools only when necessary, and stop once the task is complete.",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FinishReason {
    Stop,
    ToolCalls,
    Length,
    ContentFilter,
    Incomplete,
    Error(String),
}

impl FinishReason {
    pub fn normalize(raw: Option<&str>) -> Self {
        let Some(r) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
            return Self::Incomplete;
        };
        match r.to_ascii_lowercase().as_str() {
            "stop" | "end_turn" | "completed" => Self::Stop,
            "tool_calls" | "tool_use" | "function_call" => Self::ToolCalls,
            "length" | "max_tokens" | "max_output_tokens" => Self::Length,
            "content_filter" | "safety" | "recitation" | "refusal" => Self::ContentFilter,
            other if other.contains("filter") || other.contains("safety") => Self::ContentFilter,
            other if other.contains("length") || other.contains("max_token") => Self::Length,
            other if other.contains("tool") || other.contains("function") => Self::ToolCalls,
            other if other.contains("stop") || other.contains("end_turn") => Self::Stop,
            other => Self::Error(other.to_string()),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Self::Stop => "stop".to_string(),
            Self::ToolCalls => "tool_calls".to_string(),
            Self::Length => "length".to_string(),
            Self::ContentFilter => "content_filter".to_string(),
            Self::Incomplete => "incomplete".to_string(),
            Self::Error(e) => format!("error:{e}"),
        }
    }
}

#[derive(Clone, Debug)]
pub enum HarnessError {
    RateLimited { message: String, retry_after_ms: Option<u64> },
    TransientHttp { #[allow(dead_code)] status: u16, message: String },
    Network { message: String },
    StreamDropped { message: String },
    Timeout { message: String },
    AuthFailed { message: String },
    ContextLengthExceeded { message: String },
    MalformedToolCall { message: String },
    ContentFiltered { message: String },
    EmptyOutput { message: String },
    Cancelled,
    BudgetExceeded { message: String },
    InvalidRequest { message: String },
    Provider { message: String },
}

impl HarnessError {
    pub fn message(&self) -> String {
        match self {
            Self::RateLimited { message, .. }
            | Self::TransientHttp { message, .. }
            | Self::Network { message }
            | Self::StreamDropped { message }
            | Self::Timeout { message }
            | Self::AuthFailed { message }
            | Self::ContextLengthExceeded { message }
            | Self::MalformedToolCall { message }
            | Self::ContentFiltered { message }
            | Self::EmptyOutput { message }
            | Self::BudgetExceeded { message }
            | Self::InvalidRequest { message }
            | Self::Provider { message } => message.clone(),
            Self::Cancelled => "Execution cancelled by user.".to_string(),
        }
    }

    pub fn is_retryable(&self) -> bool {
        matches!(
            self,
            Self::RateLimited { .. }
                | Self::TransientHttp { .. }
                | Self::Network { .. }
                | Self::StreamDropped { .. }
                | Self::EmptyOutput { .. }
        )
    }

    pub fn retry_after_ms(&self) -> Option<u64> {
        match self {
            Self::RateLimited { retry_after_ms, .. } => *retry_after_ms,
            _ => None,
        }
    }

    pub fn terminal_status(&self) -> ExecutionStatus {
        match self {
            Self::Cancelled => ExecutionStatus::Cancelled,
            Self::Timeout { .. } => ExecutionStatus::TimedOut,
            Self::BudgetExceeded { .. } => ExecutionStatus::BudgetExceeded,
            _ => ExecutionStatus::Failed,
        }
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Self::RateLimited { .. } => "rate_limited",
            Self::TransientHttp { .. } => "transient_http",
            Self::Network { .. } => "network_error",
            Self::StreamDropped { .. } => "stream_dropped",
            Self::Timeout { .. } => "timeout",
            Self::AuthFailed { .. } => "auth_failed",
            Self::ContextLengthExceeded { .. } => "context_length_exceeded",
            Self::MalformedToolCall { .. } => "malformed_tool_call",
            Self::ContentFiltered { .. } => "content_filtered",
            Self::EmptyOutput { .. } => "empty_output",
            Self::Cancelled => "cancelled",
            Self::BudgetExceeded { .. } => "budget_exceeded",
            Self::InvalidRequest { .. } => "invalid_request",
            Self::Provider { .. } => "provider_error",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExecutionRecord {
    pub id: String,
    pub session_id: String,
    pub parent_execution_id: Option<String>,
    pub project_id: Option<String>,
    pub agent_id: Option<String>,
    pub agent_role: Option<String>,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    pub mode: String,
    pub prompt: String,
    pub status: ExecutionStatus,
    pub stage_label: String,
    pub created_at: String,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub updated_at: String,
    pub output_text: String,
    pub error_message: Option<String>,
    pub stop_reason: Option<String>,
    pub budget: ExecutionBudget,
    pub metrics: ExecutionMetrics,
    pub warnings: Vec<String>,
    pub deduplicated: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExecutionEvent {
    pub execution_id: String,
    pub session_id: String,
    pub agent_id: Option<String>,
    pub event_type: String,
    pub sequence_number: i64,
    pub timestamp: String,
    pub status: ExecutionStatus,
    pub payload: Value,
}

impl ExecutionEvent {
    pub fn new(
        execution_id: &str,
        session_id: &str,
        agent_id: Option<&str>,
        event_type: &str,
        sequence_number: i64,
        status: ExecutionStatus,
        payload: Value,
    ) -> Self {
        Self {
            execution_id: execution_id.to_string(),
            session_id: session_id.to_string(),
            agent_id: agent_id.map(str::to_string),
            event_type: event_type.to_string(),
            sequence_number,
            timestamp: Utc::now().to_rfc3339(),
            status,
            payload,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExecutionAgentRecord {
    pub id: String,
    pub execution_id: String,
    pub parent_agent_id: Option<String>,
    pub role: String,
    pub provider_id: String,
    pub model_id: String,
    pub status: ExecutionStatus,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub output_text: String,
    pub error_message: Option<String>,
    pub metrics: ExecutionMetrics,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExecutionDetail {
    pub execution: ExecutionRecord,
    pub events: Vec<ExecutionEvent>,
    pub agents: Vec<ExecutionAgentRecord>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StartExecutionInput {
    pub session_id: Option<String>,
    pub prompt: String,
    pub project_id: Option<String>,
    pub provider_id: Option<String>,
    pub model: Option<String>,
    pub mode: Option<String>,
    pub agent_profile_id: Option<String>,
    pub multi_agent: Option<bool>,
    #[serde(default)]
    pub attachments: Vec<String>,
    pub budget_override: Option<ExecutionBudget>,
    pub client_request_id: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_machine_enforces_immutable_terminals() {
        assert!(ExecutionStatus::Created.can_transition_to(ExecutionStatus::Queued));
        assert!(ExecutionStatus::Queued.can_transition_to(ExecutionStatus::Initializing));
        assert!(ExecutionStatus::Initializing.can_transition_to(ExecutionStatus::Running));
        assert!(ExecutionStatus::Running.can_transition_to(ExecutionStatus::Thinking));
        assert!(ExecutionStatus::Thinking.can_transition_to(ExecutionStatus::ToolCalling));
        assert!(ExecutionStatus::ToolCalling.can_transition_to(ExecutionStatus::WaitingForTool));
        assert!(ExecutionStatus::WaitingForTool.can_transition_to(ExecutionStatus::Running));
        assert!(ExecutionStatus::Running.can_transition_to(ExecutionStatus::Finalizing));
        assert!(ExecutionStatus::Finalizing.can_transition_to(ExecutionStatus::Completed));

        for term in [
            ExecutionStatus::Completed,
            ExecutionStatus::Failed,
            ExecutionStatus::Cancelled,
            ExecutionStatus::TimedOut,
            ExecutionStatus::BudgetExceeded,
        ] {
            assert!(term.is_terminal());
            assert!(!term.can_transition_to(ExecutionStatus::Running));
            assert!(!term.can_transition_to(ExecutionStatus::Completed));
            assert!(!term.can_transition_to(ExecutionStatus::Cancelled));
        }
    }

    #[test]
    fn finish_reason_normalizes_across_providers() {
        assert_eq!(FinishReason::normalize(Some("stop")), FinishReason::Stop);
        assert_eq!(FinishReason::normalize(Some("end_turn")), FinishReason::Stop);
        assert_eq!(FinishReason::normalize(Some("tool_calls")), FinishReason::ToolCalls);
        assert_eq!(FinishReason::normalize(Some("tool_use")), FinishReason::ToolCalls);
        assert_eq!(FinishReason::normalize(Some("length")), FinishReason::Length);
        assert_eq!(FinishReason::normalize(Some("max_tokens")), FinishReason::Length);
        assert_eq!(FinishReason::normalize(Some("MAX_TOKENS")), FinishReason::Length);
        assert_eq!(FinishReason::normalize(Some("content_filter")), FinishReason::ContentFilter);
        assert_eq!(FinishReason::normalize(Some("SAFETY")), FinishReason::ContentFilter);
        assert_eq!(FinishReason::normalize(Some("refusal")), FinishReason::ContentFilter);
        assert_eq!(FinishReason::normalize(None), FinishReason::Incomplete);
    }
}
