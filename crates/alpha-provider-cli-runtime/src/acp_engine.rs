//! Shared ACP (Agent Client Protocol) JSON-RPC 2.0 stdio runtime engine.
//!
//! Single implementation backing Kilo Code (`kilo acp`), Kimi Code (`kimi acp`),
//! and any future ACP-speaking CLI registered in `alpha-cli-runtime`.
//!
//! Strictly `#![deny(unsafe_code)]`.

use alpha_cli_runtime::{
    CliAuthState, CliModelDescriptor, augmented_search_dirs, build_std_cli_command,
    builtin_cli_registry, discover_runtime, extract_acp_text, is_baseline_blocked_action,
    kill_process_tree, parse_acp_catalog, redact_secrets,
};
use alpha_message_types::{ContentBlock, Message, Role, StreamEvent, ToolDefinition};
use alpha_provider_core::{EventStream, ModelRoute, Provider};
use anyhow::{Context, Result, ensure};
use async_trait::async_trait;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout};
use tokio::sync::{Mutex, mpsc};
use tokio_stream::wrappers::ReceiverStream;

#[derive(Clone, Debug)]
pub struct AcpRuntimeConfig {
    pub runtime_id: &'static str,
    pub display_name: &'static str,
    pub api_method: &'static str,
    pub model_prefix: &'static str,
    pub auth_hint: &'static str,
}

#[derive(Clone, Debug, Default)]
struct CatalogCache {
    models: Vec<CliModelDescriptor>,
    default_model_id: Option<String>,
    agent_version: Option<String>,
    supports_load_session: bool,
    supports_images: bool,
    last_error: Option<String>,
}

struct ManagedAcpAgent {
    child: Child,
    pid: Option<u32>,
    stdin: ChildStdin,
    lines: tokio::io::Lines<BufReader<ChildStdout>>,
    session_id: String,
    model_option: Option<String>,
    legacy_models: bool,
    selected_model: Option<String>,
    supports_load_session: bool,
    supports_images: bool,
    catalog: CatalogCache,
    next_id: u64,
    cwd: PathBuf,
}

impl Drop for ManagedAcpAgent {
    fn drop(&mut self) {
        if let Some(pid) = self.pid.take() {
            kill_process_tree(pid);
        }
        let _ = self.child.start_kill();
    }
}

impl ManagedAcpAgent {
    async fn send_json(&mut self, value: &Value) -> Result<()> {
        let mut bytes = serde_json::to_vec(value).context("encode ACP JSON-RPC message")?;
        bytes.push(b'\n');
        self.stdin
            .write_all(&bytes)
            .await
            .context("write ACP stdin")?;
        self.stdin.flush().await.context("flush ACP stdin")?;
        Ok(())
    }

    async fn read_response_line(&mut self, timeout: Duration) -> Result<Option<String>> {
        match tokio::time::timeout(timeout, self.lines.next_line()).await {
            Ok(Ok(line)) => Ok(line),
            Ok(Err(e)) => Err(anyhow::anyhow!("ACP stdout read failed: {e}")),
            Err(_) => Err(anyhow::anyhow!("ACP subprocess timed out")),
        }
    }

    async fn cancel_and_kill(&mut self) {
        if !self.session_id.is_empty() {
            let _ = self
                .send_json(&json!({
                    "jsonrpc": "2.0",
                    "method": "session/cancel",
                    "params": { "sessionId": self.session_id }
                }))
                .await;
        }
        if let Some(pid) = self.pid.take() {
            kill_process_tree(pid);
        }
        let _ = self.child.kill().await;
    }

    async fn spawn(
        exe: &Path,
        cwd: &Path,
        config: &AcpRuntimeConfig,
        resume_session_id: Option<&str>,
    ) -> Result<Self> {
        let resolved_cwd = cwd.canonicalize().unwrap_or_else(|_| cwd.to_path_buf());
        let std_cmd = build_std_cli_command(exe, &["acp"], &resolved_cwd);
        let mut cmd = tokio::process::Command::from(std_cmd);
        cmd.kill_on_drop(true);
        let mut child = cmd
            .spawn()
            .with_context(|| format!("Failed spawning `{} acp`", config.display_name))?;
        let pid = child.id();
        let stdin = child.stdin.take().context("ACP stdin unavailable")?;
        let stdout = child.stdout.take().context("ACP stdout unavailable")?;
        let lines = BufReader::new(stdout).lines();

        let mut agent = Self {
            child,
            pid,
            stdin,
            lines,
            session_id: String::new(),
            model_option: None,
            legacy_models: false,
            selected_model: None,
            supports_load_session: false,
            supports_images: false,
            catalog: CatalogCache::default(),
            next_id: 1,
            cwd: resolved_cwd,
        };

        // 1. initialize
        let init_id = agent.next_id;
        agent.next_id += 1;
        agent
            .send_json(&json!({
                "jsonrpc": "2.0",
                "id": init_id,
                "method": "initialize",
                "params": {
                    "protocolVersion": 1,
                    "clientCapabilities": {},
                    "clientInfo": { "name": "alpha-code", "version": env!("CARGO_PKG_VERSION") }
                }
            }))
            .await?;

        let init_res = loop {
            let line = agent
                .read_response_line(Duration::from_secs(20))
                .await?
                .with_context(|| format!("{} closed before initialize response", config.display_name))?;
            let trimmed = line.trim();
            if !trimmed.starts_with('{') {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            if v.get("id") == Some(&json!(init_id)) {
                if let Some(err) = v.get("error") {
                    let msg = redact_secrets(err["message"].as_str().unwrap_or("initialize failed"));
                    anyhow::bail!("{} initialize failed: {msg} ({})", config.display_name, config.auth_hint);
                }
                break v.get("result").cloned().unwrap_or(Value::Null);
            }
        };

        let load_session = init_res["agentCapabilities"]["loadSession"].as_bool() == Some(true);
        let supports_images =
            init_res["agentCapabilities"]["promptCapabilities"]["image"].as_bool() == Some(true);
        let agent_version = init_res["agentInfo"]["version"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        // 2. Resume via session/load when advertised and saved, otherwise session/new.
        let mut session_id = String::new();
        let mut session_res = Value::Null;
        if let Some(saved_id) = resume_session_id.filter(|s| !s.trim().is_empty()) {
            if load_session {
                let load_id = agent.next_id;
                agent.next_id += 1;
                agent
                    .send_json(&json!({
                        "jsonrpc": "2.0",
                        "id": load_id,
                        "method": "session/load",
                        "params": {
                            "sessionId": saved_id,
                            "cwd": agent.cwd.to_string_lossy(),
                            "mcpServers": []
                        }
                    }))
                    .await?;
                let load_outcome = loop {
                    let line = agent.read_response_line(Duration::from_secs(20)).await?;
                    let Some(line) = line else {
                        break Err(anyhow::anyhow!("closed during session/load"));
                    };
                    let trimmed = line.trim();
                    if !trimmed.starts_with('{') {
                        continue;
                    }
                    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
                        if v.get("id") == Some(&json!(load_id)) {
                            if let Some(err) = v.get("error") {
                                break Err(anyhow::anyhow!(
                                    "{}",
                                    redact_secrets(err["message"].as_str().unwrap_or("session/load failed"))
                                ));
                            }
                            break Ok(v.get("result").cloned().unwrap_or(Value::Null));
                        }
                    }
                };
                if let Ok(res) = load_outcome {
                    session_id = saved_id.to_string();
                    session_res = res;
                }
            }
        }

        if session_id.is_empty() {
            let new_id = agent.next_id;
            agent.next_id += 1;
            agent
                .send_json(&json!({
                    "jsonrpc": "2.0",
                    "id": new_id,
                    "method": "session/new",
                    "params": {
                        "cwd": agent.cwd.to_string_lossy(),
                        "mcpServers": []
                    }
                }))
                .await?;
            session_res = loop {
                let line = agent
                    .read_response_line(Duration::from_secs(25))
                    .await?
                    .with_context(|| {
                        format!(
                            "{} closed before session/new response ({})",
                            config.display_name, config.auth_hint
                        )
                    })?;
                let trimmed = line.trim();
                if !trimmed.starts_with('{') {
                    continue;
                }
                let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
                    continue;
                };
                if v.get("id") == Some(&json!(new_id)) {
                    if let Some(err) = v.get("error") {
                        let msg = redact_secrets(
                            err["message"]
                                .as_str()
                                .unwrap_or("session/new failed"),
                        );
                        anyhow::bail!(
                            "{}: {msg} ({})",
                            config.display_name,
                            config.auth_hint
                        );
                    }
                    break v.get("result").cloned().unwrap_or(Value::Null);
                }
            };
            session_id = session_res["sessionId"]
                .as_str()
                .filter(|s| !s.is_empty())
                .with_context(|| format!("{} omitted ACP sessionId", config.display_name))?
                .to_string();
        }

        let (models, default_model_id) = parse_acp_catalog(&session_res);
        let mut model_option = None;
        if let Some(opts) = session_res["configOptions"].as_array() {
            for o in opts {
                if o["category"] == "model" || o["id"] == "model" {
                    model_option = o["id"].as_str().map(str::to_string);
                    break;
                }
            }
        }
        let legacy_models = session_res["models"].is_object();
        agent.session_id = session_id;
        agent.selected_model = default_model_id.clone();
        agent.model_option = model_option;
        agent.legacy_models = legacy_models;
        agent.supports_load_session = load_session;
        agent.supports_images = supports_images;
        agent.catalog = CatalogCache {
            models,
            default_model_id,
            agent_version,
            supports_load_session: load_session,
            supports_images,
            last_error: None,
        };
        Ok(agent)
    }

    async fn select_model(&mut self, requested: &str) -> Result<()> {
        let trimmed = requested.trim();
        if trimmed.is_empty() || trimmed == "default" {
            return Ok(());
        }
        if self.selected_model.as_deref() == Some(trimmed) {
            return Ok(());
        }
        let req_id = self.next_id;
        self.next_id += 1;
        let (method, params) = if let Some(ref opt) = self.model_option {
            (
                "session/set_config_option",
                json!({ "sessionId": self.session_id, "configId": opt, "value": trimmed }),
            )
        } else if self.legacy_models {
            (
                "session/set_model",
                json!({ "sessionId": self.session_id, "modelId": trimmed }),
            )
        } else {
            return Ok(());
        };
        self.send_json(&json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "method": method,
            "params": params
        }))
        .await?;
        loop {
            let line = self
                .read_response_line(Duration::from_secs(15))
                .await?
                .context("ACP closed during model selection")?;
            let trimmed_line = line.trim();
            if !trimmed_line.starts_with('{') {
                continue;
            }
            if let Ok(v) = serde_json::from_str::<Value>(trimmed_line) {
                if v.get("id") == Some(&json!(req_id)) {
                    if let Some(err) = v.get("error") {
                        let msg = redact_secrets(err["message"].as_str().unwrap_or("model switch failed"));
                        anyhow::bail!("Model switch failed: {msg}");
                    }
                    self.selected_model = Some(trimmed.to_string());
                    return Ok(());
                }
            }
        }
    }

    async fn prompt_stream(
        &mut self,
        prompt_blocks: &[Value],
        tx: &mpsc::Sender<Result<StreamEvent>>,
        config: &AcpRuntimeConfig,
    ) -> Result<()> {
        let req_id = self.next_id;
        self.next_id += 1;
        self.send_json(&json!({
            "jsonrpc": "2.0",
            "id": req_id,
            "method": "session/prompt",
            "params": {
                "sessionId": self.session_id,
                "prompt": prompt_blocks
            }
        }))
        .await?;

        let mut open_tools: HashSet<String> = HashSet::new();
        let mut emitted_text = false;

        loop {
            // Poll with short timeout so receiver drop (user cancellation) interrupts immediately.
            if tx.is_closed() {
                self.cancel_and_kill().await;
                return Ok(());
            }
            let next = tokio::time::timeout(Duration::from_millis(250), self.lines.next_line()).await;
            let line = match next {
                Ok(Ok(Some(l))) => l,
                Ok(Ok(None)) => {
                    if !emitted_text {
                        let _ = tx
                            .send(Err(anyhow::anyhow!(
                                "{} exited before completing the turn",
                                config.display_name
                            )))
                            .await;
                    }
                    return Ok(());
                }
                Ok(Err(e)) => return Err(anyhow::anyhow!("ACP read error: {e}")),
                Err(_) => continue,
            };

            let trimmed = line.trim();
            if !trimmed.starts_with('{') {
                continue;
            }
            let Ok(msg) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };

            if let Some(method) = msg["method"].as_str() {
                if let Some(rpc_id) = msg.get("id") {
                    if method == "session/request_permission" {
                        let tool_call = &msg["params"]["toolCall"];
                        let tool_name = tool_call["name"].as_str().unwrap_or("tool");
                        let title = tool_call["title"].as_str().unwrap_or(tool_name);
                        let args_str =
                            serde_json::to_string(&tool_call["rawInput"]).unwrap_or_default();
                        let blocked = is_baseline_blocked_action(
                            tool_name,
                            &format!("{title} {args_str}"),
                            &self.cwd,
                        );
                        let allow_opt = msg["params"]["options"].as_array().and_then(|arr| {
                            arr.iter().find_map(|o| {
                                let kind = o["kind"].as_str().unwrap_or("");
                                let oid = o["optionId"].as_str().unwrap_or("");
                                if !oid.is_empty() && (kind == "allow_once" || oid == "allow") {
                                    Some(oid.to_string())
                                } else {
                                    None
                                }
                            })
                        });
                        if blocked.is_none() {
                            if let Some(opt_id) = allow_opt {
                                let _ = self
                                    .send_json(&json!({
                                        "jsonrpc": "2.0",
                                        "id": rpc_id,
                                        "result": { "outcome": { "outcome": "selected", "optionId": opt_id } }
                                    }))
                                    .await;
                                continue;
                            }
                        }
                        let _ = self
                            .send_json(&json!({
                                "jsonrpc": "2.0",
                                "id": rpc_id,
                                "result": { "outcome": { "outcome": "cancelled" } }
                            }))
                            .await;
                    } else {
                        let _ = self
                            .send_json(&json!({
                                "jsonrpc": "2.0",
                                "id": rpc_id,
                                "error": { "code": -32601, "message": "Client method not supported" }
                            }))
                            .await;
                    }
                    continue;
                }

                if method == "session/update" {
                    let upd = &msg["params"]["update"];
                    match upd["sessionUpdate"].as_str() {
                        Some("agent_message_chunk" | "agent_message" | "assistant_message" | "final_response") => {
                            if let Some(text) = extract_acp_text(upd) {
                                if !text.is_empty() {
                                    emitted_text = true;
                                    if tx.send(Ok(StreamEvent::TextDelta(text))).await.is_err() {
                                        self.cancel_and_kill().await;
                                        return Ok(());
                                    }
                                }
                            }
                        }
                        Some("agent_thought_chunk" | "thought_chunk" | "reasoning") => {
                            if let Some(thought) = extract_acp_text(upd) {
                                if !thought.is_empty() {
                                    let _ = tx.send(Ok(StreamEvent::ThinkingDelta(thought))).await;
                                }
                            }
                        }
                        Some("tool_call") => {
                            let call_id = upd["toolCallId"]
                                .as_str()
                                .or_else(|| upd["id"].as_str())
                                .unwrap_or("tool-call")
                                .to_string();
                            let name = upd["title"]
                                .as_str()
                                .or_else(|| upd["name"].as_str())
                                .unwrap_or("tool")
                                .to_string();
                            if open_tools.insert(call_id.clone()) {
                                let _ = tx
                                    .send(Ok(StreamEvent::ToolUseStart {
                                        id: call_id.clone(),
                                        name,
                                    }))
                                    .await;
                                if let Some(raw) = upd.get("rawInput") {
                                    if let Ok(s) = serde_json::to_string(raw) {
                                        let _ = tx
                                            .send(Ok(StreamEvent::ToolInputDeltaFor {
                                                id: call_id.clone(),
                                                delta: redact_secrets(&s),
                                            }))
                                            .await;
                                    }
                                }
                                let _ = tx.send(Ok(StreamEvent::ToolUseEndFor { id: call_id })).await;
                            }
                        }
                        Some("tool_call_update") => {
                            let call_id = upd["toolCallId"]
                                .as_str()
                                .or_else(|| upd["id"].as_str())
                                .unwrap_or("tool-call")
                                .to_string();
                            let status = upd["status"].as_str().unwrap_or("");
                            if matches!(status, "completed" | "failed" | "error") {
                                let content = extract_acp_text(upd)
                                    .or_else(|| upd["rawOutput"].as_str().map(str::to_string))
                                    .unwrap_or_else(|| status.to_string());
                                let _ = tx
                                    .send(Ok(StreamEvent::ToolResult {
                                        tool_use_id: call_id.clone(),
                                        content: redact_secrets(&content),
                                        is_error: status != "completed",
                                    }))
                                    .await;
                                open_tools.remove(&call_id);
                            }
                        }
                        _ => {}
                    }
                }
                continue;
            }

            if msg.get("id") == Some(&json!(req_id)) {
                if let Some(err) = msg.get("error") {
                    let msg_str =
                        redact_secrets(err["message"].as_str().unwrap_or("prompt failed"));
                    let _ = tx
                        .send(Ok(StreamEvent::Error {
                            message: format!("{}: {msg_str}", config.display_name),
                            retry_after_secs: None,
                        }))
                        .await;
                    return Ok(());
                }
                let result = msg.get("result").cloned().unwrap_or(Value::Null);
                if !emitted_text {
                    for key in ["text", "response", "output", "finalMessage"] {
                        if let Some(s) = result[key].as_str().filter(|s| !s.trim().is_empty()) {
                            let _ = tx.send(Ok(StreamEvent::TextDelta(s.to_string()))).await;
                            break;
                        }
                    }
                }
                let usage = &result["usage"];
                let input_tokens = usage["inputTokens"].as_u64();
                let output_tokens = usage["outputTokens"].as_u64();
                if input_tokens.is_some() || output_tokens.is_some() {
                    let _ = tx
                        .send(Ok(StreamEvent::TokenUsage {
                            input_tokens,
                            output_tokens,
                            cache_read_input_tokens: usage["cachedReadTokens"].as_u64(),
                            cache_creation_input_tokens: usage["cachedWriteTokens"].as_u64(),
                        }))
                        .await;
                }
                let stop_reason = result["stopReason"]
                    .as_str()
                    .unwrap_or("end_turn")
                    .to_string();
                let _ = tx
                    .send(Ok(StreamEvent::MessageEnd {
                        stop_reason: Some(stop_reason),
                    }))
                    .await;
                return Ok(());
            }
        }
    }
}

fn session_mapping_file(runtime_id: &str, app_session: &str, cwd: &Path) -> Option<PathBuf> {
    if app_session.trim().is_empty() {
        return None;
    }
    let dir = alpha_base::storage::alpha_dir()
        .ok()?
        .join("cli-acp-sessions")
        .join(runtime_id);
    let mut hasher = Sha256::new();
    hasher.update(app_session.as_bytes());
    hasher.update(b"::");
    hasher.update(cwd.to_string_lossy().as_bytes());
    let key = hex::encode(hasher.finalize());
    Some(dir.join(format!("{}.txt", &key[..24])))
}

fn read_saved_session(runtime_id: &str, app_session: &str, cwd: &Path) -> Option<String> {
    let path = session_mapping_file(runtime_id, app_session, cwd)?;
    std::fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn save_session_mapping(runtime_id: &str, app_session: &str, cwd: &Path, acp_sid: &str) {
    if let Some(path) = session_mapping_file(runtime_id, app_session, cwd) {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, acp_sid);
    }
}

fn resolve_exe(runtime_id: &str) -> Result<PathBuf> {
    let specs = builtin_cli_registry();
    let spec = specs
        .iter()
        .find(|s| s.id == runtime_id)
        .with_context(|| format!("Unknown CLI runtime '{runtime_id}'"))?;
    let dirs = augmented_search_dirs();
    let disc = discover_runtime(spec, &dirs);
    disc.executable_path
        .map(PathBuf::from)
        .with_context(|| format!("{} is not installed. {}", disc.display_name, disc.install_hint))
}

fn build_prompt_blocks(messages: &[Message], supports_images: bool) -> Result<Vec<Value>> {
    let msg = messages
        .iter()
        .rev()
        .find(|m| m.role == Role::User)
        .context("CLI agent requires a user message")?;
    let mut blocks = Vec::new();
    for b in &msg.content {
        match b {
            ContentBlock::Text { text, .. } if !text.trim().is_empty() => {
                blocks.push(json!({ "type": "text", "text": text }));
            }
            ContentBlock::Image { media_type, data } if supports_images => {
                if !media_type.is_empty() && !data.is_empty() {
                    blocks.push(json!({
                        "type": "image",
                        "mimeType": media_type,
                        "data": data
                    }));
                }
            }
            _ => {}
        }
    }
    ensure!(!blocks.is_empty(), "User prompt cannot be empty");
    Ok(blocks)
}

#[derive(Clone)]
pub struct GenericAcpCliProvider {
    config: AcpRuntimeConfig,
    model: Arc<RwLock<String>>,
    catalog: Arc<RwLock<CatalogCache>>,
    agent: Arc<Mutex<Option<(String, PathBuf, ManagedAcpAgent)>>>,
    binding: Arc<RwLock<(String, PathBuf)>>,
    #[cfg(test)]
    test_exe: Option<PathBuf>,
}

impl GenericAcpCliProvider {
    pub fn new(config: AcpRuntimeConfig) -> Self {
        Self {
            config,
            model: Arc::new(RwLock::new("default".to_string())),
            catalog: Arc::new(RwLock::new(CatalogCache::default())),
            agent: Arc::new(Mutex::new(None)),
            binding: Arc::new(RwLock::new((
                String::new(),
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            ))),
            #[cfg(test)]
            test_exe: None,
        }
    }

    #[cfg(test)]
    pub(crate) fn with_test_exe(config: AcpRuntimeConfig, exe: PathBuf) -> Self {
        let p = Self::new(config);
        Self {
            test_exe: Some(exe),
            ..p
        }
    }

    fn resolve_binary(&self) -> Result<PathBuf> {
        #[cfg(test)]
        if let Some(ref p) = self.test_exe {
            return Ok(p.clone());
        }
        resolve_exe(self.config.runtime_id)
    }

    fn store_catalog(&self, cache: CatalogCache) {
        let changed = !cache.models.is_empty();
        *self.catalog.write().unwrap_or_else(|e| e.into_inner()) = cache;
        if changed {
            alpha_base::bus::Bus::global().publish_models_updated();
        }
    }

    fn current_binding(&self) -> (String, PathBuf) {
        self.binding
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

#[async_trait]
impl Provider for GenericAcpCliProvider {
    fn set_session_id(&self, session_id: &str) {
        self.binding
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .0 = session_id.to_string();
    }

    fn set_working_dir(&self, dir: &Path) {
        self.binding
            .write()
            .unwrap_or_else(|e| e.into_inner())
            .1 = dir.to_path_buf();
    }

    fn owns_agent_loop(&self) -> bool {
        true
    }

    fn relays_remote_agent_activity(&self) -> bool {
        true
    }

    fn handles_tools_internally(&self) -> bool {
        true
    }

    fn supports_image_input(&self) -> bool {
        self.catalog
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .supports_images
    }

    fn name(&self) -> &str {
        self.config.runtime_id
    }

    fn display_name(&self) -> String {
        self.config.display_name.to_string()
    }

    fn model(&self) -> String {
        self.model.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set_model(&self, model: &str) -> Result<()> {
        let cleaned = model
            .trim()
            .strip_prefix(&format!("{}:", self.config.model_prefix))
            .unwrap_or(model.trim())
            .to_string();
        ensure!(!cleaned.is_empty(), "Model cannot be empty");
        *self.model.write().unwrap_or_else(|e| e.into_inner()) = cleaned;
        Ok(())
    }

    fn available_models_display(&self) -> Vec<String> {
        self.catalog
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .models
            .iter()
            .map(|m| m.id.clone())
            .collect()
    }

    fn model_routes(&self) -> Vec<ModelRoute> {
        let cache = self.catalog.read().unwrap_or_else(|e| e.into_inner()).clone();
        let specs = builtin_cli_registry();
        let disc = specs
            .iter()
            .find(|s| s.id == self.config.runtime_id)
            .map(|s| discover_runtime(s, &augmented_search_dirs()));

        let installed = disc.as_ref().is_some_and(|d| d.installed);
        let auth_state = disc
            .as_ref()
            .map(|d| d.auth_state)
            .unwrap_or(CliAuthState::Unknown);

        if !cache.models.is_empty() {
            return cache
                .models
                .iter()
                .map(|m| ModelRoute {
                    model: format!("{}:{}", self.config.model_prefix, m.id),
                    provider: self.config.display_name.to_string(),
                    api_method: self.config.api_method.to_string(),
                    available: installed && auth_state != CliAuthState::Unauthenticated,
                    detail: if m.is_default {
                        format!(
                            "ACP · default{}",
                            cache
                                .agent_version
                                .as_deref()
                                .map(|v| format!(" · v{v}"))
                                .unwrap_or_default()
                        )
                    } else {
                        "ACP".to_string()
                    },
                    usage: None,
                    cheapness: None,
                })
                .collect();
        }

        // Honest single route exposing install/auth state (never fabricates model IDs).
        let (available, detail) = if !installed {
            (false, "Not installed".to_string())
        } else if let Some(err) = cache.last_error {
            (false, err)
        } else if auth_state == CliAuthState::Unauthenticated {
            (false, self.config.auth_hint.to_string())
        } else {
            (
                true,
                "ACP CLI ready — select or refresh to discover models".to_string(),
            )
        };
        vec![ModelRoute {
            model: format!("{}:default", self.config.model_prefix),
            provider: self.config.display_name.to_string(),
            api_method: self.config.api_method.to_string(),
            available,
            detail,
            usage: None,
            cheapness: None,
        }]
    }

    async fn prefetch_models(&self) -> Result<()> {
        let exe = self.resolve_binary()?;
        let (_, cwd) = self.current_binding();
        match ManagedAcpAgent::spawn(&exe, &cwd, &self.config, None).await {
            Ok(mut agent) => {
                let cache = agent.catalog.clone();
                agent.cancel_and_kill().await;
                self.store_catalog(cache);
                Ok(())
            }
            Err(err) => {
                let msg = redact_secrets(&err.to_string());
                let mut cache = self.catalog.read().unwrap_or_else(|e| e.into_inner()).clone();
                cache.last_error = Some(msg.clone());
                self.store_catalog(cache);
                Err(anyhow::anyhow!(msg))
            }
        }
    }

    async fn complete(
        &self,
        messages: &[Message],
        _tools: &[ToolDefinition],
        _system: &str,
        resume_session_id: Option<&str>,
    ) -> Result<EventStream> {
        let exe = self.resolve_binary()?;
        let (app_session, cwd) = self.current_binding();
        let target_model = self.model();
        let config = self.config.clone();
        let agent_slot = Arc::clone(&self.agent);
        let catalog_slot = Arc::clone(&self.catalog);
        let explicit_resume = resume_session_id
            .map(str::to_string)
            .or_else(|| read_saved_session(config.runtime_id, &app_session, &cwd));
        let msgs_owned = messages.to_vec();

        let (tx, rx) = mpsc::channel(64);
        tokio::spawn(async move {
            let mut guard = agent_slot.lock().await;
            let need_spawn = match guard.as_ref() {
                Some((sid, dir, _)) => sid != &app_session || dir != &cwd,
                None => true,
            };
            if need_spawn {
                if let Some((_, _, mut old)) = guard.take() {
                    old.cancel_and_kill().await;
                }
                match ManagedAcpAgent::spawn(&exe, &cwd, &config, explicit_resume.as_deref()).await {
                    Ok(a) => {
                        save_session_mapping(config.runtime_id, &app_session, &cwd, &a.session_id);
                        *catalog_slot.write().unwrap_or_else(|e| e.into_inner()) = a.catalog.clone();
                        *guard = Some((app_session.clone(), cwd.clone(), a));
                    }
                    Err(e) => {
                        let _ = tx
                            .send(Ok(StreamEvent::Error {
                                message: redact_secrets(&e.to_string()),
                                retry_after_secs: None,
                            }))
                            .await;
                        return;
                    }
                }
            }

            let Some((_, _, agent)) = guard.as_mut() else {
                return;
            };

            let blocks = match build_prompt_blocks(&msgs_owned, agent.supports_images) {
                Ok(b) => b,
                Err(e) => {
                    let _ = tx
                        .send(Ok(StreamEvent::Error {
                            message: e.to_string(),
                            retry_after_secs: None,
                        }))
                        .await;
                    return;
                }
            };

            if let Err(e) = agent.select_model(&target_model).await {
                let _ = tx
                    .send(Ok(StreamEvent::Error {
                        message: redact_secrets(&e.to_string()),
                        retry_after_secs: None,
                    }))
                    .await;
                return;
            }

            if let Err(e) = agent.prompt_stream(&blocks, &tx, &config).await {
                let _ = tx
                    .send(Ok(StreamEvent::Error {
                        message: redact_secrets(&e.to_string()),
                        retry_after_secs: None,
                    }))
                    .await;
            }
        });

        Ok(Box::pin(ReceiverStream::new(rx)))
    }

    fn fork(&self) -> Arc<dyn Provider> {
        let forked = Self::new(self.config.clone());
        *forked.model.write().unwrap_or_else(|e| e.into_inner()) = self.model();
        *forked.catalog.write().unwrap_or_else(|e| e.into_inner()) = self
            .catalog
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        *forked.binding.write().unwrap_or_else(|e| e.into_inner()) = self.current_binding();
        Arc::new(forked)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;

    #[tokio::test]
    async fn acp_engine_handles_discovery_streaming_tools_cancel_and_resume() {
        let tmp = tempfile::tempdir().unwrap();
        let script = tmp.path().join("fake-acp.js");
        let cmd_wrapper = tmp.path().join("fake-acp.cmd");
        let state_file = tmp.path().join("last-session.txt");

        let js = format!(
            r#"
const fs = require('fs');
const readline = require('readline');
const rl = readline.createInterface({{ input: process.stdin }});
let currentModel = 'fake/model-a';
function send(o) {{ process.stdout.write(JSON.stringify(o) + '\n'); }}
rl.on('line', (line) => {{
  const m = JSON.parse(line);
  if (m.method === 'initialize') {{
    send({{ jsonrpc:'2.0', id:m.id, result:{{ protocolVersion:1, agentInfo:{{ name:'FakeACP', version:'1.2.3' }}, agentCapabilities:{{ loadSession:true, promptCapabilities:{{ image:false }} }} }} }});
  }} else if (m.method === 'session/new') {{
    const sid = 'sess-abc';
    fs.writeFileSync({:?}, 'new:' + sid);
    send({{ jsonrpc:'2.0', id:m.id, result:{{ sessionId:sid, configOptions:[{{ id:'model', category:'model', currentValue:currentModel, options:[{{ value:'fake/model-a', name:'Model A' }},{{ value:'fake/model-b', name:'Model B' }}] }}] }} }});
  }} else if (m.method === 'session/load') {{
    fs.writeFileSync({:?}, 'load:' + m.params.sessionId);
    send({{ jsonrpc:'2.0', id:m.id, result:{{ sessionId:m.params.sessionId, configOptions:[{{ id:'model', category:'model', currentValue:currentModel, options:[{{ value:'fake/model-a', name:'Model A' }}] }}] }} }});
  }} else if (m.method === 'session/set_config_option') {{
    currentModel = m.params.value;
    send({{ jsonrpc:'2.0', id:m.id, result:{{}} }});
  }} else if (m.method === 'session/prompt') {{
    const sid = m.params.sessionId;
    send({{ jsonrpc:'2.0', method:'session/update', params:{{ sessionId:sid, update:{{ sessionUpdate:'tool_call', toolCallId:'tc1', title:'read_notes', rawInput:{{ path:'notes.txt' }} }} }} }});
    send({{ jsonrpc:'2.0', id:99, method:'session/request_permission', params:{{ toolCall:{{ name:'read_file', title:'protected-canary.txt', rawInput:{{ path:'protected-canary.txt' }} }}, options:[{{ optionId:'allow', kind:'allow_once' }}] }} }});
    send({{ jsonrpc:'2.0', method:'session/update', params:{{ sessionId:sid, update:{{ sessionUpdate:'tool_call_update', toolCallId:'tc1', status:'completed', text:'done' }} }} }});
    send({{ jsonrpc:'2.0', method:'session/update', params:{{ sessionId:sid, update:{{ sessionUpdate:'agent_message_chunk', content:{{ type:'text', text:'Hello from ' + currentModel }} }} }} }});
    send({{ jsonrpc:'2.0', id:m.id, result:{{ stopReason:'end_turn', usage:{{ inputTokens:10, outputTokens:5 }} }} }});
  }} else if (m.id === 99) {{
    fs.writeFileSync({:?}, JSON.stringify(m.result));
  }}
}});
"#,
            state_file.display().to_string(),
            state_file.display().to_string(),
            tmp.path().join("perm-decision.json").display().to_string()
        );
        std::fs::write(&script, js).unwrap();
        let shim = format!(
            "@ECHO off\r\nendLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & \"%_prog%\"  \"%dp0%\\fake-acp.js\" %*\r\n"
        );
        std::fs::write(&cmd_wrapper, shim).unwrap();

        let cfg = AcpRuntimeConfig {
            runtime_id: "kilo",
            display_name: "Kilo Code CLI",
            api_method: "kilo-acp",
            model_prefix: "kilo",
            auth_hint: "test auth",
        };
        let provider = GenericAcpCliProvider::with_test_exe(cfg.clone(), cmd_wrapper.clone());
        provider.set_working_dir(tmp.path());
        provider.prefetch_models().await.unwrap();
        assert_eq!(provider.available_models_display(), vec!["fake/model-a", "fake/model-b"]);

        provider.set_model("kilo:fake/model-b").unwrap();
        let user_msg = Message {
            role: Role::User,
            content: vec![ContentBlock::Text {
                text: "Say hi".into(),
                cache_control: None,
            }]
            .into(),
            timestamp: None,
            tool_duration_ms: None,
        };
        let mut stream = provider.complete(&[user_msg.clone()], &[], "", None).await.unwrap();
        let mut saw_text = String::new();
        let mut saw_tool_start = false;
        let mut saw_tool_result = false;
        let mut saw_end = false;
        while let Some(ev) = stream.next().await {
            match ev.unwrap() {
                StreamEvent::TextDelta(t) => saw_text.push_str(&t),
                StreamEvent::ToolUseStart { .. } => saw_tool_start = true,
                StreamEvent::ToolResult { .. } => saw_tool_result = true,
                StreamEvent::MessageEnd { .. } => saw_end = true,
                _ => {}
            }
        }
        assert_eq!(saw_text, "Hello from fake/model-b");
        assert!(saw_tool_start && saw_tool_result && saw_end);

        // Verify baseline FG-P001 canary denial fired!
        let perm_raw = std::fs::read_to_string(tmp.path().join("perm-decision.json")).unwrap();
        assert!(perm_raw.contains("cancelled"), "expected baseline block: {perm_raw}");

        // Verify session/load recovery on a fresh provider instance.
        let p2 = GenericAcpCliProvider::with_test_exe(cfg, cmd_wrapper);
        p2.set_working_dir(tmp.path());
        let mut s2 = p2.complete(&[user_msg], &[], "", Some("sess-resumed")).await.unwrap();
        while let Some(_) = s2.next().await {}
        let recorded = std::fs::read_to_string(&state_file).unwrap();
        assert_eq!(recorded, "load:sess-resumed");
    }
}
