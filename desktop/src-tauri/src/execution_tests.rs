//! Deterministic integration tests covering ALL 20 mandatory lifecycle scenarios
//! for the ALPHA CODE Production-Grade Agent Harness.
//!
//! Uses in-memory SQLite (`AlphaMemoryEngine::open_in_memory()`) and scripted
//! mock `ProviderAdapter` / `ToolExecutor` implementations (plus real loopback
//! HTTP/SSE servers for transport fidelity). Never touches real user `~/.alpha`.

use crate::execution_harness::{ExecutionManager, HarnessRunConfig, MultiAgentNodeSpec};
use crate::execution_tools::{ToolExecContext, ToolExecutionOutput, ToolExecutor};
use crate::execution_types::*;
use crate::provider_adapter::{
    AdapterCapabilities, BoxFuture, DeltaSink, ModelRequest, ModelResponse, OpenAiCompatibleAdapter,
    ProviderAdapter, TokenUsageDelta, ToolCallRequest, ToolSpec,
};
use alpha_agent_runtime::InterruptSignal;
use alpha_memory::AlphaMemoryEngine;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

type ScriptStep = Box<
    dyn Fn(&ModelRequest, &InterruptSignal, &DeltaSink) -> BoxFuture<'static, Result<ModelResponse, HarnessError>>
        + Send
        + Sync,
>;

struct ScriptedProvider {
    id: String,
    #[allow(dead_code)]
    model: String,
    steps: StdMutex<VecDeque<ScriptStep>>,
    calls: AtomicUsize,
}

impl ScriptedProvider {
    fn new(id: &str, model: &str, steps: Vec<ScriptStep>) -> Arc<Self> {
        Arc::new(Self {
            id: id.to_string(),
            model: model.to_string(),
            steps: StdMutex::new(steps.into()),
            calls: AtomicUsize::new(0),
        })
    }

    fn call_count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl ProviderAdapter for ScriptedProvider {
    fn provider_id(&self) -> &str {
        &self.id
    }
    fn default_model(&self) -> &str {
        &self.model
    }
    fn capabilities(&self) -> AdapterCapabilities {
        AdapterCapabilities {
            streaming: true,
            tool_calling: true,
            vision: false,
            structured_output: true,
            context_window: 32_768,
            output_limit: 4_096,
        }
    }
    fn execute_turn<'a>(
        &'a self,
        request: &'a ModelRequest,
        cancel: &'a InterruptSignal,
        on_delta: DeltaSink,
    ) -> BoxFuture<'a, Result<ModelResponse, HarnessError>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let step = self
            .steps
            .lock()
            .unwrap()
            .pop_front()
            .expect("scripted provider ran out of steps — unbounded loop detected!");
        step(request, cancel, &on_delta)
    }
}

struct MockToolExecutor {
    specs: Vec<ToolSpec>,
    log: Arc<StdMutex<Vec<(String, Value)>>>,
    delay: Duration,
}

impl MockToolExecutor {
    fn new(delay: Duration) -> (Arc<Self>, Arc<StdMutex<Vec<(String, Value)>>>) {
        let log = Arc::new(StdMutex::new(Vec::new()));
        let specs = vec![
            ToolSpec {
                name: "read_file".to_string(),
                description: "mock read".to_string(),
                parameters_schema: json!({"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}),
            },
            ToolSpec {
                name: "run_check".to_string(),
                description: "mock check".to_string(),
                parameters_schema: json!({"type":"object","properties":{"cmd":{"type":"string"}},"required":["cmd"]}),
            },
        ];
        (
            Arc::new(Self {
                specs,
                log: Arc::clone(&log),
                delay,
            }),
            log,
        )
    }
}

impl ToolExecutor for MockToolExecutor {
    fn specs(&self) -> Vec<ToolSpec> {
        self.specs.clone()
    }
    fn execute<'a>(
        &'a self,
        name: &'a str,
        arguments: &'a Value,
        ctx: &'a ToolExecContext,
        cancel: &'a InterruptSignal,
    ) -> BoxFuture<'a, Result<ToolExecutionOutput, HarnessError>> {
        let name_s = name.to_string();
        let args = arguments.clone();
        let log = Arc::clone(&self.log);
        let delay = self.delay;
        let timeout = ctx.timeout;
        Box::pin(async move {
            log.lock().unwrap().push((name_s.clone(), args.clone()));
            let work_delay = tokio::time::sleep(delay);
            let to = tokio::time::sleep(timeout);
            tokio::pin!(work_delay);
            tokio::pin!(to);
            tokio::select! {
                biased;
                _ = cancel.notified() => Err(HarnessError::Cancelled),
                _ = &mut to => Err(HarnessError::Timeout {
                    message: format!("Tool '{name_s}' timed out after {}ms", timeout.as_millis()),
                }),
                _ = &mut work_delay => Ok(ToolExecutionOutput {
                    tool_name: name_s.clone(),
                    output: format!("result_for_{name_s}:{args}"),
                    stdout: "ok".to_string(),
                    stderr: String::new(),
                    is_error: false,
                    duration_ms: delay.as_millis() as u64,
                }),
            }
        })
    }
}

fn step_ok(text: &'static str, finish: FinishReason) -> ScriptStep {
    Box::new(move |_, _, on_delta| {
        let on_d = Arc::clone(on_delta);
        let f = finish.clone();
        Box::pin(async move {
            if !text.is_empty() {
                on_d(text.to_string());
            }
            Ok(ModelResponse {
                text: text.to_string(),
                tool_calls: Vec::new(),
                finish_reason: f.clone(),
                usage: TokenUsageDelta {
                    input_tokens: 10,
                    output_tokens: 5,
                },
                raw_finish_reason: Some(f.label()),
            })
        })
    })
}

fn step_tool(id: &'static str, name: &'static str, args: Value, finish: FinishReason) -> ScriptStep {
    Box::new(move |_, _, _| {
        let a = args.clone();
        let f = finish.clone();
        Box::pin(async move {
            Ok(ModelResponse {
                text: String::new(),
                tool_calls: vec![ToolCallRequest {
                    id: id.to_string(),
                    name: name.to_string(),
                    arguments: a,
                }],
                finish_reason: f.clone(),
                usage: TokenUsageDelta {
                    input_tokens: 8,
                    output_tokens: 4,
                },
                raw_finish_reason: Some(f.label()),
            })
        })
    })
}

fn step_err(err: HarnessError) -> ScriptStep {
    Box::new(move |_, _, _| {
        let e = err.clone();
        Box::pin(async move { Err(e) })
    })
}

fn base_cfg(session: &str, prompt: &str) -> HarnessRunConfig {
    let mut budget = ExecutionBudget::default();
    budget.retry_base_delay_ms_override = Some(5);
    HarnessRunConfig {
        session_id: session.to_string(),
        prompt: prompt.to_string(),
        project_id: None,
        workspace_root: None,
        mode: "assist".to_string(),
        provider_id: "mock".to_string(),
        model_id: "mock-model".to_string(),
        agent_id: "root".to_string(),
        agent_role: ExecutionRole::Executor,
        allowed_tools: Vec::new(),
        system_prompt: None,
        temperature: Some(0.0),
        max_output_tokens: Some(1024),
        budget,
        parent_execution_id: None,
        multi_agent_nodes: None,
        prior_messages: Vec::new(),
        client_request_id: None,
    }
}

async fn make_harness(tool_delay: Duration) -> (Arc<ExecutionManager>, Arc<AlphaMemoryEngine>, Arc<StdMutex<Vec<(String, Value)>>>, Arc<StdMutex<Vec<ExecutionEvent>>>) {
    let mem = Arc::new(AlphaMemoryEngine::open_in_memory().unwrap());
    let (tools, tool_log) = MockToolExecutor::new(tool_delay);
    let mgr = Arc::new(ExecutionManager::with_memory_and_tools(Arc::clone(&mem), tools));
    let events = Arc::new(StdMutex::new(Vec::new()));
    let ev_clone = Arc::clone(&events);
    mgr.set_event_sink(Arc::new(move |ev| {
        ev_clone.lock().unwrap().push(ev);
    }))
    .await;
    (mgr, mem, tool_log, events)
}

fn assert_single_terminal(events: &[ExecutionEvent], exec_id: &str) {
    let terminals: Vec<&ExecutionEvent> = events
        .iter()
        .filter(|e| e.execution_id == exec_id && e.status.is_terminal() && matches!(e.event_type.as_str(), "execution.completed" | "execution.failed" | "execution.cancelled" | "execution.timed_out"))
        .collect();
    assert_eq!(terminals.len(), 1, "expected exactly 1 terminal event for {exec_id}, got {}: {terminals:?}", terminals.len());
}

// TEST 1: Simple question returns a final response and stops.
#[tokio::test]
async fn test_01_simple_question_completes_and_stops() {
    let (mgr, _, _, events) = make_harness(Duration::from_millis(1)).await;
    let provider = ScriptedProvider::new("mock", "mock-1", vec![step_ok("42", FinishReason::Stop)]);
    let rec = mgr.run_to_completion_with_adapter(base_cfg("s1", "What is 6*7?"), provider.clone()).await.unwrap();
    assert_eq!(rec.status, ExecutionStatus::Completed);
    assert_eq!(rec.output_text, "42");
    assert_eq!(provider.call_count(), 1);
    assert_eq!(mgr.active_count().await, 0);
    assert_single_terminal(&events.lock().unwrap(), &rec.id);
}

// TEST 2: Coding task invokes a tool, receives its result and completes.
#[tokio::test]
async fn test_02_single_tool_call_and_complete() {
    let (mgr, _, tool_log, events) = make_harness(Duration::from_millis(2)).await;
    let provider = ScriptedProvider::new(
        "mock",
        "mock-1",
        vec![
            step_tool("c1", "read_file", json!({"path":"src/main.rs"}), FinishReason::ToolCalls),
            step_ok("Fixed main.rs.", FinishReason::Stop),
        ],
    );
    let rec = mgr.run_to_completion_with_adapter(base_cfg("s2", "Fix main.rs"), provider.clone()).await.unwrap();
    assert_eq!(rec.status, ExecutionStatus::Completed);
    assert_eq!(rec.output_text, "Fixed main.rs.");
    assert_eq!(tool_log.lock().unwrap().len(), 1);
    assert_eq!(rec.metrics.tool_calls, 1);
    assert_single_terminal(&events.lock().unwrap(), &rec.id);
}

// TEST 3: Multiple tool calls execute sequentially.
#[tokio::test]
async fn test_03_multiple_sequential_tool_calls() {
    let (mgr, _, tool_log, events) = make_harness(Duration::from_millis(1)).await;
    let provider = ScriptedProvider::new(
        "mock",
        "mock-1",
        vec![
            step_tool("c1", "read_file", json!({"path":"a.rs"}), FinishReason::ToolCalls),
            step_tool("c2", "read_file", json!({"path":"b.rs"}), FinishReason::ToolCalls),
            step_tool("c3", "run_check", json!({"cmd":"test"}), FinishReason::ToolCalls),
            step_ok("All sequential steps finished.", FinishReason::Stop),
        ],
    );
    let rec = mgr.run_to_completion_with_adapter(base_cfg("s3", "Inspect a, b, and test"), provider).await.unwrap();
    assert_eq!(rec.status, ExecutionStatus::Completed);
    let names: Vec<String> = tool_log.lock().unwrap().iter().map(|(n, _)| n.clone()).collect();
    assert_eq!(names, vec!["read_file", "read_file", "run_check"]);
    assert_single_terminal(&events.lock().unwrap(), &rec.id);
}

// TEST 4: Multi-agent task completes and synthesizes results.
#[tokio::test]
async fn test_04_multi_agent_dag_synthesis() {
    let (mgr, mem, _, events) = make_harness(Duration::from_millis(1)).await;
    let p_plan = ScriptedProvider::new("prov-a", "model-a", vec![step_ok("PLAN_OK", FinishReason::Stop)]);
    let p_code = ScriptedProvider::new("prov-b", "model-b", vec![step_ok("CODE_OK", FinishReason::Stop)]);
    let p_rev = ScriptedProvider::new("prov-c", "model-c", vec![step_ok("REVIEW_OK", FinishReason::Stop)]);
    let mut cfg = base_cfg("s4", "Build feature");
    cfg.multi_agent_nodes = Some(vec![
        MultiAgentNodeSpec {
            id: "planner".into(),
            role: ExecutionRole::Planner,
            provider: p_plan.clone(),
            model: "model-a".into(),
            instruction: "Plan".into(),
            depends_on: vec![],
            required: true,
            allowed_tools: vec![],
        },
        MultiAgentNodeSpec {
            id: "coder".into(),
            role: ExecutionRole::Coder,
            provider: p_code,
            model: "model-b".into(),
            instruction: "Code".into(),
            depends_on: vec!["planner".into()],
            required: true,
            allowed_tools: vec![],
        },
        MultiAgentNodeSpec {
            id: "reviewer".into(),
            role: ExecutionRole::Reviewer,
            provider: p_rev,
            model: "model-c".into(),
            instruction: "Review".into(),
            depends_on: vec!["coder".into()],
            required: true,
            allowed_tools: vec![],
        },
    ]);
    let rec = mgr.run_to_completion_with_adapter(cfg, p_plan).await.unwrap();
    assert_eq!(rec.status, ExecutionStatus::Completed);
    assert!(rec.output_text.contains("PLAN_OK"));
    assert!(rec.output_text.contains("CODE_OK"));
    assert!(rec.output_text.contains("REVIEW_OK"));
    assert_eq!(mem.list_execution_agents(&rec.id).unwrap().len(), 3);
    assert_single_terminal(&events.lock().unwrap(), &rec.id);
}

// TEST 5: Model returns finish_reason=stop.
#[tokio::test]
async fn test_05_finish_reason_stop() {
    let (mgr, _, _, _) = make_harness(Duration::from_millis(1)).await;
    let p = ScriptedProvider::new("mock", "m", vec![step_ok("Done", FinishReason::Stop)]);
    let rec = mgr.run_to_completion_with_adapter(base_cfg("s5", "Hi"), p).await.unwrap();
    assert_eq!(rec.status, ExecutionStatus::Completed);
    assert_eq!(rec.stop_reason.as_deref(), Some("stop"));
}

// TEST 6: Model returns finish_reason=tool_calls.
#[tokio::test]
async fn test_06_finish_reason_tool_calls() {
    let (mgr, _, tool_log, _) = make_harness(Duration::from_millis(1)).await;
    let p = ScriptedProvider::new(
        "mock",
        "m",
        vec![
            step_tool("tc1", "read_file", json!({"path":"x"}), FinishReason::ToolCalls),
            step_ok("Read x.", FinishReason::Stop),
        ],
    );
    let rec = mgr.run_to_completion_with_adapter(base_cfg("s6", "Read x"), p).await.unwrap();
    assert_eq!(rec.status, ExecutionStatus::Completed);
    assert_eq!(tool_log.lock().unwrap().len(), 1);
}

// TEST 7: Model returns finish_reason=length.
#[tokio::test]
async fn test_07_finish_reason_length_preserves_output_with_warning() {
    let (mgr, _, _, _) = make_harness(Duration::from_millis(1)).await;
    let p = ScriptedProvider::new("mock", "m", vec![step_ok("partial output", FinishReason::Length)]);
    let rec = mgr.run_to_completion_with_adapter(base_cfg("s7", "Long task"), p).await.unwrap();
    assert_eq!(rec.status, ExecutionStatus::Completed);
    assert_eq!(rec.stop_reason.as_deref(), Some("length"));
    assert_eq!(rec.output_text, "partial output");
    assert!(!rec.warnings.is_empty());
}

// TEST 8: User presses Stop during streaming.
#[tokio::test]
async fn test_08_stop_during_streaming() {
    let (mgr, _, _, events) = make_harness(Duration::from_millis(1)).await;
    let p = ScriptedProvider::new(
        "mock",
        "m",
        vec![Box::new(|_, cancel, on_delta| {
            let c = cancel.clone();
            let d = Arc::clone(on_delta);
            Box::pin(async move {
                d("first chunk ".to_string());
                tokio::select! {
                    _ = c.notified() => Err(HarnessError::Cancelled),
                    _ = tokio::time::sleep(Duration::from_secs(10)) => Ok(ModelResponse {
                        text: "never".into(),
                        tool_calls: vec![],
                        finish_reason: FinishReason::Stop,
                        usage: TokenUsageDelta::default(),
                        raw_finish_reason: Some("stop".into()),
                    }),
                }
            })
        })],
    );
    let rec = mgr.start_with_adapter(base_cfg("s8", "Stream forever"), p).await.unwrap();
    tokio::time::sleep(Duration::from_millis(40)).await;
    let cancelled = mgr.cancel_execution(&rec.id).await.unwrap();
    assert_eq!(cancelled.status, ExecutionStatus::Cancelled);
    assert_eq!(mgr.active_count().await, 0);
    assert_single_terminal(&events.lock().unwrap(), &rec.id);
}

// TEST 9: User presses Stop during tool execution.
#[tokio::test]
async fn test_09_stop_during_tool_execution() {
    let (mgr, _, _, events) = make_harness(Duration::from_secs(10)).await;
    let p = ScriptedProvider::new(
        "mock",
        "m",
        vec![step_tool("c1", "run_check", json!({"cmd":"sleep"}), FinishReason::ToolCalls)],
    );
    let rec = mgr.start_with_adapter(base_cfg("s9", "Run slow tool"), p).await.unwrap();
    tokio::time::sleep(Duration::from_millis(60)).await;
    let cancelled = mgr.cancel_execution(&rec.id).await.unwrap();
    assert_eq!(cancelled.status, ExecutionStatus::Cancelled);
    assert_eq!(mgr.active_count().await, 0);
    assert_single_terminal(&events.lock().unwrap(), &rec.id);
}

// TEST 10: Tool exceeds timeout.
#[tokio::test]
async fn test_10_tool_exceeds_timeout() {
    let (mgr, _, _, events) = make_harness(Duration::from_secs(5)).await;
    let p = ScriptedProvider::new(
        "mock",
        "m",
        vec![step_tool("c1", "run_check", json!({"cmd":"hang"}), FinishReason::ToolCalls)],
    );
    let mut cfg = base_cfg("s10", "Hang tool");
    cfg.budget.tool_timeout_ms_override = Some(40);
    let rec = mgr.run_to_completion_with_adapter(cfg, p).await.unwrap();
    assert_eq!(rec.status, ExecutionStatus::TimedOut);
    assert!(rec.error_message.unwrap_or_default().contains("timed out"));
    assert_single_terminal(&events.lock().unwrap(), &rec.id);
}

// TEST 11: Provider returns 429 (retries within budget and completes or fails cleanly).
#[tokio::test]
async fn test_11_provider_returns_429() {
    let (mgr, _, _, events) = make_harness(Duration::from_millis(1)).await;
    let p = ScriptedProvider::new(
        "mock",
        "m",
        vec![
            step_err(HarnessError::RateLimited { message: "429".into(), retry_after_ms: Some(10) }),
            step_ok("recovered after 429", FinishReason::Stop),
        ],
    );
    let rec = mgr.run_to_completion_with_adapter(base_cfg("s11", "Rate limit test"), p.clone()).await.unwrap();
    assert_eq!(rec.status, ExecutionStatus::Completed);
    assert_eq!(rec.metrics.retries, 1);
    assert_eq!(p.call_count(), 2);
    assert_single_terminal(&events.lock().unwrap(), &rec.id);
}

// TEST 12: Provider returns 500 (bounded retries then FAILED).
#[tokio::test]
async fn test_12_provider_returns_500_bounded_retries() {
    let (mgr, _, _, events) = make_harness(Duration::from_millis(1)).await;
    let p = ScriptedProvider::new(
        "mock",
        "m",
        vec![
            step_err(HarnessError::TransientHttp { status: 500, message: "HTTP 500".into() }),
            step_err(HarnessError::TransientHttp { status: 500, message: "HTTP 500".into() }),
            step_err(HarnessError::TransientHttp { status: 500, message: "HTTP 500".into() }),
        ],
    );
    let mut cfg = base_cfg("s12", "Server error");
    cfg.budget.max_retries = 2;
    let rec = mgr.run_to_completion_with_adapter(cfg, p.clone()).await.unwrap();
    assert_eq!(rec.status, ExecutionStatus::Failed);
    assert_eq!(rec.metrics.retries, 2);
    assert_eq!(p.call_count(), 3);
    assert_single_terminal(&events.lock().unwrap(), &rec.id);
}

// TEST 13: Provider connection drops mid-stream (real loopback HTTP SSE server!).
#[tokio::test]
async fn test_13_provider_mid_stream_drop() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        if let Ok((mut sock, _)) = listener.accept().await {
            let mut req_buf = [0u8; 2048];
            let _ = sock.read(&mut req_buf).await;
            let body = "data: {\"choices\":[{\"delta\":{\"content\":\"half \"}}]}\n\n";
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            let _ = sock.shutdown().await;
        }
    });

    let adapter = Arc::new(OpenAiCompatibleAdapter {
        client: reqwest::Client::new(),
        provider_id: "local-test".into(),
        provider_name: "Local Test".into(),
        protocol: "openai_compatible".into(),
        base_url: format!("http://{addr}"),
        default_model: "test".into(),
        api_key: None,
        capabilities: AdapterCapabilities {
            streaming: true,
            tool_calling: false,
            vision: false,
            structured_output: false,
            context_window: 8192,
            output_limit: 1024,
        },
        is_openrouter: false,
    });
    let (mgr, _, _, events) = make_harness(Duration::from_millis(1)).await;
    let mut cfg = base_cfg("s13", "Drop test");
    cfg.budget.max_retries = 0;
    let rec = mgr.run_to_completion_with_adapter(cfg, adapter).await.unwrap();
    assert_eq!(rec.status, ExecutionStatus::Failed);
    assert!(rec.error_message.unwrap_or_default().contains("closed unexpectedly"));
    assert_single_terminal(&events.lock().unwrap(), &rec.id);
}

// TEST 14: Repeated identical tool calls trigger loop protection.
#[tokio::test]
async fn test_14_identical_tool_call_loop_protection() {
    let (mgr, _, _, events) = make_harness(Duration::from_millis(1)).await;
    let p = ScriptedProvider::new(
        "mock",
        "m",
        vec![
            step_tool("c1", "read_file", json!({"path":"same.rs"}), FinishReason::ToolCalls),
            step_tool("c2", "read_file", json!({"path":"same.rs"}), FinishReason::ToolCalls),
            step_tool("c3", "read_file", json!({"path":"same.rs"}), FinishReason::ToolCalls),
        ],
    );
    let rec = mgr.run_to_completion_with_adapter(base_cfg("s14", "Loop test"), p).await.unwrap();
    assert_eq!(rec.status, ExecutionStatus::BudgetExceeded);
    assert!(rec.error_message.unwrap_or_default().contains("Loop protection"));
    assert_single_terminal(&events.lock().unwrap(), &rec.id);
}

// TEST 15: Execution exceeds maximum iterations.
#[tokio::test]
async fn test_15_exceeds_max_iterations() {
    let (mgr, _, _, events) = make_harness(Duration::from_millis(1)).await;
    let p = ScriptedProvider::new(
        "mock",
        "m",
        vec![
            step_tool("c1", "read_file", json!({"path":"f1.rs"}), FinishReason::ToolCalls),
            step_tool("c2", "read_file", json!({"path":"f2.rs"}), FinishReason::ToolCalls),
            step_tool("c3", "read_file", json!({"path":"f3.rs"}), FinishReason::ToolCalls),
        ],
    );
    let mut cfg = base_cfg("s15", "Max iter");
    cfg.budget.max_iterations = 2;
    let rec = mgr.run_to_completion_with_adapter(cfg, p).await.unwrap();
    assert_eq!(rec.status, ExecutionStatus::BudgetExceeded);
    assert!(rec.error_message.unwrap_or_default().contains("maximum agent iterations"));
    assert_single_terminal(&events.lock().unwrap(), &rec.id);
}

// TEST 16: Application closes during execution (shutdown + startup stale reconciliation).
#[tokio::test]
async fn test_16_app_close_shutdown_and_startup_reconcile() {
    let (mgr, mem, _, _) = make_harness(Duration::from_millis(1)).await;
    let p = ScriptedProvider::new(
        "mock",
        "m",
        vec![Box::new(|_, cancel, _| {
            let c = cancel.clone();
            Box::pin(async move {
                c.notified().await;
                Err(HarnessError::Cancelled)
            })
        })],
    );
    let rec = mgr.start_with_adapter(base_cfg("s16", "Open when closing"), p).await.unwrap();
    tokio::time::sleep(Duration::from_millis(20)).await;
    mgr.shutdown_all().await;
    assert_eq!(mgr.active_count().await, 0);
    let after = mgr.get_execution_record(&rec.id).await.unwrap();
    assert_eq!(after.status, ExecutionStatus::Cancelled);

    // Also simulate ungraceful crash by inserting a stale RUNNING row and reconciling on startup.
    let now = chrono::Utc::now().to_rfc3339();
    mem.insert_execution_run(&alpha_memory::PersistedExecutionRun {
        id: "exec-crash".into(),
        session_id: "s16-crash".into(),
        parent_execution_id: None,
        project_id: None,
        agent_id: None,
        agent_role: None,
        provider_id: None,
        model_id: None,
        mode: "assist".into(),
        prompt: "crashed".into(),
        status: "RUNNING".into(),
        created_at: now.clone(),
        started_at: Some(now.clone()),
        completed_at: None,
        updated_at: now,
        output_text: "preserved".into(),
        error_message: None,
        stop_reason: None,
        budget_json: "{}".into(),
        metrics_json: "{}".into(),
        metadata_json: "{}".into(),
    })
    .unwrap();
    let recovered = mgr.reconcile_stale_on_startup().unwrap();
    assert_eq!(recovered, vec!["exec-crash".to_string()]);
    let crashed = mgr.get_execution_record("exec-crash").await.unwrap();
    assert_eq!(crashed.status, ExecutionStatus::Failed);
    assert_eq!(crashed.output_text, "preserved");
}

// TEST 17: Two conversations execute independently.
#[tokio::test]
async fn test_17_two_independent_conversations() {
    let (mgr, _, _, _) = make_harness(Duration::from_millis(1)).await;
    let p1 = ScriptedProvider::new("mock", "m1", vec![step_ok("ANS_A", FinishReason::Stop)]);
    let p2 = ScriptedProvider::new("mock", "m2", vec![step_ok("ANS_B", FinishReason::Stop)]);
    let (r1, r2) = tokio::join!(
        mgr.run_to_completion_with_adapter(base_cfg("conv-a", "Question A"), p1),
        mgr.run_to_completion_with_adapter(base_cfg("conv-b", "Question B"), p2),
    );
    let (r1, r2) = (r1.unwrap(), r2.unwrap());
    assert_eq!(r1.status, ExecutionStatus::Completed);
    assert_eq!(r2.status, ExecutionStatus::Completed);
    assert_ne!(r1.id, r2.id);
    assert_eq!(r1.output_text, "ANS_A");
    assert_eq!(r2.output_text, "ANS_B");
    assert_eq!(mgr.list_executions(Some("conv-a"), 10).await.unwrap().len(), 1);
    assert_eq!(mgr.list_executions(Some("conv-b"), 10).await.unwrap().len(), 1);
}

// TEST 18: Two rapid Run submissions do not create accidental duplicate executions.
#[tokio::test]
async fn test_18_rapid_duplicate_run_suppressed() {
    let (mgr, _, _, _) = make_harness(Duration::from_millis(1)).await;
    let p1 = ScriptedProvider::new("mock", "m", vec![step_ok("ONCE", FinishReason::Stop)]);
    let p2 = ScriptedProvider::new("mock", "m", vec![step_ok("DUP", FinishReason::Stop)]);
    let r1 = mgr.start_with_adapter(base_cfg("s18", "Same prompt"), p1).await.unwrap();
    let r2 = mgr.start_with_adapter(base_cfg("s18", "Same prompt"), p2).await.unwrap();
    assert_eq!(r1.id, r2.id);
    assert!(r2.deduplicated);
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(mgr.list_executions(Some("s18"), 10).await.unwrap().len(), 1);
}

// TEST 19: Agent child task fails and propagates cleanly.
#[tokio::test]
async fn test_19_child_agent_failure_propagates() {
    let (mgr, mem, _, events) = make_harness(Duration::from_millis(1)).await;
    let p_ok = ScriptedProvider::new("p1", "m1", vec![step_ok("PLAN_OK", FinishReason::Stop)]);
    let p_fail = ScriptedProvider::new(
        "p2",
        "m2",
        vec![step_err(HarnessError::AuthFailed { message: "bad key".into() })],
    );
    let mut cfg = base_cfg("s19", "Child fail");
    cfg.multi_agent_nodes = Some(vec![
        MultiAgentNodeSpec {
            id: "planner".into(),
            role: ExecutionRole::Planner,
            provider: p_ok.clone(),
            model: "m1".into(),
            instruction: "plan".into(),
            depends_on: vec![],
            required: true,
            allowed_tools: vec![],
        },
        MultiAgentNodeSpec {
            id: "coder".into(),
            role: ExecutionRole::Coder,
            provider: p_fail,
            model: "m2".into(),
            instruction: "code".into(),
            depends_on: vec!["planner".into()],
            required: true,
            allowed_tools: vec![],
        },
    ]);
    let rec = mgr.run_to_completion_with_adapter(cfg, p_ok).await.unwrap();
    assert_eq!(rec.status, ExecutionStatus::Failed);
    assert!(rec.error_message.unwrap_or_default().contains("bad key"));
    let agents = mem.list_execution_agents(&rec.id).unwrap();
    assert!(agents.iter().any(|a| a.role == "coder" && a.status == "FAILED"));
    assert_single_terminal(&events.lock().unwrap(), &rec.id);
}

// TEST 20: Final response arrives while cancellation is requested (race safety).
#[tokio::test]
async fn test_20_completion_vs_cancel_race_single_immutable_terminal() {
    let (mgr, _, _, events) = make_harness(Duration::from_millis(1)).await;
    let p = ScriptedProvider::new("mock", "m", vec![step_ok("final answer", FinishReason::Stop)]);
    let rec = mgr.start_with_adapter(base_cfg("s20", "Race prompt"), p).await.unwrap();
    let cancel_mgr = Arc::clone(&mgr);
    let id_c = rec.id.clone();
    let cancel_task = tokio::spawn(async move {
        cancel_mgr.cancel_execution(&id_c).await.unwrap()
    });
    let res = cancel_task.await.unwrap();
    tokio::time::sleep(Duration::from_millis(40)).await;
    let final_rec = mgr.get_execution_record(&rec.id).await.unwrap();
    assert!(final_rec.status.is_terminal());
    assert_eq!(res.status, final_rec.status);
    assert_eq!(mgr.active_count().await, 0);
    assert_single_terminal(&events.lock().unwrap(), &rec.id);
}
