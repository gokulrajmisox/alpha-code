//! Authoritative ALPHA CODE Desktop Agent Harness & Execution Manager.
//!
//! Single source of truth for execution lifecycle state, cancellation propagation,
//! budgets, retries, multi-agent DAG orchestration, SQLite v3 persistence,
//! startup reconciliation, and structured `alpha://execution-event` emissions.

use crate::agent_profiles::AgentRoleProfile;
use crate::execution_tools::{ToolExecContext, ToolExecutor, WorkspaceToolExecutor, kill_process_tree};
use crate::execution_types::*;
use crate::logger::{log_event, redact_secrets};
use crate::provider_adapter::{
    ChatMessage, DeltaSink, ModelRequest, ProviderAdapter, build_http_adapter,
};
use crate::provider_registry::ProviderRegistryEntry;
use alpha_agent_runtime::InterruptSignal;
use alpha_memory::{
    AlphaMemoryEngine, ExecutionSessionSummary, PersistedExecutionAgent, PersistedExecutionEvent,
    PersistedExecutionRun,
};
use chrono::Utc;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::{Mutex, Semaphore};
use uuid::Uuid;

pub type ExecutionEventSink = Arc<dyn Fn(ExecutionEvent) + Send + Sync>;

#[derive(Clone)]
pub struct MultiAgentNodeSpec {
    pub id: String,
    pub role: ExecutionRole,
    pub provider: Arc<dyn ProviderAdapter>,
    pub model: String,
    pub instruction: String,
    pub depends_on: Vec<String>,
    pub required: bool,
    pub allowed_tools: Vec<String>,
}

#[derive(Clone)]
pub struct HarnessRunConfig {
    pub session_id: String,
    pub prompt: String,
    pub project_id: Option<String>,
    pub workspace_root: Option<PathBuf>,
    pub mode: String,
    pub provider_id: String,
    pub model_id: String,
    pub agent_id: String,
    pub agent_role: ExecutionRole,
    pub allowed_tools: Vec<String>,
    pub system_prompt: Option<String>,
    pub temperature: Option<f32>,
    pub max_output_tokens: Option<u64>,
    pub budget: ExecutionBudget,
    pub parent_execution_id: Option<String>,
    pub multi_agent_nodes: Option<Vec<MultiAgentNodeSpec>>,
    pub prior_messages: Vec<ChatMessage>,
    pub client_request_id: Option<String>,
}

struct LiveExecution {
    record: ExecutionRecord,
    next_seq: i64,
    cancel: InterruptSignal,
    child_cancels: Vec<InterruptSignal>,
    child_pid: Option<u32>,
    accepting_tools: bool,
    last_tool_sig: Option<(String, String)>,
    identical_streak: u32,
    no_progress_rounds: u32,
    last_output_len: usize,
    last_delta_emit: Instant,
    dedupe_key: String,
}

#[derive(Clone)]
pub struct ExecutionManager {
    memory: Option<Arc<AlphaMemoryEngine>>,
    live: Arc<Mutex<HashMap<String, Arc<Mutex<LiveExecution>>>>>,
    recent_dedupe: Arc<Mutex<HashMap<String, (String, Instant)>>>,
    sink: Arc<Mutex<Option<ExecutionEventSink>>>,
    tool_executor: Arc<dyn ToolExecutor>,
    permissions: Arc<Mutex<Option<Arc<crate::permissions::PermissionStore>>>>,
}

impl Default for ExecutionManager {
    fn default() -> Self {
        Self {
            memory: None,
            live: Arc::new(Mutex::new(HashMap::new())),
            recent_dedupe: Arc::new(Mutex::new(HashMap::new())),
            sink: Arc::new(Mutex::new(None)),
            tool_executor: Arc::new(WorkspaceToolExecutor),
            permissions: Arc::new(Mutex::new(None)),
        }
    }
}

impl ExecutionManager {
    pub fn with_memory_and_tools(
        memory: Arc<AlphaMemoryEngine>,
        tool_executor: Arc<dyn ToolExecutor>,
    ) -> Self {
        Self {
            memory: Some(memory),
            live: Arc::new(Mutex::new(HashMap::new())),
            recent_dedupe: Arc::new(Mutex::new(HashMap::new())),
            sink: Arc::new(Mutex::new(None)),
            tool_executor,
            permissions: Arc::new(Mutex::new(None)),
        }
    }

    pub fn new_shared(memory: Arc<AlphaMemoryEngine>) -> Arc<Self> {
        Arc::new(Self {
            memory: Some(memory),
            live: Arc::new(Mutex::new(HashMap::new())),
            recent_dedupe: Arc::new(Mutex::new(HashMap::new())),
            sink: Arc::new(Mutex::new(None)),
            tool_executor: Arc::new(WorkspaceToolExecutor),
            permissions: Arc::new(Mutex::new(None)),
        })
    }

    pub async fn set_permission_store(&self, store: Arc<crate::permissions::PermissionStore>) {
        *self.permissions.lock().await = Some(store);
    }

    pub async fn set_event_sink(&self, sink: ExecutionEventSink) {
        let mut guard = self.sink.lock().await;
        *guard = Some(sink);
    }

    /// Startup reconciliation: mark any non-terminal execution left behind by
    /// a crash, forced close, or restart as terminal `FAILED`.
    pub fn reconcile_stale_on_startup(&self) -> Result<Vec<String>, String> {
        let Some(ref mem) = self.memory else {
            return Ok(Vec::new());
        };
        let reason = "Execution interrupted when ALPHA CODE Desktop closed or restarted before completion. Partial output was preserved; destructive tools were not automatically resumed.";
        mem.reconcile_stale_executions(reason)
            .map_err(|e| format!("Startup execution reconciliation failed: {e}"))
    }

    fn compute_dedupe_key(
        session_id: &str,
        prompt: &str,
        project_id: Option<&str>,
        model_id: &str,
        mode: &str,
        client_request_id: Option<&str>,
    ) -> String {
        let mut hasher = Sha256::new();
        hasher.update(session_id.as_bytes());
        hasher.update(b"|");
        hasher.update(prompt.trim().as_bytes());
        hasher.update(b"|");
        hasher.update(project_id.unwrap_or("").as_bytes());
        hasher.update(b"|");
        hasher.update(model_id.as_bytes());
        hasher.update(b"|");
        hasher.update(mode.as_bytes());
        if let Some(cid) = client_request_id {
            hasher.update(b"|cid:");
            hasher.update(cid.as_bytes());
        }
        hex::encode(hasher.finalize())
    }

    async fn check_duplicate(&self, dedupe_key: &str) -> Option<ExecutionRecord> {
        // Check active executions first.
        let existing_id = {
            let mut dedupe = self.recent_dedupe.lock().await;
            dedupe.retain(|_, (_, ts)| ts.elapsed() < Duration::from_secs(10));
            if let Some((id, ts)) = dedupe.get(dedupe_key) {
                if ts.elapsed() < Duration::from_secs(2) {
                    Some(id.clone())
                } else {
                    None
                }
            } else {
                None
            }
        };
        if let Some(id) = existing_id {
            if let Some(mut rec) = self.get_execution_record(&id).await {
                rec.deduplicated = true;
                return Some(rec);
            }
        }
        // Also check currently active runs with same dedupe key.
        let live_handles: Vec<Arc<Mutex<LiveExecution>>> = {
            let guard = self.live.lock().await;
            guard.values().cloned().collect()
        };
        for handle in live_handles {
            let state = handle.lock().await;
            if state.dedupe_key == dedupe_key && !state.record.status.is_terminal() {
                let mut rec = state.record.clone();
                rec.deduplicated = true;
                return Some(rec);
            }
        }
        None
    }

    pub async fn active_count(&self) -> usize {
        self.live.lock().await.len()
    }

    /// Launch an execution driven by a `ProviderAdapter` (HTTP or mock).
    /// Returns immediately once the execution record is created and registered (`QUEUED`).
    pub async fn start_with_adapter(
        self: &Arc<Self>,
        cfg: HarnessRunConfig,
        adapter: Arc<dyn ProviderAdapter>,
    ) -> Result<ExecutionRecord, String> {
        let prompt = cfg.prompt.trim().to_string();
        if prompt.is_empty() {
            return Err("Prompt cannot be empty.".to_string());
        }
        let dedupe_key = Self::compute_dedupe_key(
            &cfg.session_id,
            &prompt,
            cfg.project_id.as_deref(),
            &cfg.model_id,
            &cfg.mode,
            cfg.client_request_id.as_deref(),
        );
        if let Some(dup) = self.check_duplicate(&dedupe_key).await {
            return Ok(dup);
        }

        let (exec_id, handle, initial_record) = self.register_execution(&cfg, dedupe_key).await?;
        let mgr = Arc::clone(self);
        tokio::spawn(async move {
            mgr.drive_adapter_execution(exec_id, handle, cfg, adapter)
                .await;
        });
        Ok(initial_record)
    }

    /// Synchronous helper for tests / callers that want the terminal record directly.
    pub async fn run_to_completion_with_adapter(
        self: &Arc<Self>,
        cfg: HarnessRunConfig,
        adapter: Arc<dyn ProviderAdapter>,
    ) -> Result<ExecutionRecord, String> {
        let prompt = cfg.prompt.trim().to_string();
        if prompt.is_empty() {
            return Err("Prompt cannot be empty.".to_string());
        }
        let dedupe_key = Self::compute_dedupe_key(
            &cfg.session_id,
            &prompt,
            cfg.project_id.as_deref(),
            &cfg.model_id,
            &cfg.mode,
            cfg.client_request_id.as_deref(),
        );
        if let Some(dup) = self.check_duplicate(&dedupe_key).await {
            return Ok(dup);
        }
        let (exec_id, handle, _) = self.register_execution(&cfg, dedupe_key).await?;
        self.drive_adapter_execution(exec_id.clone(), handle, cfg, adapter)
            .await;
        self.get_execution_record(&exec_id)
            .await
            .ok_or_else(|| "Execution record missing after completion.".to_string())
    }

    /// Launch a legacy CLI (`alpha run --no-update --ndjson`) subprocess wrapped inside
    /// the exact same deterministic state machine, cancellation, timeout, and persistence.
    pub async fn start_cli_fallback(
        self: &Arc<Self>,
        cfg: HarnessRunConfig,
        alpha_bin: PathBuf,
        env_pairs: Vec<(String, String)>,
        formatted_prompt: String,
    ) -> Result<ExecutionRecord, String> {
        let prompt = cfg.prompt.trim().to_string();
        if prompt.is_empty() {
            return Err("Prompt cannot be empty.".to_string());
        }
        let dedupe_key = Self::compute_dedupe_key(
            &cfg.session_id,
            &prompt,
            cfg.project_id.as_deref(),
            &cfg.model_id,
            &cfg.mode,
            cfg.client_request_id.as_deref(),
        );
        if let Some(dup) = self.check_duplicate(&dedupe_key).await {
            return Ok(dup);
        }
        let (exec_id, handle, initial_record) = self.register_execution(&cfg, dedupe_key).await?;
        let mgr = Arc::clone(self);
        tokio::spawn(async move {
            mgr.drive_cli_execution(exec_id, handle, cfg, alpha_bin, env_pairs, formatted_prompt)
                .await;
        });
        Ok(initial_record)
    }

    /// Execute a prompt via the official OpenCode ACP subprocess adapter (`opencode acp`)
    /// inside the same authoritative execution lifecycle, cancellation, timeout, and SQLite v4
    /// conversation persistence used by native ALPHA providers.
    pub async fn start_opencode_acp(
        self: &Arc<Self>,
        cfg: HarnessRunConfig,
        opencode: Arc<crate::opencode_acp::OpenCodeAcpManager>,
        app: Option<tauri::AppHandle>,
        cwd: PathBuf,
    ) -> Result<ExecutionRecord, String> {
        let prompt = cfg.prompt.trim().to_string();
        if prompt.is_empty() {
            return Err("Prompt cannot be empty.".to_string());
        }
        let dedupe_key = Self::compute_dedupe_key(
            &cfg.session_id,
            &prompt,
            cfg.project_id.as_deref(),
            &cfg.model_id,
            &cfg.mode,
            cfg.client_request_id.as_deref(),
        );
        if let Some(dup) = self.check_duplicate(&dedupe_key).await {
            return Ok(dup);
        }
        let (exec_id, handle, initial_record) = self.register_execution(&cfg, dedupe_key).await?;
        let mgr = Arc::clone(self);
        tokio::spawn(async move {
            mgr.drive_opencode_execution(exec_id, handle, cfg, opencode, app, cwd)
                .await;
        });
        Ok(initial_record)
    }

    async fn drive_opencode_execution(
        &self,
        exec_id: String,
        handle: Arc<Mutex<LiveExecution>>,
        cfg: HarnessRunConfig,
        opencode: Arc<crate::opencode_acp::OpenCodeAcpManager>,
        app: Option<tauri::AppHandle>,
        cwd: PathBuf,
    ) {
        self.transition(
            &handle,
            ExecutionStatus::Queued,
            "Queued for OpenCode ACP…",
            "execution.queued",
            json!({ "inference_owner": "opencode-acp" }),
        )
        .await;
        self.transition(
            &handle,
            ExecutionStatus::Initializing,
            "Connecting to official OpenCode ACP runtime…",
            "execution.started",
            json!({ "inference_owner": "opencode-acp" }),
        )
        .await;

        let cancel = { handle.lock().await.cancel.clone() };
        if cancel.is_set() {
            self.finalize_terminal(
                &exec_id,
                &handle,
                ExecutionStatus::Cancelled,
                "Cancelled before OpenCode started",
                "execution.cancelled",
                None,
                Some("user_cancelled".to_string()),
                json!({}),
            )
            .await;
            return;
        }

        let cur_state = opencode.status(false).await.connection_state;
        if cur_state == crate::opencode_acp::OpenCodeConnectionState::Disconnected
            || cur_state == crate::opencode_acp::OpenCodeConnectionState::Error
        {
            if let Err(e) = opencode.connect(Some(cwd.clone()), app.clone()).await {
                self.finalize_terminal(
                    &exec_id,
                    &handle,
                    ExecutionStatus::Failed,
                    "OpenCode ACP connection failed",
                    "execution.failed",
                    Some(e.clone()),
                    Some("opencode_connect_failed".to_string()),
                    json!({ "error": redact_secrets(&e) }),
                )
                .await;
                return;
            }
        }

        self.transition(
            &handle,
            ExecutionStatus::Running,
            "Running via OpenCode ACP (OpenCode-managed inference)…",
            "execution.running",
            json!({ "inference_owner": "opencode-acp" }),
        )
        .await;

        let model_opt = if cfg.model_id.trim().is_empty() || cfg.model_id == "default" {
            None
        } else {
            Some(cfg.model_id.clone())
        };
        let timeout = cfg.budget.total_timeout();
        let oc_cancel = Arc::clone(&opencode);
        let app_cancel = app.clone();
        let cancel_watch = cancel.clone();
        let watcher = tokio::spawn(async move {
            while !cancel_watch.is_set() {
                tokio::time::sleep(Duration::from_millis(120)).await;
            }
            let _ = oc_cancel.cancel_active_task(app_cancel.as_ref()).await;
        });

        let res = opencode
            .run_prompt(
                &cfg.prompt,
                &cwd,
                Some(&cfg.session_id),
                model_opt.as_deref(),
                timeout,
                app.as_ref(),
            )
            .await;
        watcher.abort();

        match res {
            Ok(out) => {
                if !out.output_text.is_empty() {
                    let ev = {
                        let mut st = handle.lock().await;
                        st.record.output_text = out.output_text.clone();
                        st.record.updated_at = Utc::now().to_rfc3339();
                        let seq = st.next_seq;
                        st.next_seq += 1;
                        ExecutionEvent::new(
                            &exec_id,
                            &cfg.session_id,
                            Some(&cfg.agent_id),
                            "model.delta",
                            seq,
                            ExecutionStatus::Running,
                            json!({ "delta": out.output_text, "source": "opencode-acp" }),
                        )
                    };
                    self.persist_and_emit(ev).await;
                }
                if out.cancelled || cancel.is_set() {
                    self.finalize_terminal(
                        &exec_id,
                        &handle,
                        ExecutionStatus::Cancelled,
                        "Cancelled",
                        "execution.cancelled",
                        None,
                        Some("opencode_cancelled".to_string()),
                        json!({ "stop_reason": out.stop_reason }),
                    )
                    .await;
                } else {
                    self.transition(
                        &handle,
                        ExecutionStatus::Finalizing,
                        "Finalizing OpenCode ACP response…",
                        "execution.finalizing",
                        json!({}),
                    )
                    .await;
                    self.finalize_terminal(
                        &exec_id,
                        &handle,
                        ExecutionStatus::Completed,
                        "Completed via OpenCode ACP",
                        "execution.completed",
                        None,
                        Some(out.stop_reason.clone()),
                        json!({ "stop_reason": out.stop_reason, "opencode_session_id": out.session_id }),
                    )
                    .await;
                }
            }
            Err(err) => {
                let term = if cancel.is_set() {
                    ExecutionStatus::Cancelled
                } else {
                    ExecutionStatus::Failed
                };
                self.finalize_terminal(
                    &exec_id,
                    &handle,
                    term,
                    if term == ExecutionStatus::Cancelled { "Cancelled" } else { "OpenCode ACP failed" },
                    if term == ExecutionStatus::Cancelled { "execution.cancelled" } else { "execution.failed" },
                    if term == ExecutionStatus::Cancelled { None } else { Some(err.clone()) },
                    Some("opencode_error".to_string()),
                    json!({ "error": redact_secrets(&err) }),
                )
                .await;
            }
        }
    }

    /// Record an immediate initialization failure (never entering `RUNNING`).
    pub async fn fail_before_running(
        &self,
        cfg: &HarnessRunConfig,
        error_msg: &str,
    ) -> Result<ExecutionRecord, String> {
        let dedupe_key = Self::compute_dedupe_key(
            &cfg.session_id,
            &cfg.prompt,
            cfg.project_id.as_deref(),
            &cfg.model_id,
            &cfg.mode,
            cfg.client_request_id.as_deref(),
        );
        let (exec_id, handle, _) = self.register_execution(cfg, dedupe_key).await?;
        self.transition(&handle, ExecutionStatus::Initializing, "Validating provider & credentials…", "execution.started", json!({})).await;
        self.finalize_terminal(
            &exec_id,
            &handle,
            ExecutionStatus::Failed,
            "Initialization failed",
            "execution.failed",
            Some(error_msg.to_string()),
            Some("init_failed".to_string()),
            json!({ "error": redact_secrets(error_msg), "phase": "initializing" }),
        )
        .await;
        self.get_execution_record(&exec_id)
            .await
            .ok_or_else(|| "Execution record missing.".to_string())
    }

    async fn register_execution(
        &self,
        cfg: &HarnessRunConfig,
        dedupe_key: String,
    ) -> Result<(String, Arc<Mutex<LiveExecution>>, ExecutionRecord), String> {
        let exec_id = format!("exec-{}", Uuid::new_v4().simple());
        let now = Utc::now().to_rfc3339();
        let budget = cfg.budget.clone().sanitized();
        let mut record = ExecutionRecord {
            id: exec_id.clone(),
            session_id: cfg.session_id.clone(),
            parent_execution_id: cfg.parent_execution_id.clone(),
            project_id: cfg.project_id.clone(),
            agent_id: Some(cfg.agent_id.clone()),
            agent_role: Some(cfg.agent_role.as_str().to_string()),
            provider_id: Some(cfg.provider_id.clone()),
            model_id: Some(cfg.model_id.clone()),
            mode: cfg.mode.clone(),
            prompt: cfg.prompt.trim().to_string(),
            status: ExecutionStatus::Created,
            stage_label: "Creating execution…".to_string(),
            created_at: now.clone(),
            started_at: None,
            completed_at: None,
            updated_at: now.clone(),
            output_text: String::new(),
            error_message: None,
            stop_reason: None,
            budget: budget.clone(),
            metrics: ExecutionMetrics::default(),
            warnings: Vec::new(),
            deduplicated: false,
        };

        if let Some(ref mem) = self.memory {
            let _ = mem.ensure_conversation(
                &cfg.session_id,
                Some(&cfg.prompt),
                cfg.project_id.as_deref(),
                Some(&cfg.provider_id),
                Some(&cfg.model_id),
            );
            mem.insert_execution_run(&record_to_persisted(&record))
                .map_err(|e| format!("Failed persisting execution record: {e}"))?;
            let user_msg = mem.add_conversation_message(
                &cfg.session_id,
                Some(&exec_id),
                "user",
                cfg.prompt.trim(),
                Some(&cfg.provider_id),
                Some(&cfg.model_id),
                "COMPLETED",
                None,
            );
            let asst_msg = mem.add_conversation_message(
                &cfg.session_id,
                Some(&exec_id),
                "assistant",
                "",
                Some(&cfg.provider_id),
                Some(&cfg.model_id),
                "QUEUED",
                None,
            );
            log_event(
                "INFO",
                &format!(
                    "conversation_op op=start_execution conversation_id={} execution_id={} user_msg_ok={} asst_msg_ok={}",
                    cfg.session_id,
                    exec_id,
                    user_msg.is_ok(),
                    asst_msg.is_ok()
                ),
            );
        }

        let created_ev = ExecutionEvent::new(
            &exec_id,
            &cfg.session_id,
            Some(&cfg.agent_id),
            "execution.created",
            1,
            ExecutionStatus::Created,
            json!({
                "provider_id": cfg.provider_id,
                "model_id": cfg.model_id,
                "mode": cfg.mode,
                "role": cfg.agent_role.as_str(),
            }),
        );
        self.persist_and_emit(created_ev).await;

        let handle = Arc::new(Mutex::new(LiveExecution {
            record: record.clone(),
            next_seq: 2,
            cancel: InterruptSignal::new(),
            child_cancels: Vec::new(),
            child_pid: None,
            accepting_tools: true,
            last_tool_sig: None,
            identical_streak: 0,
            no_progress_rounds: 0,
            last_output_len: 0,
            last_delta_emit: Instant::now() - Duration::from_secs(1),
            dedupe_key: dedupe_key.clone(),
        }));

        {
            let mut live = self.live.lock().await;
            live.insert(exec_id.clone(), Arc::clone(&handle));
        }
        {
            let mut dedupe = self.recent_dedupe.lock().await;
            dedupe.insert(dedupe_key, (exec_id.clone(), Instant::now()));
        }

        // Immediately advance CREATED -> QUEUED.
        self.transition(
            &handle,
            ExecutionStatus::Queued,
            "Queued for execution…",
            "execution.state.transition",
            json!({ "from": "CREATED", "to": "QUEUED" }),
        )
        .await;
        record = handle.lock().await.record.clone();
        Ok((exec_id, handle, record))
    }

    async fn emit_event_for(
        &self,
        handle: &Arc<Mutex<LiveExecution>>,
        agent_id: Option<&str>,
        event_type: &str,
        payload: Value,
    ) {
        let ev = {
            let mut state = handle.lock().await;
            let seq = state.next_seq;
            state.next_seq += 1;
            ExecutionEvent::new(
                &state.record.id,
                &state.record.session_id,
                agent_id.or(state.record.agent_id.as_deref()),
                event_type,
                seq,
                state.record.status,
                payload,
            )
        };
        self.persist_and_emit(ev).await;
    }

    async fn persist_and_emit(&self, mut ev: ExecutionEvent) {
        // Ensure payload is redacted before hitting disk or IPC.
        let raw = serde_json::to_string(&ev.payload).unwrap_or_else(|_| "{}".to_string());
        let clean = redact_secrets(&raw);
        if let Ok(v) = serde_json::from_str::<Value>(&clean) {
            ev.payload = v;
        }
        if let Some(ref mem) = self.memory {
            let _ = mem.append_execution_event(&PersistedExecutionEvent {
                execution_id: ev.execution_id.clone(),
                session_id: ev.session_id.clone(),
                agent_id: ev.agent_id.clone(),
                event_type: ev.event_type.clone(),
                sequence_number: ev.sequence_number,
                timestamp: ev.timestamp.clone(),
                payload_json: clean,
            });
        }
        let sink_opt = self.sink.lock().await.clone();
        if let Some(sink) = sink_opt {
            sink(ev);
        }
    }

    async fn transition(
        &self,
        handle: &Arc<Mutex<LiveExecution>>,
        next: ExecutionStatus,
        stage_label: &str,
        event_type: &str,
        payload: Value,
    ) -> bool {
        let (ev_opt, persist_snapshot) = {
            let mut state = handle.lock().await;
            let prev = state.record.status;
            if prev.is_terminal() || !prev.can_transition_to(next) {
                return false;
            }
            let now = Utc::now().to_rfc3339();
            state.record.status = next;
            state.record.stage_label = stage_label.to_string();
            state.record.updated_at = now.clone();
            if next == ExecutionStatus::Running && state.record.started_at.is_none() {
                state.record.started_at = Some(now.clone());
            }
            let seq = state.next_seq;
            state.next_seq += 1;
            let mut p = payload;
            if let Some(obj) = p.as_object_mut() {
                obj.entry("stage".to_string())
                    .or_insert_with(|| Value::String(stage_label.to_string()));
                obj.entry("from".to_string())
                    .or_insert_with(|| Value::String(prev.as_str().to_string()));
                obj.entry("to".to_string())
                    .or_insert_with(|| Value::String(next.as_str().to_string()));
            }
            let ev = ExecutionEvent::new(
                &state.record.id,
                &state.record.session_id,
                state.record.agent_id.as_deref(),
                event_type,
                seq,
                next,
                p,
            );
            (
                Some(ev),
                Some((
                    state.record.id.clone(),
                    next.as_str().to_string(),
                    state.record.started_at.clone(),
                    state.record.output_text.clone(),
                    serde_json::to_string(&state.record.metrics).unwrap_or_else(|_| "{}".to_string()),
                )),
            )
        };

        if let (Some(mem), Some((id, status, started_at, output, metrics_json))) =
            (&self.memory, persist_snapshot)
        {
            let _ = mem.update_execution_run(
                &id,
                &status,
                started_at.as_deref(),
                None,
                &output,
                None,
                None,
                &metrics_json,
            );
        }
        if let Some(ev) = ev_opt {
            self.persist_and_emit(ev).await;
        }
        true
    }

    /// Atomic idempotent terminalizer: guarantees cancel-vs-completion race safety.
    /// First caller to transition into a terminal status wins; subsequent calls are no-ops.
    #[allow(clippy::too_many_arguments)]
    async fn finalize_terminal(
        &self,
        exec_id: &str,
        handle: &Arc<Mutex<LiveExecution>>,
        terminal: ExecutionStatus,
        stage_label: &str,
        event_type: &str,
        error_message: Option<String>,
        stop_reason: Option<String>,
        payload: Value,
    ) -> bool {
        debug_assert!(terminal.is_terminal());
        let (ev_opt, db_args) = {
            let mut state = handle.lock().await;
            if state.record.status.is_terminal() {
                return false; // Immutable terminal state: idempotent no-op!
            }
            state.accepting_tools = false;
            let now = Utc::now().to_rfc3339();
            let clean_err = error_message.map(|m| redact_secrets(&m));
            state.record.status = terminal;
            state.record.stage_label = stage_label.to_string();
            state.record.completed_at = Some(now.clone());
            state.record.updated_at = now.clone();
            if clean_err.is_some() {
                state.record.error_message = clean_err.clone();
            }
            if stop_reason.is_some() {
                state.record.stop_reason = stop_reason.clone();
            }
            let seq = state.next_seq;
            state.next_seq += 1;
            let mut p = payload;
            if let Some(obj) = p.as_object_mut() {
                obj.entry("status".to_string())
                    .or_insert_with(|| Value::String(terminal.as_str().to_string()));
                obj.entry("stage".to_string())
                    .or_insert_with(|| Value::String(stage_label.to_string()));
                obj.entry("output_text".to_string())
                    .or_insert_with(|| Value::String(state.record.output_text.clone()));
                obj.entry("metrics".to_string())
                    .or_insert_with(|| serde_json::to_value(&state.record.metrics).unwrap_or(json!({})));
                if let Some(ref e) = clean_err {
                    obj.entry("error".to_string())
                        .or_insert_with(|| Value::String(e.clone()));
                }
                if let Some(ref sr) = stop_reason {
                    obj.entry("stop_reason".to_string())
                        .or_insert_with(|| Value::String(sr.clone()));
                }
            }
            let ev = ExecutionEvent::new(
                &state.record.id,
                &state.record.session_id,
                state.record.agent_id.as_deref(),
                event_type,
                seq,
                terminal,
                p,
            );
            (
                Some(ev),
                Some((
                    state.record.id.clone(),
                    terminal.as_str().to_string(),
                    state.record.started_at.clone(),
                    state.record.completed_at.clone(),
                    state.record.output_text.clone(),
                    clean_err,
                    stop_reason,
                    serde_json::to_string(&state.record.metrics).unwrap_or_else(|_| "{}".to_string()),
                )),
            )
        };

        // Remove from live map so resources/channels are released cleanly.
        {
            let mut live = self.live.lock().await;
            live.remove(exec_id);
        }

        if let (Some(mem), Some((id, status, started_at, completed_at, output, err, sr, metrics_json))) =
            (&self.memory, db_args)
        {
            let _ = mem.update_execution_run(
                &id,
                &status,
                started_at.as_deref(),
                completed_at.as_deref(),
                &output,
                err.as_deref(),
                sr.as_deref(),
                &metrics_json,
            );
            let _ = mem.update_assistant_message_for_execution(
                &id,
                &output,
                &status,
                err.as_deref(),
            );
            log_event(
                "INFO",
                &format!(
                    "conversation_op op=finalize_execution execution_id={id} status={status} output_len={}",
                    output.len()
                ),
            );
        }
        if let Some(ev) = ev_opt {
            self.persist_and_emit(ev).await;
        }
        true
    }

    /// Real backend cancellation propagating through the entire execution tree.
    pub async fn cancel_execution(&self, execution_id: &str) -> Result<ExecutionRecord, String> {
        let handle_opt = self.live.lock().await.get(execution_id).cloned();
        let Some(handle) = handle_opt else {
            // Already exited/terminal: return authoritative persisted record instead of erroring!
            if let Some(rec) = self.get_execution_record(execution_id).await {
                return Ok(rec);
            }
            return Err(format!("Execution '{execution_id}' not found."));
        };

        let (parent_sig, children, pid) = {
            let mut state = handle.lock().await;
            if state.record.status.is_terminal() {
                return Ok(state.record.clone());
            }
            state.accepting_tools = false;
            (
                state.cancel.clone(),
                state.child_cancels.clone(),
                state.child_pid.take(),
            )
        };

        self.emit_event_for(
            &handle,
            None,
            "execution.cancellation.requested",
            json!({ "execution_id": execution_id }),
        )
        .await;

        // Fire cancellation across the entire execution tree.
        parent_sig.fire();
        for child in children {
            child.fire();
        }
        if let Some(p) = pid {
            kill_process_tree(p);
        }

        // Transition atomically if the worker hasn't already finalized first.
        let _ = self
            .finalize_terminal(
                execution_id,
                &handle,
                ExecutionStatus::Cancelled,
                "Cancelled by user",
                "execution.cancelled",
                None,
                Some("user_cancelled".to_string()),
                json!({ "reason": "user_cancelled" }),
            )
            .await;

        self.get_execution_record(execution_id)
            .await
            .ok_or_else(|| "Execution record missing after cancellation.".to_string())
    }

    /// Cancel every active execution cleanly on app exit.
    pub async fn shutdown_all(&self) {
        let ids: Vec<String> = self.live.lock().await.keys().cloned().collect();
        for id in ids {
            let _ = self.cancel_execution(&id).await;
        }
    }

    async fn drive_adapter_execution(
        self: &Arc<Self>,
        exec_id: String,
        handle: Arc<Mutex<LiveExecution>>,
        cfg: HarnessRunConfig,
        adapter: Arc<dyn ProviderAdapter>,
    ) {
        let start_time = Instant::now();
        let total_deadline = start_time + cfg.budget.total_timeout();
        let cancel = { handle.lock().await.cancel.clone() };

        // Step 2: INITIALIZING
        if !self
            .transition(
                &handle,
                ExecutionStatus::Initializing,
                "Initializing agent harness…",
                "execution.started",
                json!({ "provider_id": cfg.provider_id, "model_id": cfg.model_id }),
            )
            .await
        {
            return;
        }

        if cancel.is_set() {
            let _ = self
                .finalize_terminal(
                    &exec_id,
                    &handle,
                    ExecutionStatus::Cancelled,
                    "Cancelled by user",
                    "execution.cancelled",
                    None,
                    Some("user_cancelled".to_string()),
                    json!({}),
                )
                .await;
            return;
        }

        // Step 3: PLANNING (lightweight single-agent path by default!)
        self.emit_event_for(
            &handle,
            Some(&cfg.agent_id),
            "execution.planning",
            json!({
                "mode": cfg.mode,
                "multi_agent": cfg.multi_agent_nodes.as_ref().is_some_and(|n| !n.is_empty()),
                "stage": "Planning task...",
            }),
        )
        .await;

        if !self
            .transition(
                &handle,
                ExecutionStatus::Running,
                "Running task...",
                "execution.state.transition",
                json!({}),
            )
            .await
        {
            return;
        }

        if let Some(nodes) = cfg.multi_agent_nodes.clone().filter(|n| !n.is_empty()) {
            self.run_multi_agent_dag(&exec_id, &handle, &cfg, nodes, total_deadline, start_time)
                .await;
            return;
        }

        let result = self
            .run_single_agent_loop(
                &exec_id,
                &handle,
                &cfg,
                &cfg.agent_id,
                cfg.agent_role,
                adapter,
                &cfg.model_id,
                &cfg.allowed_tools,
                cfg.system_prompt.clone(),
                cfg.prior_messages.clone(),
                &cfg.prompt,
                cancel.clone(),
                total_deadline,
                start_time,
            )
            .await;

        {
            let mut state = handle.lock().await;
            state.record.metrics.elapsed_ms = start_time.elapsed().as_millis() as u64;
        }

        match result {
            Ok((final_text, stop_reason, warnings)) => {
                {
                    let mut state = handle.lock().await;
                    if !final_text.is_empty() {
                        state.record.output_text = final_text;
                    }
                    state.record.warnings.extend(warnings.clone());
                }
                if !self
                    .transition(
                        &handle,
                        ExecutionStatus::Finalizing,
                        "Preparing final response...",
                        "execution.finalizing",
                        json!({ "warnings": warnings }),
                    )
                    .await
                {
                    return;
                }
                let _ = self
                    .finalize_terminal(
                        &exec_id,
                        &handle,
                        ExecutionStatus::Completed,
                        "Completed",
                        "execution.completed",
                        None,
                        Some(stop_reason),
                        json!({ "warnings": warnings }),
                    )
                    .await;
            }
            Err(err) => {
                let term = err.terminal_status();
                let ev_type = match term {
                    ExecutionStatus::Cancelled => "execution.cancelled",
                    ExecutionStatus::TimedOut => "execution.timed_out",
                    ExecutionStatus::BudgetExceeded => "execution.budget.warning",
                    _ => "execution.failed",
                };
                if term == ExecutionStatus::BudgetExceeded {
                    self.emit_event_for(
                        &handle,
                        None,
                        "execution.budget.warning",
                        json!({ "reason": err.message(), "terminal": true }),
                    )
                    .await;
                }
                let stage = match term {
                    ExecutionStatus::Cancelled => "Cancelled by user",
                    ExecutionStatus::TimedOut => "Timed out",
                    ExecutionStatus::BudgetExceeded => "Stopped at execution limit",
                    _ => "Failed",
                };
                let _ = self
                    .finalize_terminal(
                        &exec_id,
                        &handle,
                        term,
                        stage,
                        if term == ExecutionStatus::BudgetExceeded { "execution.failed" } else { ev_type },
                        Some(err.message()),
                        Some(err.kind().to_string()),
                        json!({ "error_kind": err.kind() }),
                    )
                    .await;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_single_agent_loop(
        &self,
        exec_id: &str,
        handle: &Arc<Mutex<LiveExecution>>,
        cfg: &HarnessRunConfig,
        agent_id: &str,
        role: ExecutionRole,
        adapter: Arc<dyn ProviderAdapter>,
        model_id: &str,
        allowed_tools: &[String],
        system_prompt: Option<String>,
        mut messages: Vec<ChatMessage>,
        user_prompt: &str,
        cancel: InterruptSignal,
        total_deadline: Instant,
        start_time: Instant,
    ) -> Result<(String, String, Vec<String>), HarnessError> {
        let mut warnings = Vec::new();
        messages.push(ChatMessage {
            role: "user".to_string(),
            content: user_prompt.to_string(),
            tool_calls: Vec::new(),
            tool_call_id: None,
            tool_name: None,
        });

        let caps = adapter.capabilities();
        let tool_specs = if caps.tool_calling {
            self.tool_executor
                .specs()
                .into_iter()
                .filter(|s| crate::execution_tools::is_tool_permitted(&s.name, &cfg.mode, allowed_tools))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };

        let mut accumulated_text = String::new();
        let mut iterations = 0usize;
        let mut tool_calls_used = 0usize;

        loop {
            if cancel.is_set() {
                return Err(HarnessError::Cancelled);
            }
            if Instant::now() >= total_deadline {
                return Err(HarnessError::Timeout {
                    message: format!(
                        "Execution exceeded total timeout of {}ms.",
                        cfg.budget.total_timeout().as_millis()
                    ),
                });
            }
            iterations += 1;
            if iterations > cfg.budget.max_iterations {
                return Err(HarnessError::BudgetExceeded {
                    message: format!(
                        "Execution exceeded maximum agent iterations ({}). Partial output preserved.",
                        cfg.budget.max_iterations
                    ),
                });
            }
            {
                let mut state = handle.lock().await;
                state.record.metrics.iterations = iterations;
                state.record.metrics.elapsed_ms = start_time.elapsed().as_millis() as u64;
            }

            let _ = self
                .transition(
                    handle,
                    ExecutionStatus::Thinking,
                    &format!("Thinking ({model_id})..."),
                    "execution.model.requested",
                    json!({ "iteration": iterations, "model": model_id, "provider": adapter.provider_id() }),
                )
                .await;

            // If we re-entered from WaitingForTool, record the model request explicitly.
            let remaining = total_deadline.saturating_duration_since(Instant::now());
            let req_timeout = cfg.budget.model_timeout().min(remaining);
            let model_req = ModelRequest {
                model: model_id.to_string(),
                system_prompt: system_prompt.clone().or_else(|| Some(role.system_prompt().to_string())),
                messages: messages.clone(),
                tools: tool_specs.clone(),
                temperature: cfg.temperature,
                max_output_tokens: cfg.max_output_tokens,
                stream: caps.streaming,
                timeout: req_timeout,
            };

            let resp = self
                .call_model_with_retry(handle, agent_id, &adapter, &model_req, &cfg.budget, &cancel, total_deadline)
                .await?;

            // Update token metrics.
            {
                let mut state = handle.lock().await;
                state.record.metrics.input_tokens = state
                    .record
                    .metrics
                    .input_tokens
                    .saturating_add(resp.usage.input_tokens);
                state.record.metrics.output_tokens = state
                    .record
                    .metrics
                    .output_tokens
                    .saturating_add(resp.usage.output_tokens);
                state.record.metrics.elapsed_ms = start_time.elapsed().as_millis() as u64;
            }

            if !resp.text.is_empty() {
                if !accumulated_text.is_empty() && !resp.tool_calls.is_empty() {
                    accumulated_text.push_str("\n\n");
                }
                if resp.tool_calls.is_empty() {
                    accumulated_text = if accumulated_text.is_empty() {
                        resp.text.clone()
                    } else if accumulated_text.ends_with(&resp.text) {
                        accumulated_text
                    } else {
                        format!("{accumulated_text}\n\n{}", resp.text)
                    };
                } else {
                    accumulated_text.push_str(&resp.text);
                }
                let mut state = handle.lock().await;
                state.record.output_text = accumulated_text.clone();
            }

            // Step 7: Completion detection by normalized FinishReason.
            match &resp.finish_reason {
                FinishReason::ContentFilter => {
                    return Err(HarnessError::ContentFiltered {
                        message: "Model stopped due to content_filter / safety policy.".to_string(),
                    });
                }
                FinishReason::Length => {
                    warnings.push("Output reached the model token limit (finish_reason=length). Use Continue to request the rest.".to_string());
                    if accumulated_text.trim().is_empty() {
                        accumulated_text = "[Truncated: model reached output token limit before producing visible text.]".to_string();
                    }
                    return Ok((accumulated_text, "length".to_string(), warnings));
                }
                FinishReason::Error(reason) => {
                    return Err(HarnessError::Provider {
                        message: format!("Model stopped with error finish_reason: {reason}"),
                    });
                }
                FinishReason::Incomplete => {
                    return Err(HarnessError::StreamDropped {
                        message: "Model response ended without a completion finish_reason.".to_string(),
                    });
                }
                FinishReason::Stop => {
                    if resp.tool_calls.is_empty() {
                        if accumulated_text.trim().is_empty() {
                            return Err(HarnessError::EmptyOutput {
                                message: "Model completed with empty output.".to_string(),
                            });
                        }
                        return Ok((accumulated_text, "stop".to_string(), warnings));
                    }
                    // Some compatible servers return finish_reason=stop alongside tool_calls.
                }
                FinishReason::ToolCalls => {
                    if resp.tool_calls.is_empty() {
                        return Err(HarnessError::MalformedToolCall {
                            message: "Model reported finish_reason=tool_calls without emitting any tool call.".to_string(),
                        });
                    }
                }
            }

            // Step 5: Execute requested tools inside budget, permission, timeout & loop guards.
            let accepting = { handle.lock().await.accepting_tools };
            if !accepting || cancel.is_set() {
                return Err(HarnessError::Cancelled);
            }

            messages.push(ChatMessage {
                role: "assistant".to_string(),
                content: resp.text.clone(),
                tool_calls: resp.tool_calls.clone(),
                tool_call_id: None,
                tool_name: None,
            });

            let _ = self
                .transition(
                    handle,
                    ExecutionStatus::ToolCalling,
                    "Preparing tool call...",
                    "execution.tool.requested",
                    json!({ "count": resp.tool_calls.len() }),
                )
                .await;

            for tc in resp.tool_calls {
                if cancel.is_set() {
                    return Err(HarnessError::Cancelled);
                }
                tool_calls_used += 1;
                if tool_calls_used > cfg.budget.max_tool_calls {
                    return Err(HarnessError::BudgetExceeded {
                        message: format!(
                            "Execution exceeded maximum tool calls ({}). Partial output preserved.",
                            cfg.budget.max_tool_calls
                        ),
                    });
                }
                // Consecutive identical tool-call loop protection.
                let sig = (
                    tc.name.clone(),
                    serde_json::to_string(&tc.arguments).unwrap_or_default(),
                );
                let streak = {
                    let mut state = handle.lock().await;
                    state.record.metrics.tool_calls = tool_calls_used;
                    if state.last_tool_sig.as_ref() == Some(&sig) {
                        state.identical_streak = state.identical_streak.saturating_add(1);
                    } else {
                        state.last_tool_sig = Some(sig);
                        state.identical_streak = 1;
                    }
                    state.record.metrics.identical_tool_streak = state.identical_streak;
                    state.identical_streak
                };
                if streak >= cfg.budget.max_consecutive_identical_tool_calls {
                    return Err(HarnessError::BudgetExceeded {
                        message: format!(
                            "Loop protection triggered: tool '{}' was invoked {} consecutive times with identical arguments.",
                            tc.name, streak
                        ),
                    });
                }

                let stage_msg = format!("Running {}...", tc.name);
                let _ = self
                    .transition(
                        handle,
                        ExecutionStatus::WaitingForTool,
                        &stage_msg,
                        "execution.tool.started",
                        json!({ "tool_call_id": tc.id, "tool_name": tc.name, "exec_id": exec_id }),
                    )
                    .await;

                let remaining_tool = total_deadline.saturating_duration_since(Instant::now());
                let tool_timeout = cfg.budget.tool_timeout().min(remaining_tool);
                let perm_store = self.permissions.lock().await.clone();
                let mut policy_ceiling = alpha_agent_runtime::permissions::PermissionPolicy::default();
                if cfg.mode.eq_ignore_ascii_case("review") {
                    policy_ceiling = alpha_agent_runtime::permissions::PermissionPolicy::from_preset(
                        alpha_agent_runtime::permissions::PermissionPreset::PlanOnly,
                    );
                } else if let Some(ref ps) = perm_store {
                    policy_ceiling = ps
                        .effective_policy(Some(&cfg.session_id), cfg.project_id.as_deref())
                        .await;
                }
                let ctx = ToolExecContext {
                    workspace_root: cfg.workspace_root.clone(),
                    mode: cfg.mode.clone(),
                    allowed_tools: allowed_tools.to_vec(),
                    timeout: tool_timeout,
                    session_id: cfg.session_id.clone(),
                    agent_id: agent_id.to_string(),
                    workspace_id: cfg.project_id.clone(),
                    permissions: perm_store,
                    policy_ceiling,
                };

                let exec_res = self
                    .tool_executor
                    .execute(&tc.name, &tc.arguments, &ctx, &cancel)
                    .await;

                match exec_res {
                    Ok(out) => {
                        self.emit_event_for(
                            handle,
                            Some(agent_id),
                            if out.is_error {
                                "execution.tool.failed"
                            } else {
                                "execution.tool.completed"
                            },
                            json!({
                                "tool_call_id": tc.id,
                                "tool_name": tc.name,
                                "duration_ms": out.duration_ms,
                                "is_error": out.is_error,
                                "preview": out.output.chars().take(240).collect::<String>(),
                            }),
                        )
                        .await;
                        messages.push(ChatMessage {
                            role: "tool".to_string(),
                            content: if out.is_error {
                                format!("[tool error] {}", out.output)
                            } else {
                                out.output
                            },
                            tool_calls: Vec::new(),
                            tool_call_id: Some(tc.id),
                            tool_name: Some(tc.name),
                        });
                    }
                    Err(HarnessError::Cancelled) => return Err(HarnessError::Cancelled),
                    Err(HarnessError::Timeout { message }) => {
                        self.emit_event_for(
                            handle,
                            Some(agent_id),
                            "execution.tool.failed",
                            json!({ "tool_call_id": tc.id, "tool_name": tc.name, "error": message, "timeout": true }),
                        )
                        .await;
                        return Err(HarnessError::Timeout { message });
                    }
                    Err(err) => {
                        self.emit_event_for(
                            handle,
                            Some(agent_id),
                            "execution.tool.failed",
                            json!({ "tool_call_id": tc.id, "tool_name": tc.name, "error": err.message() }),
                        )
                        .await;
                        messages.push(ChatMessage {
                            role: "tool".to_string(),
                            content: format!("[tool error] {}", err.message()),
                            tool_calls: Vec::new(),
                            tool_call_id: Some(tc.id),
                            tool_name: Some(tc.name),
                        });
                    }
                }
            }

            // No-progress safeguard across repeated tool iterations producing no text growth.
            let no_progress = {
                let mut state = handle.lock().await;
                let cur_len = state.record.output_text.len();
                if cur_len == state.last_output_len {
                    state.no_progress_rounds = state.no_progress_rounds.saturating_add(1);
                } else {
                    state.last_output_len = cur_len;
                    state.no_progress_rounds = 0;
                }
                state.no_progress_rounds
            };
            if no_progress > cfg.budget.max_no_progress_rounds && iterations >= cfg.budget.max_iterations {
                return Err(HarnessError::BudgetExceeded {
                    message: "No progress detected across consecutive iterations.".to_string(),
                });
            }

            let _ = self
                .transition(
                    handle,
                    ExecutionStatus::Running,
                    "Resuming after tool execution...",
                    "execution.state.transition",
                    json!({ "iteration": iterations }),
                )
                .await;
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn call_model_with_retry(
        &self,
        handle: &Arc<Mutex<LiveExecution>>,
        agent_id: &str,
        adapter: &Arc<dyn ProviderAdapter>,
        request: &ModelRequest,
        budget: &ExecutionBudget,
        cancel: &InterruptSignal,
        total_deadline: Instant,
    ) -> Result<crate::provider_adapter::ModelResponse, HarnessError> {
        let mut attempt = 0u32;
        let max_retries = budget.max_retries;
        let base_delay = budget.retry_base_delay_ms();

        loop {
            if cancel.is_set() {
                return Err(HarnessError::Cancelled);
            }
            let handle_for_delta = Arc::clone(handle);
            let sink_opt = self.sink.lock().await.clone();
            let agent_owned = agent_id.to_string();
            let on_delta: DeltaSink = Arc::new(move |delta: String| {
                if let Ok(mut state) = handle_for_delta.try_lock() {
                    state.record.output_text.push_str(&delta);
                    let should_emit = state.last_delta_emit.elapsed() >= Duration::from_millis(60);
                    if should_emit {
                        state.last_delta_emit = Instant::now();
                        let seq = state.next_seq;
                        state.next_seq += 1;
                        if let Some(ref sink) = sink_opt {
                            sink(ExecutionEvent::new(
                                &state.record.id,
                                &state.record.session_id,
                                Some(&agent_owned),
                                "execution.model.streaming",
                                seq,
                                state.record.status,
                                json!({ "delta": delta, "partial_len": state.record.output_text.len() }),
                            ));
                        }
                    }
                }
            });

            let result = adapter.execute_turn(request, cancel, on_delta).await;
            match result {
                Ok(resp) => return Ok(resp),
                Err(err) => {
                    if !err.is_retryable() || attempt >= max_retries || cancel.is_set() {
                        return Err(err);
                    }
                    attempt += 1;
                    {
                        let mut state = handle.lock().await;
                        state.record.metrics.retries = state.record.metrics.retries.saturating_add(1);
                    }
                    // Exponential backoff with deterministic bounded jitter.
                    let exp = base_delay.saturating_mul(1u64 << (attempt - 1));
                    let jitter = (Utc::now().timestamp_subsec_millis() as u64 % (base_delay.max(2) / 2).max(1))
                        .min(base_delay);
                    let delay_ms = err
                        .retry_after_ms()
                        .unwrap_or_else(|| exp.saturating_add(jitter))
                        .min(5_000);
                    let remaining = total_deadline.saturating_duration_since(Instant::now());
                    if Duration::from_millis(delay_ms) >= remaining {
                        return Err(HarnessError::Timeout {
                            message: "Total execution timeout exhausted during retry backoff.".to_string(),
                        });
                    }
                    self.emit_event_for(
                        handle,
                        Some(agent_id),
                        "execution.budget.warning",
                        json!({
                            "retry_attempt": attempt,
                            "max_retries": max_retries,
                            "delay_ms": delay_ms,
                            "reason": err.message(),
                        }),
                    )
                    .await;
                    let sleeper = tokio::time::sleep(Duration::from_millis(delay_ms));
                    tokio::pin!(sleeper);
                    tokio::select! {
                        biased;
                        _ = cancel.notified() => return Err(HarnessError::Cancelled),
                        _ = &mut sleeper => {}
                    }
                }
            }
        }
    }

    async fn run_multi_agent_dag(
        &self,
        exec_id: &str,
        handle: &Arc<Mutex<LiveExecution>>,
        cfg: &HarnessRunConfig,
        nodes: Vec<MultiAgentNodeSpec>,
        total_deadline: Instant,
        start_time: Instant,
    ) {
        let parent_cancel = { handle.lock().await.cancel.clone() };
        let semaphore = Arc::new(Semaphore::new(cfg.budget.max_parallel_agents.max(1)));
        let mut remaining: HashMap<String, MultiAgentNodeSpec> =
            nodes.into_iter().map(|n| (n.id.clone(), n)).collect();
        let mut completed: HashMap<String, String> = HashMap::new();
        let mut failed: HashMap<String, String> = HashMap::new();

        while !remaining.is_empty() {
            if parent_cancel.is_set() {
                let _ = self
                    .finalize_terminal(
                        exec_id,
                        handle,
                        ExecutionStatus::Cancelled,
                        "Cancelled by user",
                        "execution.cancelled",
                        None,
                        Some("user_cancelled".to_string()),
                        json!({}),
                    )
                    .await;
                return;
            }
            if Instant::now() >= total_deadline {
                let _ = self
                    .finalize_terminal(
                        exec_id,
                        handle,
                        ExecutionStatus::TimedOut,
                        "Timed out",
                        "execution.timed_out",
                        Some("Multi-agent execution exceeded total timeout.".to_string()),
                        Some("timeout".to_string()),
                        json!({}),
                    )
                    .await;
                return;
            }

            let ready_ids: Vec<String> = remaining
                .values()
                .filter(|node| node.depends_on.iter().all(|dep| completed.contains_key(dep)))
                .map(|node| node.id.clone())
                .collect();

            if ready_ids.is_empty() {
                let msg = if !failed.is_empty() {
                    format!(
                        "Multi-agent workflow blocked because required child task(s) failed: {}",
                        failed
                            .iter()
                            .map(|(id, e)| format!("{id}: {e}"))
                            .collect::<Vec<_>>()
                            .join("; ")
                    )
                } else {
                    "Multi-agent workflow DAG contains unresolved dependencies or a cycle.".to_string()
                };
                let _ = self
                    .finalize_terminal(
                        exec_id,
                        handle,
                        ExecutionStatus::Failed,
                        "Child task failed",
                        "execution.failed",
                        Some(msg),
                        Some("child_failure".to_string()),
                        json!({ "failed_agents": failed }),
                    )
                    .await;
                return;
            }

            let mut batch_tasks = Vec::new();
            for id in ready_ids {
                let Some(node) = remaining.remove(&id) else { continue };
                let child_cancel = InterruptSignal::new();
                {
                    let mut state = handle.lock().await;
                    state.child_cancels.push(child_cancel.clone());
                    state.record.metrics.agents_spawned = state.record.metrics.agents_spawned.saturating_add(1);
                }
                if parent_cancel.is_set() {
                    child_cancel.fire();
                }

                let mut context_parts = vec![node.instruction.clone()];
                for dep in &node.depends_on {
                    if let Some(out) = completed.get(dep) {
                        context_parts.push(format!("[Output from {dep}]\n{out}"));
                    }
                }
                let node_prompt = context_parts.join("\n\n");
                let sem = Arc::clone(&semaphore);
                let mgr = self.clone();
                let handle_clone = Arc::clone(handle);
                let cfg_clone = cfg.clone();
                let exec_id_owned = exec_id.to_string();

                let child_started = Utc::now().to_rfc3339();
                mgr.persist_agent_record(&PersistedExecutionAgent {
                    id: format!("{exec_id_owned}:{}", node.id),
                    execution_id: exec_id_owned.clone(),
                    parent_agent_id: Some(cfg.agent_id.clone()),
                    role: node.role.as_str().to_string(),
                    provider_id: node.provider.provider_id().to_string(),
                    model_id: node.model.clone(),
                    status: "RUNNING".to_string(),
                    started_at: Some(child_started.clone()),
                    completed_at: None,
                    output_text: String::new(),
                    error_message: None,
                    metrics_json: "{}".to_string(),
                });
                mgr.emit_event_for(
                    &handle_clone,
                    Some(&node.id),
                    "execution.agent.started",
                    json!({ "role": node.role.as_str(), "provider": node.provider.provider_id(), "model": node.model }),
                )
                .await;

                batch_tasks.push(tokio::spawn(async move {
                    let _permit = sem.acquire().await.ok();
                    let res = mgr
                        .run_single_agent_loop(
                            &exec_id_owned,
                            &handle_clone,
                            &cfg_clone,
                            &node.id,
                            node.role,
                            node.provider.clone(),
                            &node.model,
                            &node.allowed_tools,
                            Some(node.role.system_prompt().to_string()),
                            Vec::new(),
                            &node_prompt,
                            child_cancel,
                            total_deadline,
                            start_time,
                        )
                        .await;
                    let finished_at = Utc::now().to_rfc3339();
                    match res {
                        Ok((text, _, _)) => {
                            mgr.persist_agent_record(&PersistedExecutionAgent {
                                id: format!("{exec_id_owned}:{}", node.id),
                                execution_id: exec_id_owned.clone(),
                                parent_agent_id: Some(cfg_clone.agent_id.clone()),
                                role: node.role.as_str().to_string(),
                                provider_id: node.provider.provider_id().to_string(),
                                model_id: node.model.clone(),
                                status: "COMPLETED".to_string(),
                                started_at: Some(child_started),
                                completed_at: Some(finished_at),
                                output_text: text.clone(),
                                error_message: None,
                                metrics_json: "{}".to_string(),
                            });
                            mgr.emit_event_for(
                                &handle_clone,
                                Some(&node.id),
                                "execution.agent.completed",
                                json!({ "role": node.role.as_str(), "status": "COMPLETED" }),
                            )
                            .await;
                            (node.id, node.required, Ok(text))
                        }
                        Err(err) => {
                            let status = err.terminal_status();
                            mgr.persist_agent_record(&PersistedExecutionAgent {
                                id: format!("{exec_id_owned}:{}", node.id),
                                execution_id: exec_id_owned.clone(),
                                parent_agent_id: Some(cfg_clone.agent_id.clone()),
                                role: node.role.as_str().to_string(),
                                provider_id: node.provider.provider_id().to_string(),
                                model_id: node.model.clone(),
                                status: status.as_str().to_string(),
                                started_at: Some(child_started),
                                completed_at: Some(finished_at),
                                output_text: String::new(),
                                error_message: Some(err.message()),
                                metrics_json: "{}".to_string(),
                            });
                            mgr.emit_event_for(
                                &handle_clone,
                                Some(&node.id),
                                "execution.agent.completed",
                                json!({ "role": node.role.as_str(), "status": status.as_str(), "error": err.message() }),
                            )
                            .await;
                            (node.id, node.required, Err(err.message()))
                        }
                    }
                }));
            }

            for task in batch_tasks {
                match task.await {
                    Ok((id, required, Ok(text))) => {
                        completed.insert(id, text);
                        let _ = required;
                    }
                    Ok((id, required, Err(err))) => {
                        if required {
                            failed.insert(id.clone(), err.clone());
                            // Propagate failure immediately to parent & siblings.
                            parent_cancel.fire();
                            let children = { handle.lock().await.child_cancels.clone() };
                            for c in children {
                                c.fire();
                            }
                        } else {
                            completed.insert(id, format!("[optional agent failed: {err}]"));
                        }
                    }
                    Err(join_err) => {
                        failed.insert("join_error".to_string(), join_err.to_string());
                    }
                }
            }

            if !failed.is_empty() {
                let msg = format!(
                    "Required child agent(s) failed: {}",
                    failed
                        .iter()
                        .map(|(id, e)| format!("{id}: {e}"))
                        .collect::<Vec<_>>()
                        .join("; ")
                );
                let _ = self
                    .finalize_terminal(
                        exec_id,
                        handle,
                        ExecutionStatus::Failed,
                        "Child agent failed",
                        "execution.failed",
                        Some(msg),
                        Some("child_failure".to_string()),
                        json!({ "failed_agents": failed }),
                    )
                    .await;
                return;
            }
        }

        // Synthesize final answer only after all required agents succeeded.
        let synthesized = completed
            .into_iter()
            .map(|(id, text)| format!("### {id}\n{text}"))
            .collect::<Vec<_>>()
            .join("\n\n");
        {
            let mut state = handle.lock().await;
            state.record.output_text = synthesized;
            state.record.metrics.elapsed_ms = start_time.elapsed().as_millis() as u64;
        }
        let _ = self
            .transition(
                handle,
                ExecutionStatus::Finalizing,
                "Synthesizing final response...",
                "execution.finalizing",
                json!({}),
            )
            .await;
        let _ = self
            .finalize_terminal(
                exec_id,
                handle,
                ExecutionStatus::Completed,
                "Completed",
                "execution.completed",
                None,
                Some("stop".to_string()),
                json!({ "multi_agent": true }),
            )
            .await;
    }

    async fn drive_cli_execution(
        self: &Arc<Self>,
        exec_id: String,
        handle: Arc<Mutex<LiveExecution>>,
        cfg: HarnessRunConfig,
        alpha_bin: PathBuf,
        env_pairs: Vec<(String, String)>,
        formatted_prompt: String,
    ) {
        let start_time = Instant::now();
        let total_timeout = cfg.budget.total_timeout();
        let cancel = { handle.lock().await.cancel.clone() };

        if !self
            .transition(
                &handle,
                ExecutionStatus::Initializing,
                "Launching local alpha runtime...",
                "execution.started",
                json!({ "backend": "alpha_cli", "model_id": cfg.model_id }),
            )
            .await
        {
            return;
        }

        let mut cmd = tokio::process::Command::new(&alpha_bin);
        cmd.args(["run", "--no-update"]);
        cmd.env("PATH", crate::parity_commands::augmented_windows_path());
        let pid_lower = cfg.provider_id.trim().to_ascii_lowercase();
        if matches!(
            pid_lower.as_str(),
            "openai" | "antigravity" | "anthropic" | "claude" | "gemini" | "copilot" | "openrouter" | "cursor" | "bedrock"
        ) {
            cmd.args(["--provider", &pid_lower]);
        }
        if !cfg.model_id.trim().is_empty() && cfg.model_id != "default" {
            cmd.args(["--model", &cfg.model_id]);
        }
        cmd.env("ALPHA_MAX_ITERATIONS", cfg.budget.max_iterations.to_string());
        cmd.env("ALPHA_MAX_TOOL_CALLS", cfg.budget.max_tool_calls.to_string());
        cmd.env(
            "ALPHA_MAX_IDENTICAL_TOOL_CALLS",
            cfg.budget.max_consecutive_identical_tool_calls.to_string(),
        );
        cmd.env(
            "ALPHA_EXECUTION_TIMEOUT_SECS",
            cfg.budget.total_timeout_secs.to_string(),
        );
        cmd.env("ALPHA_RUN_AUTO_POKE_MAX_TURNS", cfg.budget.max_iterations.to_string());
        cmd.env("ALPHA_MAX_OFFLINE_WAIT_SECS", "60");
        for (k, v) in env_pairs {
            cmd.env(k, v);
        }
        if let Some(ref root) = cfg.workspace_root {
            cmd.current_dir(root);
        }
        cmd.arg(&formatted_prompt)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        #[cfg(windows)]
        {
            cmd.creation_flags(0x0800_0000);
        }

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                let _ = self
                    .finalize_terminal(
                        &exec_id,
                        &handle,
                        ExecutionStatus::Failed,
                        "Failed to launch alpha",
                        "execution.failed",
                        Some(format!("Failed to launch `alpha run`: {e}")),
                        Some("spawn_failed".to_string()),
                        json!({}),
                    )
                    .await;
                return;
            }
        };

        let pid = child.id();
        {
            let mut state = handle.lock().await;
            state.child_pid = pid;
        }
        log_event("INFO", &format!("Harness spawned alpha run ({exec_id}, pid={pid:?})"));

        if !self
            .transition(
                &handle,
                ExecutionStatus::Running,
                "Running via local alpha CLI...",
                "execution.model.requested",
                json!({ "backend": "alpha_cli", "pid": pid }),
            )
            .await
        {
            if let Some(p) = pid {
                kill_process_tree(p);
            }
            return;
        }

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let stdout_buf = Arc::new(Mutex::new(String::new()));
        let stderr_buf = Arc::new(Mutex::new(String::new()));

        let out_handle = stdout.map(|s| {
            let h = Arc::clone(&handle);
            let buf = Arc::clone(&stdout_buf);
            let sink_arc = Arc::clone(&self.sink);
            tokio::spawn(async move {
                let mut reader = BufReader::new(s).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    let clean = redact_secrets(&line);
                    {
                        let mut b = buf.lock().await;
                        if b.len() < 256 * 1024 {
                            b.push_str(&clean);
                            b.push('\n');
                        }
                    }
                    let ev_opt = {
                        let mut state = h.lock().await;
                        if state.record.output_text.len() < 256 * 1024 {
                            state.record.output_text.push_str(&clean);
                            state.record.output_text.push('\n');
                        }
                        if state.last_delta_emit.elapsed() >= Duration::from_millis(80) {
                            state.last_delta_emit = Instant::now();
                            let seq = state.next_seq;
                            state.next_seq += 1;
                            Some(ExecutionEvent::new(
                                &state.record.id,
                                &state.record.session_id,
                                state.record.agent_id.as_deref(),
                                "execution.model.streaming",
                                seq,
                                state.record.status,
                                json!({ "delta": format!("{clean}\n") }),
                            ))
                        } else {
                            None
                        }
                    };
                    if let Some(ev) = ev_opt {
                        if let Some(ref sink) = *sink_arc.lock().await {
                            sink(ev);
                        }
                    }
                }
            })
        });

        let err_handle = stderr.map(|s| {
            let buf = Arc::clone(&stderr_buf);
            tokio::spawn(async move {
                let mut reader = BufReader::new(s).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    let clean = redact_secrets(&line);
                    let mut b = buf.lock().await;
                    if b.len() < 64 * 1024 {
                        b.push_str(&clean);
                        b.push('\n');
                    }
                }
            })
        });

        let sleep = tokio::time::sleep(total_timeout);
        tokio::pin!(sleep);

        enum WaitOutcome {
            Exited(std::io::Result<std::process::ExitStatus>),
            Cancelled,
            TimedOut,
        }

        let outcome = tokio::select! {
            biased;
            _ = cancel.notified() => WaitOutcome::Cancelled,
            _ = &mut sleep => WaitOutcome::TimedOut,
            res = child.wait() => WaitOutcome::Exited(res),
        };

        match outcome {
            WaitOutcome::Cancelled => {
                if let Some(p) = pid {
                    kill_process_tree(p);
                }
                let _ = child.wait().await;
                let _ = self
                    .finalize_terminal(
                        &exec_id,
                        &handle,
                        ExecutionStatus::Cancelled,
                        "Cancelled by user",
                        "execution.cancelled",
                        None,
                        Some("user_cancelled".to_string()),
                        json!({}),
                    )
                    .await;
            }
            WaitOutcome::TimedOut => {
                if let Some(p) = pid {
                    kill_process_tree(p);
                }
                let _ = child.wait().await;
                let _ = self
                    .finalize_terminal(
                        &exec_id,
                        &handle,
                        ExecutionStatus::TimedOut,
                        "Timed out",
                        "execution.timed_out",
                        Some(format!("Local `alpha run` exceeded timeout of {}s and was terminated.", total_timeout.as_secs())),
                        Some("timeout".to_string()),
                        json!({}),
                    )
                    .await;
            }
            WaitOutcome::Exited(res) => {
                if let Some(h) = out_handle {
                    let _ = tokio::time::timeout(Duration::from_secs(2), h).await;
                }
                if let Some(h) = err_handle {
                    let _ = tokio::time::timeout(Duration::from_secs(2), h).await;
                }
                let stdout_text = stdout_buf.lock().await.trim().to_string();
                let stderr_text = stderr_buf.lock().await.trim().to_string();
                {
                    let mut state = handle.lock().await;
                    state.record.output_text = stdout_text.clone();
                    state.record.metrics.elapsed_ms = start_time.elapsed().as_millis() as u64;
                }
                match res {
                    Ok(st) if st.success() => {
                        let _ = self
                            .transition(
                                &handle,
                                ExecutionStatus::Finalizing,
                                "Preparing final response...",
                                "execution.finalizing",
                                json!({}),
                            )
                            .await;
                        let _ = self
                            .finalize_terminal(
                                &exec_id,
                                &handle,
                                ExecutionStatus::Completed,
                                "Completed",
                                "execution.completed",
                                None,
                                Some("stop".to_string()),
                                json!({ "exit_code": st.code() }),
                            )
                            .await;
                    }
                    Ok(st) => {
                        let err_msg = if !stderr_text.is_empty() {
                            stderr_text
                        } else if !stdout_text.is_empty() {
                            stdout_text
                        } else {
                            format!("`alpha run` exited with status {st}.")
                        };
                        let _ = self
                            .finalize_terminal(
                                &exec_id,
                                &handle,
                                ExecutionStatus::Failed,
                                "Failed",
                                "execution.failed",
                                Some(err_msg),
                                Some(format!("exit_{}", st.code().unwrap_or(-1))),
                                json!({ "exit_code": st.code() }),
                            )
                            .await;
                    }
                    Err(e) => {
                        let _ = self
                            .finalize_terminal(
                                &exec_id,
                                &handle,
                                ExecutionStatus::Failed,
                                "Process error",
                                "execution.failed",
                                Some(format!("Process wait error: {e}")),
                                Some("process_error".to_string()),
                                json!({}),
                            )
                            .await;
                    }
                }
            }
        }
    }

    fn persist_agent_record(&self, agent: &PersistedExecutionAgent) {
        if let Some(ref mem) = self.memory {
            let _ = mem.upsert_execution_agent(agent);
        }
    }

    pub async fn get_execution_record(&self, execution_id: &str) -> Option<ExecutionRecord> {
        if let Some(handle) = self.live.lock().await.get(execution_id).cloned() {
            return Some(handle.lock().await.record.clone());
        }
        let mem = self.memory.as_ref()?;
        let row = mem.get_execution_run(execution_id).ok()??;
        Some(persisted_to_record(row))
    }

    pub async fn list_executions(
        &self,
        session_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ExecutionRecord>, String> {
        let mut by_id: HashMap<String, ExecutionRecord> = HashMap::new();
        if let Some(ref mem) = self.memory {
            for row in mem
                .list_execution_runs(session_id, limit)
                .map_err(|e| format!("Failed listing executions: {e}"))?
            {
                let rec = persisted_to_record(row);
                by_id.insert(rec.id.clone(), rec);
            }
        }
        // Overlay authoritative live state so active transitions are always fresh.
        let handles: Vec<Arc<Mutex<LiveExecution>>> = self.live.lock().await.values().cloned().collect();
        for h in handles {
            let state = h.lock().await;
            if session_id.is_none_or(|sid| sid == state.record.session_id) {
                by_id.insert(state.record.id.clone(), state.record.clone());
            }
        }
        let mut list: Vec<ExecutionRecord> = by_id.into_values().collect();
        list.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        list.truncate(limit.clamp(1, 500));
        Ok(list)
    }

    pub async fn get_execution_detail(&self, execution_id: &str) -> Result<ExecutionDetail, String> {
        let execution = self
            .get_execution_record(execution_id)
            .await
            .ok_or_else(|| format!("Execution '{execution_id}' not found."))?;
        let mut events = Vec::new();
        let mut agents = Vec::new();
        if let Some(ref mem) = self.memory {
            if let Ok(rows) = mem.list_execution_events(execution_id, 500) {
                events = rows
                    .into_iter()
                    .map(|e| ExecutionEvent {
                        execution_id: e.execution_id,
                        session_id: e.session_id,
                        agent_id: e.agent_id,
                        event_type: e.event_type,
                        sequence_number: e.sequence_number,
                        timestamp: e.timestamp,
                        status: execution.status,
                        payload: serde_json::from_str(&e.payload_json).unwrap_or(json!({})),
                    })
                    .collect();
            }
            if let Ok(rows) = mem.list_execution_agents(execution_id) {
                agents = rows
                    .into_iter()
                    .map(|a| ExecutionAgentRecord {
                        id: a.id,
                        execution_id: a.execution_id,
                        parent_agent_id: a.parent_agent_id,
                        role: a.role,
                        provider_id: a.provider_id,
                        model_id: a.model_id,
                        status: ExecutionStatus::parse(&a.status),
                        started_at: a.started_at,
                        completed_at: a.completed_at,
                        output_text: a.output_text,
                        error_message: a.error_message,
                        metrics: serde_json::from_str(&a.metrics_json).unwrap_or_default(),
                    })
                    .collect();
            }
        }
        Ok(ExecutionDetail {
            execution,
            events,
            agents,
        })
    }

    pub fn list_sessions(&self, limit: usize) -> Result<Vec<ExecutionSessionSummary>, String> {
        let Some(ref mem) = self.memory else {
            return Ok(Vec::new());
        };
        mem.list_execution_sessions(limit)
            .map_err(|e| format!("Failed listing sessions: {e}"))
    }
}

/// Build multi-agent DAG nodes strictly from configured profiles + resolved providers.
#[allow(dead_code)]
pub fn build_default_multi_agent_nodes(
    prompt: &str,
    profiles: &[AgentRoleProfile],
    registry: &[ProviderRegistryEntry],
    legacy_secrets: &std::path::Path,
) -> Result<Vec<MultiAgentNodeSpec>, String> {
    let roles = [
        ("planner", ExecutionRole::Planner, vec![]),
        ("coder", ExecutionRole::Coder, vec!["planner".to_string()]),
        ("reviewer", ExecutionRole::Reviewer, vec!["coder".to_string()]),
    ];
    let mut nodes = Vec::new();
    for (id, role, deps) in roles {
        let profile = profiles
            .iter()
            .find(|p| p.role == role.as_str() || p.id == id);
        let provider_id = profile.map(|p| p.provider.as_str()).unwrap_or("ollama");
        let entry = registry
            .iter()
            .find(|r| r.id == provider_id)
            .or_else(|| registry.iter().find(|r| r.configured))
            .or_else(|| registry.first())
            .ok_or_else(|| "No providers available for multi-agent execution.".to_string())?;
        let key_env = profile
            .and_then(|p| p.api_key_ref.as_deref())
            .unwrap_or(&entry.env_var);
        let api_key = if entry.local {
            None
        } else {
            crate::secret_store::resolve_secret_by_env_name(key_env, legacy_secrets)
        };
        let adapter = build_http_adapter(entry, api_key).map_err(|e| e.message())?;
        let model = profile
            .map(|p| p.model.clone())
            .filter(|m| !m.trim().is_empty())
            .unwrap_or_else(|| entry.default_model.clone());
        let allowed_tools = profile
            .map(|p| p.tool_permissions.clone())
            .unwrap_or_default();
        let instruction = match role {
            ExecutionRole::Planner => format!("Create a concise execution plan for:\n{prompt}"),
            ExecutionRole::Coder => format!("Execute or propose concrete implementation steps for:\n{prompt}"),
            ExecutionRole::Reviewer => format!("Review the output for bugs, edge cases, security risks, and produce the final verified summary for:\n{prompt}"),
            _ => prompt.to_string(),
        };
        nodes.push(MultiAgentNodeSpec {
            id: id.to_string(),
            role,
            provider: adapter,
            model,
            instruction,
            depends_on: deps,
            required: true,
            allowed_tools,
        });
    }
    Ok(nodes)
}

fn record_to_persisted(r: &ExecutionRecord) -> PersistedExecutionRun {
    PersistedExecutionRun {
        id: r.id.clone(),
        session_id: r.session_id.clone(),
        parent_execution_id: r.parent_execution_id.clone(),
        project_id: r.project_id.clone(),
        agent_id: r.agent_id.clone(),
        agent_role: r.agent_role.clone(),
        provider_id: r.provider_id.clone(),
        model_id: r.model_id.clone(),
        mode: r.mode.clone(),
        prompt: r.prompt.clone(),
        status: r.status.as_str().to_string(),
        created_at: r.created_at.clone(),
        started_at: r.started_at.clone(),
        completed_at: r.completed_at.clone(),
        updated_at: r.updated_at.clone(),
        output_text: r.output_text.clone(),
        error_message: r.error_message.clone(),
        stop_reason: r.stop_reason.clone(),
        budget_json: serde_json::to_string(&r.budget).unwrap_or_else(|_| "{}".to_string()),
        metrics_json: serde_json::to_string(&r.metrics).unwrap_or_else(|_| "{}".to_string()),
        metadata_json: "{}".to_string(),
    }
}

fn persisted_to_record(p: PersistedExecutionRun) -> ExecutionRecord {
    let status = ExecutionStatus::parse(&p.status);
    let stage_label = match status {
        ExecutionStatus::Completed => "Completed".to_string(),
        ExecutionStatus::Cancelled => "Cancelled by user".to_string(),
        ExecutionStatus::TimedOut => "Timed out".to_string(),
        ExecutionStatus::BudgetExceeded => "Stopped at execution limit".to_string(),
        ExecutionStatus::Failed => "Failed".to_string(),
        ExecutionStatus::Finalizing => "Preparing final response...".to_string(),
        ExecutionStatus::WaitingForTool => "Waiting for tool...".to_string(),
        ExecutionStatus::ToolCalling => "Running tool...".to_string(),
        ExecutionStatus::Thinking => "Thinking...".to_string(),
        ExecutionStatus::Running => "Running...".to_string(),
        ExecutionStatus::Initializing => "Initializing...".to_string(),
        ExecutionStatus::Queued => "Queued...".to_string(),
        ExecutionStatus::Created => "Created".to_string(),
    };
    let mut warnings = Vec::new();
    if p.stop_reason.as_deref() == Some("length") {
        warnings.push("Output reached the model token limit (finish_reason=length). Use Continue to request the rest.".to_string());
    }
    ExecutionRecord {
        id: p.id,
        session_id: p.session_id,
        parent_execution_id: p.parent_execution_id,
        project_id: p.project_id,
        agent_id: p.agent_id,
        agent_role: p.agent_role,
        provider_id: p.provider_id,
        model_id: p.model_id,
        mode: p.mode,
        prompt: p.prompt,
        status,
        stage_label,
        created_at: p.created_at,
        started_at: p.started_at,
        completed_at: p.completed_at,
        updated_at: p.updated_at,
        output_text: p.output_text,
        error_message: p.error_message,
        stop_reason: p.stop_reason,
        budget: serde_json::from_str(&p.budget_json).unwrap_or_default(),
        metrics: serde_json::from_str(&p.metrics_json).unwrap_or_default(),
        warnings,
        deduplicated: false,
    }
}

#[allow(dead_code)]
fn _assert_send_sync() {
    fn require<T: Send + Sync>() {}
    require::<ExecutionManager>();
    let _ = HashSet::<String>::new();
}
