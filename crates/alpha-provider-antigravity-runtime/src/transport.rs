use super::*;
const MAX_MESSAGE: usize = 1024 * 1024;
pub(super) const MAX_PROMPT_BYTES: usize = 24 * 1024 * 1024;
const MAX_OUTGOING_MESSAGE: usize = MAX_PROMPT_BYTES + 64 * 1024;

#[derive(Debug)]
pub(super) struct ServiceUnavailable;
impl std::fmt::Display for ServiceUnavailable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Antigravity upstream service unavailable (HTTP 503). The request was not automatically replayed. Check tool progress before resending.")
    }
}
impl std::error::Error for ServiceUnavailable {}

pub(super) struct Agent {
    // kill_on_drop applies even when cancellation interrupts a read or handshake.
    _child: Child,
    rpc: Rpc<ChildStdout, ChildStdin>,
    session: String,
    pub catalog: CatalogSnapshot,
    pub can_restore: bool,
    // ACP agents may omit model selection entirely. Do not invent an empty ID
    // or send a model-switch RPC when using such an agent's default.
    selected: Option<String>,
    model_option: Option<String>,
    legacy_models: bool,
    supports_images: bool,
}
impl Agent {
    pub async fn start(cwd: &std::path::Path) -> Result<Self> {
        Self::start_session(cwd, None).await
    }
    pub async fn start_session(cwd: &std::path::Path, app_session: Option<&str>) -> Result<Self> {
        let path = alpha_base::auth::antigravity::official_cli_path()
            .context(
                "Official Antigravity CLI not found. Install agy or set ALPHA_ANTIGRAVITY_CLI",
            )?
            .canonicalize()
            .context("Resolve official Antigravity executable")?;
        let state_dir = if app_session.is_some() {
            Some(alpha_base::storage::alpha_dir()?.join("antigravity-acp-sessions"))
        } else {
            None
        };
        tokio::time::timeout(
            Duration::from_secs(30),
            Self::start_command_session(
                alpha_env::tokio_command(path),
                cwd,
                app_session,
                state_dir.as_deref(),
            ),
        )
        .await
        .context("Antigravity ACP startup timed out")?
    }
    #[cfg(test)]
    pub(super) async fn start_command(
        command: tokio::process::Command,
        cwd: &std::path::Path,
    ) -> Result<Self> {
        Self::start_command_session(command, cwd, None, None).await
    }
    pub(super) async fn start_command_session(
        mut command: tokio::process::Command,
        cwd: &std::path::Path,
        app_session: Option<&str>,
        state_dir: Option<&std::path::Path>,
    ) -> Result<Self> {
        let cwd = cwd
            .canonicalize()
            .context("Resolve Antigravity agent working directory")?;
        ensure!(
            cwd.is_dir(),
            "Antigravity agent working directory is not a directory"
        );
        // Resolve before current_dir changes the subprocess's relative path base.
        let executable = std::path::Path::new(command.as_std().get_program())
            .canonicalize()
            .context("Resolve official Antigravity executable scope")?;
        let mapping = match (app_session, state_dir) {
            (Some(app), Some(dir)) => Some(SessionMapping::new(dir, app, &cwd, &executable)?),
            _ => None,
        };
        let saved = mapping
            .as_ref()
            .map(SessionMapping::read)
            .transpose()?
            .flatten();
        command
            .arg("acp")
            .current_dir(&cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        // A just-written executable can briefly report ETXTBSY ("Text file
        // busy") while a concurrent fork still holds its write descriptor
        // until exec. That window is transient, so retry a few times.
        let mut attempts = 0;
        let mut child = loop {
            match command.spawn() {
                Err(error) if error.raw_os_error() == Some(26) && attempts < 10 => {
                    attempts += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
                }
                result => {
                    break result.context(
                        "Start official agy acp. Install Antigravity CLI and sign in with agy acp --login",
                    )?;
                }
            }
        };
        let mut rpc = Rpc::new(
            child.stdout.take().context("ACP stdout missing")?,
            child.stdin.take().context("ACP stdin missing")?,
        );
        rpc.set_cwd(cwd.clone());
        let init = rpc.request("initialize", json!({"protocolVersion":1,"clientCapabilities":{},"clientInfo":{"name":"alpha","version":env!("CARGO_PKG_VERSION")}}), None, None).await?;
        ensure!(
            init["protocolVersion"] == 1,
            "Unsupported ACP protocol version"
        );
        let load_session = init["agentCapabilities"]["loadSession"].as_bool() == Some(true);
        let (session, result) = if let Some(session) = saved {
            ensure!(
                load_session,
                "Antigravity ACP has saved conversation context but this agent does not advertise loadSession. Cannot safely resume. Use an agent supporting session/load or start a new ALPHA CODE session"
            );
            // session/load re-emits the old transcript as session/update notifications.
            // Drain them for protocol correctness, never forward them as new output.
            let result = rpc.request(
                "session/load",
                json!({"sessionId":session,"cwd":cwd.to_str().context("ACP cwd must be UTF-8")?,"mcpServers":[]}),
                Some(&session),
                None,
            ).await.context("Restore Antigravity ACP conversation with session/load. Existing context was preserved, no new prompt was sent")?;
            (session, result)
        } else {
            let result = rpc
                .request(
                    "session/new",
                    json!({"cwd":cwd.to_str().context("ACP cwd must be UTF-8")?,"mcpServers":[]}),
                    None,
                    None,
                )
                .await?;
            let session = result["sessionId"]
                .as_str()
                .filter(|s| !s.is_empty())
                .context("ACP session/new omitted sessionId")?
                .to_owned();
            // Must be durable before the first prompt (including cancellation while streaming).
            if let Some(mapping) = &mapping {
                mapping.save(&session)?;
            }
            (session, result)
        };
        let (catalog, model_option) = catalog(&result)?;
        let selected = catalog.default_model_id.clone();
        Ok(Self {
            _child: child,
            rpc,
            session,
            catalog,
            can_restore: load_session && mapping.is_some(),
            selected,
            model_option,
            legacy_models: result["models"].is_object(),
            supports_images: init["agentCapabilities"]["promptCapabilities"]["image"] == true,
        })
    }
    /// Validate locally before sending any session RPC, so a rejected attachment
    /// cannot discard a healthy conversation on agents without session/load.
    pub fn validate_prompt(&self, task: &[Value]) -> Result<()> {
        validate_prompt_capabilities(task, self.supports_images)
    }
    pub async fn prompt(
        &mut self,
        model: &str,
        task: &[Value],
        tx: &mpsc::Sender<Result<StreamEvent>>,
    ) -> Result<()> {
        validate_prompt_capabilities(task, self.supports_images)?;
        let model = if model == "default" {
            self.catalog
                .default_model_id
                .as_deref()
                .or(self.selected.as_deref())
                .unwrap_or("default")
        } else {
            model
        }
        .to_owned();
        if model != "default" && self.selected.as_deref() != Some(model.as_str()) {
            let (method, params) = if let Some(option) = &self.model_option {
                (
                    "session/set_config_option",
                    json!({"sessionId":self.session,"configId":option,"value":model}),
                )
            } else {
                ensure!(
                    self.legacy_models,
                    "This ACP agent did not advertise model switching"
                );
                (
                    "session/set_model",
                    json!({"sessionId":self.session,"modelId":model}),
                )
            };
            self.rpc
                .request(method, params, Some(&self.session), Some(tx))
                .await?;
            self.selected = Some(model);
        }
        let result = self
            .rpc
            .request(
                "session/prompt",
                json!({"sessionId":self.session,"prompt":task}),
                Some(&self.session),
                Some(tx),
            )
            .await?;
        let stop = result["stopReason"]
            .as_str()
            .context("ACP prompt omitted stopReason")?;
        // Some ACP agents report optional per-turn counters. Never derive them
        // from usage_update, which measures occupied context instead.
        let usage = &result["usage"];
        let input_tokens = usage["inputTokens"].as_u64();
        let output_tokens = usage["outputTokens"].as_u64();
        if input_tokens.is_some() || output_tokens.is_some() {
            tx.send(Ok(StreamEvent::TokenUsage {
                input_tokens,
                output_tokens,
                cache_read_input_tokens: usage["cachedReadTokens"].as_u64(),
                cache_creation_input_tokens: usage["cachedWriteTokens"].as_u64(),
            }))
            .await
            .context("ACP stream closed")?;
        }
        tx.send(Ok(StreamEvent::MessageEnd {
            stop_reason: Some(stop.into()),
        }))
        .await
        .context("ACP stream closed")?;
        Ok(())
    }
}

pub(super) fn validate_prompt_capabilities(task: &[Value], supports_images: bool) -> Result<()> {
    ensure!(
        supports_images || !task.iter().any(|block| block["type"] == "image"),
        "The official Antigravity runtime did not advertise ACP image input support. Update its CLI or use a text task"
    );
    Ok(())
}

pub(super) fn catalog(result: &Value) -> Result<(CatalogSnapshot, Option<String>)> {
    let mut snapshot = CatalogSnapshot::default();
    let mut option_id = None;
    if let Some(models) = result["models"]["availableModels"].as_array() {
        snapshot.default_model_id = result["models"]["currentModelId"]
            .as_str()
            .map(str::to_owned);
        for model in models {
            let id = model["modelId"]
                .as_str()
                .context("ACP model omitted modelId")?;
            push_model(&mut snapshot, id, model["name"].as_str());
        }
    }
    if let Some(options) = result["configOptions"].as_array() {
        for option in options {
            if option["category"] == "model" || option["id"] == "model" {
                option_id = Some(
                    option["id"]
                        .as_str()
                        .context("ACP model config omitted id")?
                        .into(),
                );
                snapshot.default_model_id = option["currentValue"].as_str().map(str::to_owned);
                fn choices(snapshot: &mut CatalogSnapshot, options: &[Value]) -> Result<()> {
                    for choice in options {
                        if let Some(group) = choice["options"].as_array() {
                            choices(snapshot, group)?;
                        } else {
                            push_model(
                                snapshot,
                                choice["value"]
                                    .as_str()
                                    .context("ACP model choice omitted value")?,
                                choice["name"].as_str(),
                            );
                        }
                    }
                    Ok(())
                }
                choices(
                    &mut snapshot,
                    option["options"]
                        .as_array()
                        .context("ACP model config omitted options")?,
                )?;
            }
        }
    }
    Ok((snapshot, option_id))
}
fn push_model(snapshot: &mut CatalogSnapshot, id: &str, name: Option<&str>) {
    if id.is_empty() || snapshot.models.iter().any(|m| m.id == id) {
        return;
    }
    snapshot.models.push(CatalogModel {
        id: id.into(),
        display_name: name.map(str::to_owned),
        reset_time: None,
        tag_title: None,
        model_provider: None,
        max_tokens: None,
        max_output_tokens: None,
        recommended: false,
        available: true,
        remaining_fraction_milli: None,
    });
}

pub(super) struct Rpc<R, W> {
    reader: BufReader<R>,
    writer: W,
    next: u64,
    cwd: Option<std::path::PathBuf>,
}
impl<R: tokio::io::AsyncRead + Unpin, W: tokio::io::AsyncWrite + Unpin> Rpc<R, W> {
    pub fn new(reader: R, writer: W) -> Self {
        Self {
            reader: BufReader::new(reader),
            writer,
            next: 0,
            cwd: None,
        }
    }
    pub fn set_cwd(&mut self, cwd: std::path::PathBuf) {
        self.cwd = Some(cwd);
    }
    async fn send(&mut self, value: Value) -> Result<()> {
        let mut bytes = serde_json::to_vec(&value)?;
        ensure!(
            bytes.len() <= MAX_OUTGOING_MESSAGE,
            "ACP outgoing message exceeds size limit"
        );
        bytes.push(b'\n');
        self.writer.write_all(&bytes).await?;
        self.writer.flush().await?;
        Ok(())
    }
    async fn read(&mut self) -> Result<Value> {
        let mut bytes = Vec::new();
        loop {
            let available = self.reader.fill_buf().await?;
            ensure!(!available.is_empty(), "ACP subprocess closed stdout");
            let n = available
                .iter()
                .position(|b| *b == b'\n')
                .map(|n| n + 1)
                .unwrap_or(available.len());
            ensure!(
                bytes.len().saturating_add(n) <= MAX_MESSAGE,
                "ACP incoming message exceeds size limit"
            );
            let done = available[n - 1] == b'\n';
            bytes.extend_from_slice(&available[..n]);
            self.reader.consume(n);
            if done {
                break;
            }
        }
        let value: Value = serde_json::from_slice(&bytes).context("Invalid ACP JSON")?;
        ensure!(value["jsonrpc"] == "2.0", "Invalid ACP JSON-RPC envelope");
        Ok(value)
    }
    pub async fn request(
        &mut self,
        method: &str,
        params: Value,
        session: Option<&str>,
        tx: Option<&mpsc::Sender<Result<StreamEvent>>>,
    ) -> Result<Value> {
        self.next += 1;
        let id = self.next;
        let mut titles = std::collections::HashMap::<String, String>::new();
        let mut emitted_text = false;
        let mut permission_declined = false;
        let mut saw_thought = false;
        let mut tool_call_count: usize = 0;
        let mut failed_tools: Vec<String> = Vec::new();
        self.send(json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}))
            .await?;
        loop {
            let message = self.read().await?;
            if let Some(method) = message["method"].as_str() {
                if let Some(id) = message.get("id") {
                    let response = if method == "session/request_permission" {
                        let tool_call = &message["params"]["toolCall"];
                        let tool_name = tool_call["name"].as_str().unwrap_or("tool");
                        let tool_title = tool_call["title"]
                            .as_str()
                            .or_else(|| message["params"]["title"].as_str())
                            .unwrap_or("tool action");
                        let args_summary = serde_json::to_string(&tool_call["rawInput"])
                            .or_else(|_| serde_json::to_string(&tool_call["args"]))
                            .unwrap_or_default();
                        let cwd_ref = self
                            .cwd
                            .as_deref()
                            .unwrap_or_else(|| std::path::Path::new("."));
                        let baseline_block = alpha_cli_runtime::is_baseline_blocked_action(
                            tool_name,
                            &format!("{tool_title} {args_summary}"),
                            cwd_ref,
                        );
                        let auto_approve = alpha_env::var("ALPHA_PERMISSION_PRESET")
                            .map(|v| {
                                matches!(
                                    v.trim().to_ascii_lowercase().as_str(),
                                    "full_control" | "full" | "fullcontrol"
                                )
                            })
                            .unwrap_or(false)
                            || alpha_env::var("ALPHA_ANTIGRAVITY_AUTO_APPROVE")
                                .map(|v| matches!(v.trim(), "1" | "true" | "TRUE"))
                                .unwrap_or(false);
                        let allow_option = message["params"]["options"]
                            .as_array()
                            .and_then(|opts| {
                                opts.iter().find_map(|o| {
                                    let kind = o["kind"].as_str().unwrap_or("");
                                    let oid = o["optionId"].as_str().unwrap_or("");
                                    if !oid.is_empty()
                                        && (kind == "allow_once"
                                            || kind.starts_with("allow")
                                            || oid == "allow")
                                    {
                                        Some(oid.to_owned())
                                    } else {
                                        None
                                    }
                                })
                            });

                        if auto_approve && baseline_block.is_none() {
                            if let Some(opt_id) = allow_option {
                                if let Some(tx) = tx {
                                    tx.send(Ok(StreamEvent::StatusDetail {
                                        detail: format!("Antigravity approved: {tool_title}"),
                                    }))
                                    .await
                                    .context("ACP stream closed")?;
                                }
                                json!({"jsonrpc":"2.0","id":id,"result":{"outcome":{"outcome":"selected","optionId":opt_id}}})
                            } else {
                                permission_declined = true;
                                if let Some(tx) = tx {
                                    tx.send(Ok(StreamEvent::StatusDetail {
                                        detail: format!(
                                            "Antigravity permission request declined for '{tool_title}' (no allow_once option advertised)."
                                        ),
                                    }))
                                    .await
                                    .context("ACP stream closed")?;
                                }
                                json!({"jsonrpc":"2.0","id":id,"result":{"outcome":{"outcome":"cancelled"}}})
                            }
                        } else {
                            permission_declined = true;
                            let reason = if let Some(blocked) = baseline_block {
                                format!("blocked by baseline policy: {blocked}")
                            } else {
                                "Configure approvals in ALPHA CODE permissions or official agy CLI settings"
                                    .to_string()
                            };
                            if let Some(tx) = tx {
                                tx.send(Ok(StreamEvent::StatusDetail {
                                    detail: format!(
                                        "Antigravity permission request declined for '{tool_title}'. {reason}"
                                    ),
                                }))
                                .await
                                .context("ACP stream closed")?;
                            }
                            json!({"jsonrpc":"2.0","id":id,"result":{"outcome":{"outcome":"cancelled"}}})
                        }
                    } else {
                        json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Client method not supported"}})
                    };
                    self.send(response).await?;
                } else if method == "session/update"
                    && session.is_some()
                    && (message["params"]["sessionId"].as_str() == session
                        || message["params"].get("sessionId").is_none())
                {
                    let update = &message["params"]["update"];
                    // ACP reports occupied context, not billable input/output tokens.
                    // Keep it separate from TokenUsage and account quota.
                    if update["sessionUpdate"] == "usage_update"
                        && let (Some(tx), Some(used), Some(size)) =
                            (tx, update["used"].as_u64(), update["size"].as_u64())
                    {
                        tx.send(Ok(StreamEvent::StatusDetail {
                            detail: format!("Antigravity context: {used}/{size} tokens"),
                        }))
                        .await
                        .context("ACP stream closed")?;
                    }
                    if update["sessionUpdate"] == "agent_thought_chunk" {
                        saw_thought = true;
                    }
                    if matches!(
                        update["sessionUpdate"].as_str(),
                        Some("tool_call" | "tool_call_update")
                    ) && let Some(tx) = tx
                    {
                        let id = update["toolCallId"].as_str();
                        let title = update["title"].as_str();
                        if update["sessionUpdate"] == "tool_call" {
                            tool_call_count = tool_call_count.saturating_add(1);
                        }
                        if let (Some(id), Some(title)) = (id, title) {
                            titles.insert(id.into(), title.into());
                        }
                        let title = title
                            .or_else(|| id.and_then(|id| titles.get(id).map(String::as_str)))
                            .or(id)
                            .unwrap_or("native tool");
                        let status = update["status"].as_str().unwrap_or("updated");
                        if status.eq_ignore_ascii_case("failed")
                            && !failed_tools.iter().any(|t| t == title)
                            && failed_tools.len() < 4
                        {
                            failed_tools.push(title.to_owned());
                        }
                        tx.send(Ok(StreamEvent::StatusDetail {
                            detail: format!("Antigravity: {title} ({status})"),
                        }))
                        .await
                        .context("ACP stream closed")?;
                    }
                    if matches!(
                        update["sessionUpdate"].as_str(),
                        Some("agent_message_chunk" | "agent_message" | "assistant_message" | "final_response")
                    ) && let Some(tx) = tx
                    {
                        if let Some(text) = extract_acp_update_text(update) {
                            if !text.is_empty() {
                                if !text.trim().is_empty() {
                                    emitted_text = true;
                                }
                                tx.send(Ok(StreamEvent::TextDelta(text)))
                                    .await
                                    .context("ACP stream closed")?;
                            }
                        }
                    }
                }
                continue;
            }
            ensure!(
                message.get("id") == Some(&json!(id)),
                "Unexpected ACP response id"
            );
            if let Some(error) = message.get("error") {
                let code = error["code"].as_i64();
                let detail: String = error["message"]
                    .as_str()
                    .unwrap_or("")
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(200)
                    .collect();
                if code == Some(503)
                    || error["data"]["status"].as_u64() == Some(503)
                    || error["data"]["code"].as_u64() == Some(503)
                    || detail
                        .split(|c: char| !c.is_ascii_alphanumeric())
                        .any(|word| word == "503")
                {
                    return Err(ServiceUnavailable.into());
                }
                if detail
                    .to_ascii_lowercase()
                    .contains("authentication required")
                {
                    anyhow::bail!(
                        "Antigravity is not signed in (ACP {method}: {detail}). Run `agy acp --login` (or /login antigravity) and resend"
                    );
                }
                if detail.is_empty() {
                    anyhow::bail!(
                        "ACP {method} failed (code {}). Check agy authentication and configuration",
                        code.map_or("unknown".into(), |c| c.to_string())
                    );
                }
                anyhow::bail!(
                    "ACP {method} failed: {detail} (code {}). Check agy authentication and configuration",
                    code.map_or("unknown".into(), |c| c.to_string())
                );
            }
            let result = message
                .get("result")
                .cloned()
                .context("ACP response omitted result")?;
            // Fallback: if no non-whitespace streaming text chunks arrived during `session/prompt`,
            // recover assistant text embedded directly in the RPC result envelope, or emit a clear
            // diagnostic status when the turn ended with genuinely zero visible text.
            if method == "session/prompt" && !emitted_text && let Some(tx) = tx {
                if let Some(fallback) = extract_acp_result_text(&result) {
                    if !fallback.trim().is_empty() {
                        emitted_text = true;
                        tx.send(Ok(StreamEvent::TextDelta(fallback)))
                            .await
                            .context("ACP stream closed")?;
                    }
                }
                if !emitted_text && !permission_declined {
                    let stop = result["stopReason"].as_str().unwrap_or("unknown");
                    let diag = if tool_call_count > 0 || saw_thought {
                        let fail_note = if failed_tools.is_empty() {
                            String::new()
                        } else {
                            format!(" (failed: {})", failed_tools.join(", "))
                        };
                        format!(
                            "Antigravity turn completed (stopReason={stop}) after {tool_call_count} tool call(s){fail_note} without emitting assistant text."
                        )
                    } else {
                        format!(
                            "Antigravity turn completed (stopReason={stop}) without emitting assistant text."
                        )
                    };
                    tx.send(Ok(StreamEvent::StatusDetail { detail: diag }))
                        .await
                        .context("ACP stream closed")?;
                }
            }
            return Ok(result);
        }
    }
}

/// Extract text safely across ACP `agent_message_chunk` / `agent_message` payload shapes.
fn extract_acp_update_text(update: &Value) -> Option<String> {
    let content = &update["content"];
    if content["type"] == "text" {
        if let Some(s) = content["text"].as_str() {
            return Some(s.to_owned());
        }
    }
    if let Some(s) = content.as_str() {
        return Some(s.to_owned());
    }
    if let Some(arr) = content.as_array() {
        let joined: String = arr
            .iter()
            .filter_map(|b| {
                if b["type"] == "text" {
                    b["text"].as_str()
                } else {
                    b.as_str()
                }
            })
            .collect::<Vec<_>>()
            .join("");
        if !joined.is_empty() {
            return Some(joined);
        }
    }
    update["text"].as_str().map(str::to_owned)
}

fn extract_acp_result_text(result: &Value) -> Option<String> {
    for key in ["text", "response", "output", "message", "finalMessage"] {
        if let Some(s) = result[key].as_str() {
            if !s.trim().is_empty() {
                return Some(s.to_owned());
            }
        }
        if let Some(nested) = extract_acp_update_text(&result[key]) {
            if !nested.trim().is_empty() {
                return Some(nested);
            }
        }
    }
    extract_acp_update_text(result)
}

/// Only public ACP identifiers and their exact scope are persisted, never credentials.
struct SessionMapping {
    path: std::path::PathBuf,
    scope: Value,
}
impl SessionMapping {
    fn new(
        dir: &std::path::Path,
        app: &str,
        cwd: &std::path::Path,
        executable: &std::path::Path,
    ) -> Result<Self> {
        let scope = json!({"appSessionId":app,"cwd":cwd.to_str().context("ACP cwd must be UTF-8")?,"executable":executable.to_str().context("ACP executable must be UTF-8")?});
        // Stable FNV-1a filename, not a security boundary. Verify the full scope on read
        // so even a hash collision fails closed rather than loading another context.
        let mut hash = 0xcbf29ce484222325u64;
        for byte in serde_json::to_vec(&scope)? {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3);
        }
        Ok(Self {
            path: dir.join(format!("{hash:016x}.json")),
            scope,
        })
    }
    fn read(&self) -> Result<Option<String>> {
        let bytes = match std::fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error).context("Read saved Antigravity ACP session mapping"),
        };
        // A malformed mapping must not silently turn into a fresh empty conversation.
        let value: Value = serde_json::from_slice(&bytes).context(
            "Invalid saved Antigravity ACP session mapping. Refusing to discard existing context",
        )?;
        ensure!(
            value["version"] == 1 && value["scope"] == self.scope,
            "Saved Antigravity ACP session scope mismatch. Refusing to load another conversation"
        );
        let session = value["sessionId"]
            .as_str()
            .filter(|s| !s.is_empty())
            .context("Saved Antigravity ACP session mapping omitted sessionId")?;
        Ok(Some(session.into()))
    }
    fn save(&self, session: &str) -> Result<()> {
        alpha_base::storage::write_json_secret(
            &self.path,
            &json!({"version":1,"scope":self.scope,"sessionId":session}),
        )
        .context("Persist Antigravity ACP session before sending prompt")
    }
}

#[cfg(test)]
mod extract_tests {
    use super::*;

    #[test]
    fn extracts_text_across_all_acp_message_shapes() {
        assert_eq!(
            extract_acp_update_text(&json!({"content":{"type":"text","text":"hello"}})).as_deref(),
            Some("hello")
        );
        assert_eq!(
            extract_acp_update_text(&json!({"content":"plain"})).as_deref(),
            Some("plain")
        );
        assert_eq!(
            extract_acp_update_text(&json!({"content":[{"type":"text","text":"a"},{"type":"text","text":"b"}]})).as_deref(),
            Some("ab")
        );
        assert_eq!(
            extract_acp_update_text(&json!({"text":"fallback"})).as_deref(),
            Some("fallback")
        );
        assert_eq!(
            extract_acp_result_text(&json!({"stopReason":"end_turn","response":"final answer"})).as_deref(),
            Some("final answer")
        );
    }

    #[tokio::test]
    async fn empty_turn_after_failed_tools_emits_diagnostic() {
        let bytes = concat!(
            "{\"jsonrpc\":\"2.0\",\"method\":\"session/update\",\"params\":{\"sessionId\":\"own\",\"update\":{\"sessionUpdate\":\"tool_call\",\"toolCallId\":\"t1\",\"title\":\"write_file index.html\",\"status\":\"failed\"}}}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"stopReason\":\"end_turn\"}}\n"
        );
        let mut output = Vec::new();
        let mut rpc = Rpc::new(bytes.as_bytes(), &mut output);
        let (tx, mut rx) = mpsc::channel(8);
        rpc.request("session/prompt", json!({}), Some("own"), Some(&tx))
            .await
            .unwrap();
        let mut details = Vec::new();
        while let Ok(Ok(ev)) = rx.try_recv() {
            if let StreamEvent::StatusDetail { detail } = ev {
                details.push(detail);
            }
        }
        assert!(details.iter().any(|d| d.contains("1 tool call(s)") && d.contains("failed: write_file index.html")), "{details:?}");
    }
}
