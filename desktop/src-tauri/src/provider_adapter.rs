//! Normalized streaming/non-streaming HTTP `ProviderAdapter` harness.
//!
//! Uses `reqwest::Response::chunk().await` so incremental SSE/NDJSON streaming
//! works without adding extra Cargo features or dependencies.
//!
//! Covers:
//! - OpenAI & OpenAI-compatible endpoints (OpenAI, DeepSeek, Mistral, OpenRouter,
//!   Groq, Together, Fireworks, Hugging Face Inference Providers, Z.AI GLM,
//!   NaraRouter, LM Studio, local servers, custom providers)
//! - Anthropic Messages API (`/v1/messages`)
//! - Google Gemini API (`streamGenerateContent?alt=sse`)
//! - Ollama native chat API (`/api/chat` NDJSON)

use crate::execution_types::{FinishReason, HarnessError};
use crate::logger::{log_event, redact_secrets};
use crate::provider_registry::ProviderRegistryEntry;
use alpha_agent_runtime::InterruptSignal;
use reqwest::header::{HeaderMap, RETRY_AFTER};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String, // "system" | "user" | "assistant" | "tool"
    pub content: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tool_calls: Vec<ToolCallRequest>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_name: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub parameters_schema: Value,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCallRequest {
    pub id: String,
    pub name: String,
    pub arguments: Value,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct TokenUsageDelta {
    pub input_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Clone, Debug)]
pub struct ModelRequest {
    pub model: String,
    pub system_prompt: Option<String>,
    pub messages: Vec<ChatMessage>,
    pub tools: Vec<ToolSpec>,
    pub temperature: Option<f32>,
    pub max_output_tokens: Option<u64>,
    pub stream: bool,
    pub timeout: Duration,
}

#[derive(Clone, Debug)]
pub struct ModelResponse {
    pub text: String,
    pub tool_calls: Vec<ToolCallRequest>,
    pub finish_reason: FinishReason,
    pub usage: TokenUsageDelta,
    #[allow(dead_code)]
    pub raw_finish_reason: Option<String>,
}

#[derive(Clone, Debug)]
pub struct AdapterCapabilities {
    pub streaming: bool,
    pub tool_calling: bool,
    #[allow(dead_code)]
    pub vision: bool,
    #[allow(dead_code)]
    pub structured_output: bool,
    #[allow(dead_code)]
    pub context_window: usize,
    #[allow(dead_code)]
    pub output_limit: usize,
}

pub type DeltaSink = Arc<dyn Fn(String) + Send + Sync>;

pub trait ProviderAdapter: Send + Sync {
    fn provider_id(&self) -> &str;
    #[allow(dead_code)]
    fn default_model(&self) -> &str;
    fn capabilities(&self) -> AdapterCapabilities;

    fn execute_turn<'a>(
        &'a self,
        request: &'a ModelRequest,
        cancel: &'a InterruptSignal,
        on_delta: DeltaSink,
    ) -> BoxFuture<'a, Result<ModelResponse, HarnessError>>;
}

pub fn build_http_adapter(
    entry: &ProviderRegistryEntry,
    api_key: Option<String>,
) -> Result<Arc<dyn ProviderAdapter>, HarnessError> {
    if !entry.local && api_key.as_deref().map(str::trim).unwrap_or("").is_empty() {
        return Err(HarnessError::AuthFailed {
            message: format!(
                "No API key configured for provider '{}' ({}). Save one in Settings -> Providers or set {}.",
                entry.name, entry.id, entry.env_var
            ),
        });
    }
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| HarnessError::Provider {
            message: format!("Failed to initialize HTTP client: {e}"),
        })?;
    let caps = AdapterCapabilities {
        streaming: entry.capabilities.streaming,
        tool_calling: entry.capabilities.tool_calling,
        vision: entry.capabilities.vision,
        structured_output: entry.capabilities.structured_output,
        context_window: entry.capabilities.context_window,
        output_limit: entry.capabilities.output_limit,
    };
    let protocol = entry.protocol.trim().to_ascii_lowercase();
    let adapter: Arc<dyn ProviderAdapter> = match protocol.as_str() {
        "anthropic_messages" => Arc::new(AnthropicAdapter {
            client,
            provider_id: entry.id.clone(),
            provider_name: entry.name.clone(),
            base_url: entry.base_url.trim_end_matches('/').to_string(),
            default_model: entry.default_model.clone(),
            api_key: api_key.unwrap_or_default(),
            capabilities: caps,
        }),
        "gemini_native" => Arc::new(GeminiAdapter {
            client,
            provider_id: entry.id.clone(),
            provider_name: entry.name.clone(),
            base_url: entry.base_url.trim_end_matches('/').to_string(),
            default_model: entry.default_model.clone(),
            api_key: api_key.unwrap_or_default(),
            capabilities: caps,
        }),
        "ollama_native" => Arc::new(OllamaAdapter {
            client,
            provider_id: entry.id.clone(),
            provider_name: entry.name.clone(),
            base_url: entry.base_url.trim_end_matches('/').to_string(),
            default_model: entry.default_model.clone(),
            capabilities: caps,
        }),
        _ => Arc::new(OpenAiCompatibleAdapter {
            client,
            provider_id: entry.id.clone(),
            provider_name: entry.name.clone(),
            base_url: entry.base_url.trim_end_matches('/').to_string(),
            default_model: entry.default_model.clone(),
            api_key,
            capabilities: caps,
            is_openrouter: entry.id == "openrouter",
            protocol: if protocol.is_empty() {
                "openai_compatible".to_string()
            } else {
                protocol
            },
        }),
    };
    Ok(adapter)
}

#[derive(Clone, Debug)]
pub struct ProviderErrorContext<'a> {
    pub provider_id: &'a str,
    pub provider_name: &'a str,
    pub protocol: &'a str,
    pub endpoint_url: &'a str,
    pub model_id: &'a str,
    pub request_id: Option<String>,
}

/// Strip userinfo and query strings before logging or displaying an endpoint URL.
pub fn safe_endpoint_path(raw_url: &str) -> String {
    let without_query = raw_url.split('?').next().unwrap_or(raw_url);
    let without_frag = without_query.split('#').next().unwrap_or(without_query);
    if let Some((scheme, rest)) = without_frag.split_once("://") {
        if let Some((_, host_and_path)) = rest.rsplit_once('@') {
            return format!("{scheme}://{host_and_path}");
        }
    }
    without_frag.to_string()
}

/// Normalize a provider base URL and append the exact protocol endpoint path without
/// creating duplicate `/v1/v1`, `/chat/completions/chat/completions`, or wrong-provider paths.
pub fn normalize_endpoint_url(
    base_url: &str,
    protocol: &str,
    op: &str,
    model: Option<&str>,
) -> Result<String, HarnessError> {
    let mut base = base_url
        .trim()
        .split('?')
        .next()
        .unwrap_or("")
        .split('#')
        .next()
        .unwrap_or("")
        .trim_end_matches('/')
        .to_string();

    if !(base.starts_with("http://") || base.starts_with("https://")) {
        return Err(HarnessError::InvalidRequest {
            message: format!(
                "Invalid provider base URL '{}': must start with http:// or https://.",
                safe_endpoint_path(&base)
            ),
        });
    }

    for suffix in [
        "/chat/completions",
        "/responses",
        "/messages",
        "/models",
        "/api/chat",
        "/api/tags",
    ] {
        if base.to_ascii_lowercase().ends_with(suffix) {
            let keep = base.len() - suffix.len();
            base.truncate(keep);
            base = base.trim_end_matches('/').to_string();
        }
    }

    while base.to_ascii_lowercase().ends_with("/v1/v1") {
        let keep = base.len() - 3;
        base.truncate(keep);
    }

    let proto = protocol.trim().to_ascii_lowercase();
    let url = match (proto.as_str(), op) {
        ("ollama_native", "models") => {
            if base.to_ascii_lowercase().ends_with("/v1") {
                base.truncate(base.len() - 3);
            }
            format!("{}/api/tags", base.trim_end_matches('/'))
        }
        ("ollama_native", _) => {
            if base.to_ascii_lowercase().ends_with("/v1") {
                base.truncate(base.len() - 3);
            }
            format!("{}/api/chat", base.trim_end_matches('/'))
        }
        ("anthropic_messages", "models") => format!("{base}/models"),
        ("anthropic_messages", _) => format!("{base}/messages"),
        ("gemini_native", "models") => format!("{base}/models"),
        ("gemini_native", _) => {
            let m = model.unwrap_or("").trim();
            if m.is_empty() {
                return Err(HarnessError::InvalidRequest {
                    message: "Gemini model ID cannot be empty.".to_string(),
                });
            }
            let clean_model = m.strip_prefix("models/").unwrap_or(m);
            format!("{base}/models/{clean_model}:streamGenerateContent?alt=sse")
        }
        ("openai_responses", "models") => format!("{base}/models"),
        ("openai_responses", _) => format!("{base}/responses"),
        (_, "models") => format!("{base}/models"),
        _ => format!("{base}/chat/completions"),
    };
    Ok(url)
}

pub fn extract_request_id(headers: &HeaderMap, body: &str) -> Option<String> {
    for hdr in ["x-request-id", "request-id", "anthropic-request-id", "cf-ray"] {
        if let Some(v) = headers.get(hdr).and_then(|v| v.to_str().ok()) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.chars().take(80).collect());
            }
        }
    }
    if let Ok(val) = serde_json::from_str::<Value>(body) {
        if let Some(rid) = val
            .pointer("/error/request_id")
            .or_else(|| val.get("request_id"))
            .and_then(Value::as_str)
        {
            return Some(rid.chars().take(80).collect());
        }
    }
    None
}

pub fn extract_provider_error_code(body: &str) -> Option<String> {
    let val = serde_json::from_str::<Value>(body).ok()?;
    let code = val
        .pointer("/error/code")
        .or_else(|| val.pointer("/error/type"))
        .or_else(|| val.get("code"))?;
    if let Some(s) = code.as_str() {
        Some(s.chars().take(64).collect())
    } else if let Some(n) = code.as_i64() {
        Some(n.to_string())
    } else {
        None
    }
}

fn log_provider_request(
    level: &str,
    provider_id: &str,
    model_id: &str,
    endpoint_url: &str,
    http_status: Option<u16>,
    request_id: Option<&str>,
    duration_ms: u64,
    category: &str,
) {
    let safe_url = safe_endpoint_path(endpoint_url);
    log_event(
        level,
        &format!(
            "provider_req provider_id={provider_id} model_id={model_id} endpoint={safe_url} status={} request_id={} duration_ms={duration_ms} category={category}",
            http_status.map(|c| c.to_string()).unwrap_or_else(|| "none".to_string()),
            request_id.unwrap_or("none"),
        ),
    );
}

pub fn classify_http_status_ctx(
    status: reqwest::StatusCode,
    retry_after_ms: Option<u64>,
    body: &str,
    ctx: &ProviderErrorContext<'_>,
) -> HarnessError {
    let code = status.as_u16();
    let clean = redact_secrets(body);
    let snippet: String = clean.chars().take(320).collect();
    let err_code = extract_provider_error_code(&clean);
    let safe_url = safe_endpoint_path(ctx.endpoint_url);
    let meta = format!(
        "provider='{}' ({}) model='{}' endpoint='{}' http={}{}{}",
        ctx.provider_name,
        ctx.provider_id,
        ctx.model_id,
        safe_url,
        code,
        err_code
            .as_deref()
            .map(|c| format!(" code={c}"))
            .unwrap_or_default(),
        ctx.request_id
            .as_deref()
            .map(|r| format!(" request_id={r}"))
            .unwrap_or_default(),
    );

    if code == 429 {
        return HarnessError::RateLimited {
            message: format!("Rate limit or quota exceeded [{meta}]. Check plan limits or credits. {snippet}"),
            retry_after_ms,
        };
    }
    if code == 401 {
        return HarnessError::AuthFailed {
            message: format!(
                "Authentication failed [{meta}]. Verify or replace the API key for '{}'. {snippet}",
                ctx.provider_name
            ),
        };
    }
    if code == 403 {
        return HarnessError::AuthFailed {
            message: format!(
                "Access forbidden [{meta}]. Your key may lack permission or access to model '{}'. {snippet}",
                ctx.model_id
            ),
        };
    }
    if code == 404 {
        let lower = clean.to_ascii_lowercase();
        let hint = if lower.contains("model")
            || lower.contains("does not exist")
            || (lower.contains("not found") && !lower.contains("route") && !lower.contains("endpoint"))
        {
            format!(
                "Model '{}' was not found on '{}' (it may belong to another provider, require a different API protocol, or be deprecated). Run Discover Models and select an exact model_id returned by this provider.",
                ctx.model_id, ctx.provider_name
            )
        } else {
            format!(
                "Endpoint path '{}' was not found on '{}' (protocol={}). Check Base URL and protocol configuration.",
                safe_url, ctx.provider_name, ctx.protocol
            )
        };
        return HarnessError::InvalidRequest {
            message: format!("HTTP 404 [{meta}]. {hint} {snippet}"),
        };
    }
    if code == 408 {
        return HarnessError::Timeout {
            message: format!("Provider request timeout [{meta}]. Retry or switch to a faster model. {snippet}"),
        };
    }
    if code == 400 || code == 413 || code == 422 {
        let lower = clean.to_ascii_lowercase();
        if lower.contains("context_length")
            || lower.contains("context length")
            || lower.contains("too many tokens")
            || lower.contains("maximum context")
        {
            return HarnessError::ContextLengthExceeded {
                message: format!("Model context length exceeded [{meta}]. Start a new chat or shorten input. {snippet}"),
            };
        }
        return HarnessError::InvalidRequest {
            message: format!("Invalid request or unsupported parameters [{meta}]. {snippet}"),
        };
    }
    if matches!(code, 500 | 502 | 503 | 504 | 529) {
        return HarnessError::TransientHttp {
            status: code,
            message: format!(
                "{} [{meta}]. Provider or upstream gateway temporarily unavailable. {snippet}",
                if code == 500 { "Provider internal error" } else { "Upstream gateway error" }
            ),
        };
    }
    HarnessError::Provider {
        message: format!("Provider error [{meta}]. {snippet}"),
    }
}

fn parse_retry_after_ms(headers: &reqwest::header::HeaderMap) -> Option<u64> {
    let raw = headers.get(RETRY_AFTER)?.to_str().ok()?.trim();
    raw.parse::<u64>().ok().map(|secs| secs.saturating_mul(1000))
}

fn classify_reqwest_error(e: reqwest::Error) -> HarnessError {
    let msg = redact_secrets(&e.to_string());
    if e.is_timeout() {
        HarnessError::Timeout {
            message: format!("Model request timed out: {msg}"),
        }
    } else if e.is_connect() || e.is_request() {
        HarnessError::Network {
            message: format!("Network connection error: {msg}"),
        }
    } else {
        HarnessError::StreamDropped {
            message: format!("Stream interrupted: {msg}"),
        }
    }
}

async fn send_cancellable(
    req: reqwest::RequestBuilder,
    timeout: Duration,
    cancel: &InterruptSignal,
) -> Result<reqwest::Response, HarnessError> {
    if cancel.is_set() {
        return Err(HarnessError::Cancelled);
    }
    let sleep = tokio::time::sleep(timeout);
    tokio::pin!(sleep);
    tokio::select! {
        biased;
        _ = cancel.notified() => Err(HarnessError::Cancelled),
        _ = &mut sleep => Err(HarnessError::Timeout {
            message: format!("Model request timed out after {}ms", timeout.as_millis()),
        }),
        res = req.send() => res.map_err(classify_reqwest_error),
    }
}

async fn next_chunk_cancellable(
    resp: &mut reqwest::Response,
    deadline: tokio::time::Instant,
    cancel: &InterruptSignal,
) -> Result<Option<Vec<u8>>, HarnessError> {
    if cancel.is_set() {
        return Err(HarnessError::Cancelled);
    }
    let now = tokio::time::Instant::now();
    if now >= deadline {
        return Err(HarnessError::Timeout {
            message: "Model stream timed out before completing.".to_string(),
        });
    }
    let sleep = tokio::time::sleep_until(deadline);
    tokio::pin!(sleep);
    tokio::select! {
        biased;
        _ = cancel.notified() => Err(HarnessError::Cancelled),
        _ = &mut sleep => Err(HarnessError::Timeout {
            message: "Model stream timed out before completing.".to_string(),
        }),
        chunk = resp.chunk() => match chunk {
            Ok(Some(bytes)) => Ok(Some(bytes.to_vec())),
            Ok(None) => Ok(None),
            Err(e) => Err(classify_reqwest_error(e)),
        }
    }
}

/// Read complete JSON body safely respecting cancellation and timeout.
async fn read_body_cancellable(
    mut resp: reqwest::Response,
    deadline: tokio::time::Instant,
    cancel: &InterruptSignal,
) -> Result<String, HarnessError> {
    let mut buf = Vec::new();
    while let Some(chunk) = next_chunk_cancellable(&mut resp, deadline, cancel).await? {
        if buf.len().saturating_add(chunk.len()) > 16 * 1024 * 1024 {
            return Err(HarnessError::Provider {
                message: "Provider response exceeded 16 MB safety cap.".to_string(),
            });
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

// =====================================================================
// OpenAI-Compatible Adapter
// =====================================================================

pub struct OpenAiCompatibleAdapter {
    pub client: reqwest::Client,
    pub provider_id: String,
    pub provider_name: String,
    pub base_url: String,
    pub default_model: String,
    pub api_key: Option<String>,
    pub capabilities: AdapterCapabilities,
    pub is_openrouter: bool,
    pub protocol: String,
}

impl ProviderAdapter for OpenAiCompatibleAdapter {
    fn provider_id(&self) -> &str {
        &self.provider_id
    }

    fn default_model(&self) -> &str {
        &self.default_model
    }

    fn capabilities(&self) -> AdapterCapabilities {
        self.capabilities.clone()
    }

    fn execute_turn<'a>(
        &'a self,
        request: &'a ModelRequest,
        cancel: &'a InterruptSignal,
        on_delta: DeltaSink,
    ) -> BoxFuture<'a, Result<ModelResponse, HarnessError>> {
        Box::pin(async move {
            let started = Instant::now();
            let deadline = tokio::time::Instant::now() + request.timeout;
            let model = if request.model.trim().is_empty() {
                self.default_model.clone()
            } else {
                request.model.trim().to_string()
            };
            let url = normalize_endpoint_url(&self.base_url, &self.protocol, "chat", Some(&model))?;

            let mut messages = Vec::new();
            if let Some(sys) = request.system_prompt.as_deref().filter(|s| !s.trim().is_empty()) {
                messages.push(json!({ "role": "system", "content": sys }));
            }
            for m in &request.messages {
                if m.role == "tool" {
                    messages.push(json!({
                        "role": "tool",
                        "tool_call_id": m.tool_call_id.clone().unwrap_or_else(|| "call_0".to_string()),
                        "content": m.content,
                    }));
                } else if m.role == "assistant" && !m.tool_calls.is_empty() {
                    let tcs: Vec<Value> = m
                        .tool_calls
                        .iter()
                        .map(|tc| {
                            json!({
                                "id": tc.id,
                                "type": "function",
                                "function": {
                                    "name": tc.name,
                                    "arguments": serde_json::to_string(&tc.arguments).unwrap_or_else(|_| "{}".to_string()),
                                }
                            })
                        })
                        .collect();
                    let mut obj = json!({
                        "role": "assistant",
                        "tool_calls": tcs,
                    });
                    if !m.content.is_empty() {
                        obj["content"] = Value::String(m.content.clone());
                    } else {
                        obj["content"] = Value::Null;
                    }
                    messages.push(obj);
                } else {
                    messages.push(json!({ "role": m.role, "content": m.content }));
                }
            }

            let use_stream = request.stream && self.capabilities.streaming;
            let mut body = json!({
                "model": model,
                "messages": messages,
                "stream": use_stream,
            });
            if let Some(temp) = request.temperature {
                body["temperature"] = json!(temp);
            }
            if let Some(max_tok) = request.max_output_tokens {
                body["max_tokens"] = json!(max_tok);
            }
            if self.capabilities.tool_calling && !request.tools.is_empty() {
                let tools_json: Vec<Value> = request
                    .tools
                    .iter()
                    .map(|t| {
                        json!({
                            "type": "function",
                            "function": {
                                "name": t.name,
                                "description": t.description,
                                "parameters": t.parameters_schema,
                            }
                        })
                    })
                    .collect();
                body["tools"] = Value::Array(tools_json);
            }

            let mut req = self.client.post(&url).json(&body);
            if let Some(key) = self.api_key.as_deref().filter(|k| !k.trim().is_empty()) {
                req = req.bearer_auth(key);
            }
            if self.is_openrouter {
                req = req
                    .header("HTTP-Referer", "https://github.com/gokulrajmisox/alpha-code")
                    .header("X-Title", "ALPHA CODE Desktop");
            }

            let mut resp = send_cancellable(req, request.timeout, cancel).await?;
            let status = resp.status();
            let req_id_hdr = extract_request_id(resp.headers(), "");
            if !status.is_success() {
                let retry_after = parse_retry_after_ms(resp.headers());
                let err_body = read_body_cancellable(resp, deadline, cancel).await.unwrap_or_default();
                let rid = req_id_hdr.or_else(|| extract_request_id(&HeaderMap::new(), &err_body));
                log_provider_request(
                    "WARN",
                    &self.provider_id,
                    &model,
                    &url,
                    Some(status.as_u16()),
                    rid.as_deref(),
                    started.elapsed().as_millis() as u64,
                    "http_error",
                );
                return Err(classify_http_status_ctx(
                    status,
                    retry_after,
                    &err_body,
                    &ProviderErrorContext {
                        provider_id: &self.provider_id,
                        provider_name: &self.provider_name,
                        protocol: &self.protocol,
                        endpoint_url: &url,
                        model_id: &model,
                        request_id: rid,
                    },
                ));
            }
            log_provider_request(
                "INFO",
                &self.provider_id,
                &model,
                &url,
                Some(status.as_u16()),
                req_id_hdr.as_deref(),
                started.elapsed().as_millis() as u64,
                "ok",
            );

            let content_type = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_ascii_lowercase();

            if !use_stream || content_type.contains("application/json") {
                let raw = read_body_cancellable(resp, deadline, cancel).await?;
                return parse_openai_json_response(&raw);
            }

            // Incremental SSE parser over response chunks.
            let mut text = String::new();
            let mut usage = TokenUsageDelta::default();
            let mut raw_finish: Option<String> = None;
            let mut saw_done = false;
            let mut tool_acc: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
            let mut line_buf = String::new();

            while let Some(chunk) = next_chunk_cancellable(&mut resp, deadline, cancel).await? {
                line_buf.push_str(&String::from_utf8_lossy(&chunk));
                while let Some(nl_idx) = line_buf.find('\n') {
                    let line = line_buf[..nl_idx].trim_end_matches('\r').to_string();
                    line_buf.drain(..=nl_idx);
                    if let Some(err) = process_openai_sse_line(
                        &line,
                        &mut text,
                        &mut usage,
                        &mut raw_finish,
                        &mut saw_done,
                        &mut tool_acc,
                        &on_delta,
                    ) {
                        return Err(err);
                    }
                    if saw_done {
                        break;
                    }
                }
                if saw_done {
                    break;
                }
            }
            if !saw_done && !line_buf.trim().is_empty() {
                if let Some(err) = process_openai_sse_line(
                    line_buf.trim(),
                    &mut text,
                    &mut usage,
                    &mut raw_finish,
                    &mut saw_done,
                    &mut tool_acc,
                    &on_delta,
                ) {
                    return Err(err);
                }
            }

            if !saw_done && raw_finish.is_none() {
                return Err(HarnessError::StreamDropped {
                    message: "Provider SSE stream closed unexpectedly before finish_reason or [DONE].".to_string(),
                });
            }

            let tool_calls = finalize_openai_tool_calls(tool_acc)?;
            let mut finish_reason = FinishReason::normalize(raw_finish.as_deref());
            if matches!(finish_reason, FinishReason::Incomplete) && saw_done {
                finish_reason = if tool_calls.is_empty() {
                    FinishReason::Stop
                } else {
                    FinishReason::ToolCalls
                };
            }

            Ok(ModelResponse {
                text,
                tool_calls,
                finish_reason,
                usage,
                raw_finish_reason: raw_finish,
            })
        })
    }
}

fn process_openai_sse_line(
    line: &str,
    text: &mut String,
    usage: &mut TokenUsageDelta,
    raw_finish: &mut Option<String>,
    saw_done: &mut bool,
    tool_acc: &mut BTreeMap<usize, (String, String, String)>,
    on_delta: &DeltaSink,
) -> Option<HarnessError> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with(':') {
        return None;
    }
    let Some(data) = trimmed.strip_prefix("data:") else {
        return None;
    };
    let payload = data.trim();
    if payload == "[DONE]" {
        *saw_done = true;
        return None;
    }
    let val: Value = match serde_json::from_str(payload) {
        Ok(v) => v,
        Err(_) => return None, // tolerate heartbeat/comment JSON fragments
    };
    if let Some(err_obj) = val.get("error") {
        let msg = err_obj
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("Provider stream error");
        return Some(HarnessError::Provider {
            message: redact_secrets(msg),
        });
    }
    if let Some(u) = val.get("usage") {
        if let Some(p) = u.get("prompt_tokens").and_then(Value::as_u64) {
            usage.input_tokens = p;
        }
        if let Some(c) = u.get("completion_tokens").and_then(Value::as_u64) {
            usage.output_tokens = c;
        }
    }
    if let Some(choices) = val.get("choices").and_then(Value::as_array) {
        if let Some(choice) = choices.first() {
            if let Some(fr) = choice.get("finish_reason").and_then(Value::as_str) {
                if !fr.trim().is_empty() {
                    *raw_finish = Some(fr.to_string());
                }
            }
            if let Some(delta) = choice.get("delta") {
                if let Some(content) = delta.get("content").and_then(Value::as_str) {
                    if !content.is_empty() {
                        text.push_str(content);
                        on_delta(content.to_string());
                    }
                }
                if let Some(tcs) = delta.get("tool_calls").and_then(Value::as_array) {
                    for tc in tcs {
                        let idx = tc.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                        let entry = tool_acc.entry(idx).or_insert_with(|| {
                            (format!("call_{idx}"), String::new(), String::new())
                        });
                        if let Some(id) = tc.get("id").and_then(Value::as_str) {
                            if !id.is_empty() {
                                entry.0 = id.to_string();
                            }
                        }
                        if let Some(f) = tc.get("function") {
                            if let Some(name) = f.get("name").and_then(Value::as_str) {
                                entry.1.push_str(name);
                            }
                            if let Some(args) = f.get("arguments").and_then(Value::as_str) {
                                entry.2.push_str(args);
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

fn finalize_openai_tool_calls(
    acc: BTreeMap<usize, (String, String, String)>,
) -> Result<Vec<ToolCallRequest>, HarnessError> {
    let mut out = Vec::with_capacity(acc.len());
    for (_, (id, name, raw_args)) in acc {
        if name.trim().is_empty() {
            return Err(HarnessError::MalformedToolCall {
                message: format!("Model returned tool call '{id}' with an empty tool name."),
            });
        }
        let parsed = if raw_args.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str::<Value>(&raw_args).map_err(|e| HarnessError::MalformedToolCall {
                message: format!("Malformed JSON arguments for tool '{name}': {e}"),
            })?
        };
        if !parsed.is_object() {
            return Err(HarnessError::MalformedToolCall {
                message: format!("Tool '{name}' arguments must be a JSON object."),
            });
        }
        out.push(ToolCallRequest {
            id,
            name,
            arguments: parsed,
        });
    }
    Ok(out)
}

fn parse_openai_json_response(raw: &str) -> Result<ModelResponse, HarnessError> {
    let val: Value = serde_json::from_str(raw).map_err(|e| HarnessError::Provider {
        message: format!("Invalid JSON response from provider: {e}"),
    })?;
    if let Some(err) = val.get("error") {
        let msg = err
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("Provider error");
        return Err(HarnessError::Provider {
            message: redact_secrets(msg),
        });
    }
    let choice = val
        .get("choices")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .ok_or_else(|| HarnessError::EmptyOutput {
            message: "Provider response contained no choices.".to_string(),
        })?;
    let raw_finish = choice
        .get("finish_reason")
        .and_then(Value::as_str)
        .map(str::to_string);
    let message = choice.get("message").unwrap_or(&Value::Null);
    let text = message
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let mut tool_calls = Vec::new();
    if let Some(arr) = message.get("tool_calls").and_then(Value::as_array) {
        for (i, tc) in arr.iter().enumerate() {
            let id = tc
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let func = tc.get("function").unwrap_or(&Value::Null);
            let name = func
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if name.is_empty() {
                return Err(HarnessError::MalformedToolCall {
                    message: "Model returned tool call with empty name.".to_string(),
                });
            }
            let args_val = func.get("arguments").unwrap_or(&Value::Null);
            let arguments = match args_val {
                Value::String(s) if s.trim().is_empty() => json!({}),
                Value::String(s) => serde_json::from_str::<Value>(s).map_err(|e| {
                    HarnessError::MalformedToolCall {
                        message: format!("Malformed JSON arguments for tool '{name}': {e}"),
                    }
                })?,
                Value::Object(_) => args_val.clone(),
                Value::Null => json!({}),
                _ => {
                    return Err(HarnessError::MalformedToolCall {
                        message: format!("Tool '{name}' arguments must be a JSON object."),
                    });
                }
            };
            tool_calls.push(ToolCallRequest {
                id: if id.is_empty() { format!("call_{i}") } else { id },
                name,
                arguments,
            });
        }
    }
    let usage = TokenUsageDelta {
        input_tokens: val
            .get("usage")
            .and_then(|u| u.get("prompt_tokens"))
            .and_then(Value::as_u64)
            .unwrap_or(0),
        output_tokens: val
            .get("usage")
            .and_then(|u| u.get("completion_tokens"))
            .and_then(Value::as_u64)
            .unwrap_or(0),
    };
    let finish_reason = FinishReason::normalize(raw_finish.as_deref());
    Ok(ModelResponse {
        text,
        tool_calls,
        finish_reason,
        usage,
        raw_finish_reason: raw_finish,
    })
}

// =====================================================================
// Anthropic Native Messages Adapter
// =====================================================================

pub struct AnthropicAdapter {
    pub client: reqwest::Client,
    pub provider_id: String,
    pub provider_name: String,
    pub base_url: String,
    pub default_model: String,
    pub api_key: String,
    pub capabilities: AdapterCapabilities,
}

impl ProviderAdapter for AnthropicAdapter {
    fn provider_id(&self) -> &str {
        &self.provider_id
    }

    fn default_model(&self) -> &str {
        &self.default_model
    }

    fn capabilities(&self) -> AdapterCapabilities {
        self.capabilities.clone()
    }

    fn execute_turn<'a>(
        &'a self,
        request: &'a ModelRequest,
        cancel: &'a InterruptSignal,
        on_delta: DeltaSink,
    ) -> BoxFuture<'a, Result<ModelResponse, HarnessError>> {
        Box::pin(async move {
            let started = Instant::now();
            let deadline = tokio::time::Instant::now() + request.timeout;
            let model = if request.model.trim().is_empty() {
                self.default_model.clone()
            } else {
                request.model.trim().to_string()
            };
            let url = normalize_endpoint_url(&self.base_url, "anthropic_messages", "chat", Some(&model))?;
            let messages: Vec<Value> = request
                .messages
                .iter()
                .map(|m| {
                    if m.role == "tool" {
                        json!({
                            "role": "user",
                            "content": [{
                                "type": "tool_result",
                                "tool_use_id": m.tool_call_id.clone().unwrap_or_else(|| "tool_0".to_string()),
                                "content": m.content,
                            }]
                        })
                    } else if m.role == "assistant" && !m.tool_calls.is_empty() {
                        let mut blocks = Vec::new();
                        if !m.content.is_empty() {
                            blocks.push(json!({ "type": "text", "text": m.content }));
                        }
                        for tc in &m.tool_calls {
                            blocks.push(json!({
                                "type": "tool_use",
                                "id": tc.id,
                                "name": tc.name,
                                "input": tc.arguments,
                            }));
                        }
                        json!({ "role": "assistant", "content": blocks })
                    } else {
                        json!({ "role": m.role, "content": m.content })
                    }
                })
                .collect();

            let mut body = json!({
                "model": model,
                "max_tokens": request.max_output_tokens.unwrap_or(4096),
                "messages": messages,
                "stream": request.stream && self.capabilities.streaming,
            });
            if let Some(sys) = request.system_prompt.as_deref().filter(|s| !s.trim().is_empty()) {
                body["system"] = Value::String(sys.to_string());
            }
            if let Some(temp) = request.temperature {
                body["temperature"] = json!(temp);
            }
            if self.capabilities.tool_calling && !request.tools.is_empty() {
                body["tools"] = Value::Array(
                    request
                        .tools
                        .iter()
                        .map(|t| {
                            json!({
                                "name": t.name,
                                "description": t.description,
                                "input_schema": t.parameters_schema,
                            })
                        })
                        .collect(),
                );
            }

            let req = self
                .client
                .post(&url)
                .header("x-api-key", &self.api_key)
                .header("anthropic-version", "2023-06-01")
                .json(&body);

            let mut resp = send_cancellable(req, request.timeout, cancel).await?;
            let status = resp.status();
            let req_id_hdr = extract_request_id(resp.headers(), "");
            if !status.is_success() {
                let retry_after = parse_retry_after_ms(resp.headers());
                let err_body = read_body_cancellable(resp, deadline, cancel).await.unwrap_or_default();
                let rid = req_id_hdr.or_else(|| extract_request_id(&HeaderMap::new(), &err_body));
                log_provider_request(
                    "WARN",
                    &self.provider_id,
                    &model,
                    &url,
                    Some(status.as_u16()),
                    rid.as_deref(),
                    started.elapsed().as_millis() as u64,
                    "http_error",
                );
                return Err(classify_http_status_ctx(
                    status,
                    retry_after,
                    &err_body,
                    &ProviderErrorContext {
                        provider_id: &self.provider_id,
                        provider_name: &self.provider_name,
                        protocol: "anthropic_messages",
                        endpoint_url: &url,
                        model_id: &model,
                        request_id: rid,
                    },
                ));
            }
            log_provider_request(
                "INFO",
                &self.provider_id,
                &model,
                &url,
                Some(status.as_u16()),
                req_id_hdr.as_deref(),
                started.elapsed().as_millis() as u64,
                "ok",
            );

            let content_type = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !request.stream || content_type.contains("application/json") {
                let raw = read_body_cancellable(resp, deadline, cancel).await?;
                let val: Value = serde_json::from_str(&raw).map_err(|e| HarnessError::Provider {
                    message: format!("Invalid Anthropic JSON response: {e}"),
                })?;
                let mut text = String::new();
                let mut tool_calls = Vec::new();
                if let Some(blocks) = val.get("content").and_then(Value::as_array) {
                    for b in blocks {
                        match b.get("type").and_then(Value::as_str) {
                            Some("text") => {
                                if let Some(t) = b.get("text").and_then(Value::as_str) {
                                    text.push_str(t);
                                }
                            }
                            Some("tool_use") => {
                                let id = b.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                                let name = b.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                                let input = b.get("input").cloned().unwrap_or_else(|| json!({}));
                                if !name.is_empty() {
                                    tool_calls.push(ToolCallRequest { id, name, arguments: input });
                                }
                            }
                            _ => {}
                        }
                    }
                }
                let raw_finish = val.get("stop_reason").and_then(Value::as_str).map(str::to_string);
                let usage = TokenUsageDelta {
                    input_tokens: val.get("usage").and_then(|u| u.get("input_tokens")).and_then(Value::as_u64).unwrap_or(0),
                    output_tokens: val.get("usage").and_then(|u| u.get("output_tokens")).and_then(Value::as_u64).unwrap_or(0),
                };
                return Ok(ModelResponse {
                    text,
                    tool_calls,
                    finish_reason: FinishReason::normalize(raw_finish.as_deref()),
                    usage,
                    raw_finish_reason: raw_finish,
                });
            }

            let mut text = String::new();
            let mut usage = TokenUsageDelta::default();
            let mut raw_finish: Option<String> = None;
            let mut saw_stop = false;
            let mut tool_acc: BTreeMap<usize, (String, String, String)> = BTreeMap::new();
            let mut line_buf = String::new();

            while let Some(chunk) = next_chunk_cancellable(&mut resp, deadline, cancel).await? {
                line_buf.push_str(&String::from_utf8_lossy(&chunk));
                while let Some(nl) = line_buf.find('\n') {
                    let line = line_buf[..nl].trim_end_matches('\r').to_string();
                    line_buf.drain(..=nl);
                    let Some(data) = line.trim().strip_prefix("data:") else { continue };
                    let Ok(val) = serde_json::from_str::<Value>(data.trim()) else { continue };
                    match val.get("type").and_then(Value::as_str) {
                        Some("message_start") => {
                            if let Some(u) = val.get("message").and_then(|m| m.get("usage")) {
                                usage.input_tokens = u.get("input_tokens").and_then(Value::as_u64).unwrap_or(0);
                            }
                        }
                        Some("content_block_start") => {
                            let idx = val.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                            if let Some(cb) = val.get("content_block") {
                                if cb.get("type").and_then(Value::as_str) == Some("tool_use") {
                                    let id = cb.get("id").and_then(Value::as_str).unwrap_or("").to_string();
                                    let name = cb.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                                    tool_acc.insert(idx, (id, name, String::new()));
                                }
                            }
                        }
                        Some("content_block_delta") => {
                            let idx = val.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                            if let Some(delta) = val.get("delta") {
                                match delta.get("type").and_then(Value::as_str) {
                                    Some("text_delta") => {
                                        if let Some(t) = delta.get("text").and_then(Value::as_str) {
                                            text.push_str(t);
                                            on_delta(t.to_string());
                                        }
                                    }
                                    Some("input_json_delta") => {
                                        if let Some(p) = delta.get("partial_json").and_then(Value::as_str) {
                                            if let Some(entry) = tool_acc.get_mut(&idx) {
                                                entry.2.push_str(p);
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        Some("message_delta") => {
                            if let Some(r) = val.get("delta").and_then(|d| d.get("stop_reason")).and_then(Value::as_str) {
                                raw_finish = Some(r.to_string());
                            }
                            if let Some(o) = val.get("usage").and_then(|u| u.get("output_tokens")).and_then(Value::as_u64) {
                                usage.output_tokens = o;
                            }
                        }
                        Some("message_stop") => saw_stop = true,
                        Some("error") => {
                            let msg = val.get("error").and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or("Anthropic stream error");
                            return Err(HarnessError::Provider { message: redact_secrets(msg) });
                        }
                        _ => {}
                    }
                }
            }

            if !saw_stop && raw_finish.is_none() {
                return Err(HarnessError::StreamDropped {
                    message: "Anthropic SSE stream closed unexpectedly before message_stop.".to_string(),
                });
            }
            let tool_calls = finalize_openai_tool_calls(tool_acc)?;
            Ok(ModelResponse {
                text,
                tool_calls,
                finish_reason: FinishReason::normalize(raw_finish.as_deref()),
                usage,
                raw_finish_reason: raw_finish,
            })
        })
    }
}

// =====================================================================
// Google Gemini Native Adapter
// =====================================================================

pub struct GeminiAdapter {
    pub client: reqwest::Client,
    pub provider_id: String,
    pub provider_name: String,
    pub base_url: String,
    pub default_model: String,
    pub api_key: String,
    pub capabilities: AdapterCapabilities,
}

impl ProviderAdapter for GeminiAdapter {
    fn provider_id(&self) -> &str {
        &self.provider_id
    }

    fn default_model(&self) -> &str {
        &self.default_model
    }

    fn capabilities(&self) -> AdapterCapabilities {
        self.capabilities.clone()
    }

    fn execute_turn<'a>(
        &'a self,
        request: &'a ModelRequest,
        cancel: &'a InterruptSignal,
        on_delta: DeltaSink,
    ) -> BoxFuture<'a, Result<ModelResponse, HarnessError>> {
        Box::pin(async move {
            let started = Instant::now();
            let deadline = tokio::time::Instant::now() + request.timeout;
            let model = if request.model.trim().is_empty() {
                self.default_model.clone()
            } else {
                request.model.trim().to_string()
            };
            let url = normalize_endpoint_url(&self.base_url, "gemini_native", "chat", Some(&model))?;
            let contents: Vec<Value> = request
                .messages
                .iter()
                .map(|m| {
                    let role = match m.role.as_str() {
                        "assistant" => "model",
                        _ => "user",
                    };
                    if m.role == "tool" {
                        json!({
                            "role": "user",
                            "parts": [{
                                "functionResponse": {
                                    "name": m.tool_name.clone().unwrap_or_else(|| "tool".to_string()),
                                    "response": { "result": m.content }
                                }
                            }]
                        })
                    } else if !m.tool_calls.is_empty() {
                        let mut parts = Vec::new();
                        if !m.content.is_empty() {
                            parts.push(json!({ "text": m.content }));
                        }
                        for tc in &m.tool_calls {
                            parts.push(json!({
                                "functionCall": { "name": tc.name, "args": tc.arguments }
                            }));
                        }
                        json!({ "role": "model", "parts": parts })
                    } else {
                        json!({ "role": role, "parts": [{ "text": m.content }] })
                    }
                })
                .collect();

            let mut body = json!({ "contents": contents });
            if let Some(sys) = request.system_prompt.as_deref().filter(|s| !s.trim().is_empty()) {
                body["systemInstruction"] = json!({ "parts": [{ "text": sys }] });
            }
            if self.capabilities.tool_calling && !request.tools.is_empty() {
                body["tools"] = json!([{
                    "functionDeclarations": request.tools.iter().map(|t| {
                        json!({
                            "name": t.name,
                            "description": t.description,
                            "parameters": t.parameters_schema,
                        })
                    }).collect::<Vec<_>>()
                }]);
            }

            let req = self
                .client
                .post(&url)
                .header("x-goog-api-key", &self.api_key)
                .json(&body);

            let mut resp = send_cancellable(req, request.timeout, cancel).await?;
            let status = resp.status();
            let req_id_hdr = extract_request_id(resp.headers(), "");
            if !status.is_success() {
                let retry_after = parse_retry_after_ms(resp.headers());
                let err_body = read_body_cancellable(resp, deadline, cancel).await.unwrap_or_default();
                let rid = req_id_hdr.or_else(|| extract_request_id(&HeaderMap::new(), &err_body));
                log_provider_request(
                    "WARN",
                    &self.provider_id,
                    &model,
                    &url,
                    Some(status.as_u16()),
                    rid.as_deref(),
                    started.elapsed().as_millis() as u64,
                    "http_error",
                );
                return Err(classify_http_status_ctx(
                    status,
                    retry_after,
                    &err_body,
                    &ProviderErrorContext {
                        provider_id: &self.provider_id,
                        provider_name: &self.provider_name,
                        protocol: "gemini_native",
                        endpoint_url: &url,
                        model_id: &model,
                        request_id: rid,
                    },
                ));
            }
            log_provider_request(
                "INFO",
                &self.provider_id,
                &model,
                &url,
                Some(status.as_u16()),
                req_id_hdr.as_deref(),
                started.elapsed().as_millis() as u64,
                "ok",
            );

            let mut text = String::new();
            let mut tool_calls = Vec::new();
            let mut usage = TokenUsageDelta::default();
            let mut raw_finish: Option<String> = None;
            let mut raw_buf: Vec<u8> = Vec::new();
            let mut first_chunk_ms: Option<u64> = None;
            let mut block_reason: Option<String> = None;
            let mut inline_error: Option<String> = None;

            log_event(
                "INFO",
                &format!(
                    "provider_stream phase=start provider={} model={} protocol=gemini_native",
                    self.provider_id, model
                ),
            );

            let mut handle_json = |val: &Value, on_delta: &DeltaSink| {
                if let Some(err_obj) = val.get("error") {
                    let msg = err_obj
                        .get("message")
                        .and_then(Value::as_str)
                        .or_else(|| err_obj.as_str())
                        .unwrap_or("Unknown Gemini API error");
                    inline_error = Some(redact_secrets(msg));
                    return;
                }
                if let Some(fb) = val.get("promptFeedback") {
                    if let Some(br) = fb.get("blockReason").and_then(Value::as_str) {
                        block_reason = Some(br.to_string());
                    }
                }
                if let Some(u) = val.get("usageMetadata") {
                    usage.input_tokens = u
                        .get("promptTokenCount")
                        .and_then(Value::as_u64)
                        .unwrap_or(usage.input_tokens);
                    usage.output_tokens = u
                        .get("candidatesTokenCount")
                        .and_then(Value::as_u64)
                        .unwrap_or(usage.output_tokens);
                }
                if let Some(cand) = val
                    .get("candidates")
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                {
                    if let Some(fr) = cand.get("finishReason").and_then(Value::as_str) {
                        raw_finish = Some(fr.to_string());
                    }
                    if let Some(parts) = cand
                        .get("content")
                        .and_then(|c| c.get("parts"))
                        .and_then(Value::as_array)
                    {
                        for part in parts {
                            // Gemini 2.5+/3.x+ thinking parts carry `"thought": true` — skip them
                            // so internal reasoning does not pollute or replace visible replies.
                            if part.get("thought").and_then(Value::as_bool) == Some(true) {
                                continue;
                            }
                            if let Some(t) = part.get("text").and_then(Value::as_str) {
                                if !t.is_empty() {
                                    text.push_str(t);
                                    on_delta(t.to_string());
                                }
                            }
                            if let Some(fc) = part.get("functionCall") {
                                let name = fc
                                    .get("name")
                                    .and_then(Value::as_str)
                                    .unwrap_or("")
                                    .to_string();
                                let args = fc.get("args").cloned().unwrap_or_else(|| json!({}));
                                if !name.is_empty() {
                                    tool_calls.push(ToolCallRequest {
                                        id: format!("gem_call_{}", tool_calls.len()),
                                        name,
                                        arguments: args,
                                    });
                                }
                            }
                        }
                    }
                }
            };

            let mut process_line = |line: &str| {
                let trimmed = line.trim();
                let Some(data) = trimmed.strip_prefix("data:") else {
                    return;
                };
                let payload = data.trim();
                if payload.is_empty() || payload == "[DONE]" {
                    return;
                }
                if let Ok(val) = serde_json::from_str::<Value>(payload) {
                    if first_chunk_ms.is_none() {
                        first_chunk_ms = Some(started.elapsed().as_millis() as u64);
                        log_event(
                            "INFO",
                            &format!(
                                "provider_stream phase=first_chunk provider={} model={} first_chunk_ms={}",
                                self.provider_id,
                                model,
                                first_chunk_ms.unwrap_or(0)
                            ),
                        );
                    }
                    handle_json(&val, &on_delta);
                }
            };

            while let Some(chunk) = next_chunk_cancellable(&mut resp, deadline, cancel).await? {
                if chunk.is_empty() {
                    continue;
                }
                raw_buf.extend_from_slice(&chunk);
                while let Some(nl) = raw_buf.iter().position(|&b| b == b'\n') {
                    let line_bytes: Vec<u8> = raw_buf.drain(..=nl).collect();
                    let line = String::from_utf8_lossy(&line_bytes);
                    process_line(line.trim_end_matches(&['\r', '\n'][..]));
                }
            }

            // Flush any final SSE line or non-streaming JSON response left without a trailing '\n'.
            if !raw_buf.is_empty() {
                let tail = String::from_utf8_lossy(&raw_buf);
                let trimmed = tail.trim();
                if trimmed.starts_with("data:") {
                    process_line(trimmed);
                } else if trimmed.starts_with('{') || trimmed.starts_with('[') {
                    if let Ok(val) = serde_json::from_str::<Value>(trimmed) {
                        if let Some(arr) = val.as_array() {
                            for item in arr {
                                handle_json(item, &on_delta);
                            }
                        } else {
                            handle_json(&val, &on_delta);
                        }
                    }
                }
            }

            if let Some(err_msg) = inline_error {
                log_event(
                    "WARN",
                    &format!(
                        "provider_stream phase=error provider={} model={} reason={}",
                        self.provider_id, model, err_msg
                    ),
                );
                return Err(HarnessError::Provider {
                    message: format!("Gemini API error (HTTP {}): {err_msg}", status.as_u16()),
                });
            }

            if raw_finish.is_none() && text.is_empty() && tool_calls.is_empty() {
                if let Some(br) = block_reason {
                    return Err(HarnessError::InvalidRequest {
                        message: format!("Gemini blocked the prompt (reason: {br})."),
                    });
                }
                log_event(
                    "WARN",
                    &format!(
                        "provider_stream phase=dropped provider={} model={} response_len=0",
                        self.provider_id, model
                    ),
                );
                return Err(HarnessError::StreamDropped {
                    message: "Gemini SSE stream closed before returning content or finishReason.".to_string(),
                });
            }

            log_event(
                "INFO",
                &format!(
                    "provider_stream phase=complete provider={} model={} duration_ms={} first_chunk_ms={} response_len={} finish_reason={}",
                    self.provider_id,
                    model,
                    started.elapsed().as_millis(),
                    first_chunk_ms.unwrap_or(0),
                    text.len(),
                    raw_finish.as_deref().unwrap_or("implicit_stop")
                ),
            );

            let finish_reason = if !tool_calls.is_empty() {
                FinishReason::ToolCalls
            } else {
                FinishReason::normalize(raw_finish.as_deref().or(Some("STOP")))
            };
            Ok(ModelResponse {
                text,
                tool_calls,
                finish_reason,
                usage,
                raw_finish_reason: raw_finish,
            })
        })
    }
}

// =====================================================================
// Ollama Native Adapter (NDJSON streaming)
// =====================================================================

pub struct OllamaAdapter {
    pub client: reqwest::Client,
    pub provider_id: String,
    pub provider_name: String,
    pub base_url: String,
    pub default_model: String,
    pub capabilities: AdapterCapabilities,
}

impl ProviderAdapter for OllamaAdapter {
    fn provider_id(&self) -> &str {
        &self.provider_id
    }

    fn default_model(&self) -> &str {
        &self.default_model
    }

    fn capabilities(&self) -> AdapterCapabilities {
        self.capabilities.clone()
    }

    fn execute_turn<'a>(
        &'a self,
        request: &'a ModelRequest,
        cancel: &'a InterruptSignal,
        on_delta: DeltaSink,
    ) -> BoxFuture<'a, Result<ModelResponse, HarnessError>> {
        Box::pin(async move {
            let started = Instant::now();
            let deadline = tokio::time::Instant::now() + request.timeout;
            let model = if request.model.trim().is_empty() {
                self.default_model.clone()
            } else {
                request.model.trim().to_string()
            };
            let url = normalize_endpoint_url(&self.base_url, "ollama_native", "chat", Some(&model))?;
            let mut messages = Vec::new();
            if let Some(sys) = request.system_prompt.as_deref().filter(|s| !s.trim().is_empty()) {
                messages.push(json!({ "role": "system", "content": sys }));
            }
            for m in &request.messages {
                messages.push(json!({ "role": m.role, "content": m.content }));
            }
            let body = json!({
                "model": model,
                "messages": messages,
                "stream": request.stream,
            });
            let req = self.client.post(&url).json(&body);
            let mut resp = send_cancellable(req, request.timeout, cancel).await?;
            let status = resp.status();
            let req_id_hdr = extract_request_id(resp.headers(), "");
            if !status.is_success() {
                let err_body = read_body_cancellable(resp, deadline, cancel).await.unwrap_or_default();
                let rid = req_id_hdr.or_else(|| extract_request_id(&HeaderMap::new(), &err_body));
                log_provider_request(
                    "WARN",
                    &self.provider_id,
                    &model,
                    &url,
                    Some(status.as_u16()),
                    rid.as_deref(),
                    started.elapsed().as_millis() as u64,
                    "http_error",
                );
                return Err(classify_http_status_ctx(
                    status,
                    None,
                    &err_body,
                    &ProviderErrorContext {
                        provider_id: &self.provider_id,
                        provider_name: &self.provider_name,
                        protocol: "ollama_native",
                        endpoint_url: &url,
                        model_id: &model,
                        request_id: rid,
                    },
                ));
            }
            log_provider_request(
                "INFO",
                &self.provider_id,
                &model,
                &url,
                Some(status.as_u16()),
                req_id_hdr.as_deref(),
                started.elapsed().as_millis() as u64,
                "ok",
            );

            let mut text = String::new();
            let mut usage = TokenUsageDelta::default();
            let mut saw_done = false;
            let mut raw_finish = None;
            let mut line_buf = String::new();

            while let Some(chunk) = next_chunk_cancellable(&mut resp, deadline, cancel).await? {
                line_buf.push_str(&String::from_utf8_lossy(&chunk));
                while let Some(nl) = line_buf.find('\n') {
                    let line = line_buf[..nl].trim().to_string();
                    line_buf.drain(..=nl);
                    if line.is_empty() {
                        continue;
                    }
                    let Ok(val) = serde_json::from_str::<Value>(&line) else { continue };
                    if let Some(err) = val.get("error").and_then(Value::as_str) {
                        return Err(HarnessError::Provider {
                            message: redact_secrets(err),
                        });
                    }
                    if let Some(t) = val.get("message").and_then(|m| m.get("content")).and_then(Value::as_str) {
                        if !t.is_empty() {
                            text.push_str(t);
                            on_delta(t.to_string());
                        }
                    }
                    if val.get("done").and_then(Value::as_bool) == Some(true) {
                        saw_done = true;
                        raw_finish = val.get("done_reason").and_then(Value::as_str).map(str::to_string);
                        usage.input_tokens = val.get("prompt_eval_count").and_then(Value::as_u64).unwrap_or(0);
                        usage.output_tokens = val.get("eval_count").and_then(Value::as_u64).unwrap_or(0);
                    }
                }
            }
            if !saw_done {
                return Err(HarnessError::StreamDropped {
                    message: "Ollama stream closed before done=true.".to_string(),
                });
            }
            Ok(ModelResponse {
                text,
                tool_calls: Vec::new(),
                finish_reason: if raw_finish.is_some() {
                    FinishReason::normalize(raw_finish.as_deref())
                } else {
                    FinishReason::Stop
                },
                usage,
                raw_finish_reason: raw_finish.or_else(|| Some("stop".to_string())),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_endpoint_urls_without_duplicate_segments() {
        assert_eq!(
            normalize_endpoint_url("https://api.openai.com/v1", "openai_compatible", "chat", Some("gpt-5")).unwrap(),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            normalize_endpoint_url("https://api.openai.com/v1/v1/chat/completions/", "openai_compatible", "chat", Some("gpt-5")).unwrap(),
            "https://api.openai.com/v1/chat/completions"
        );
        assert_eq!(
            normalize_endpoint_url("https://api.z.ai/api/paas/v4/", "openai_compatible", "chat", Some("glm-4.7")).unwrap(),
            "https://api.z.ai/api/paas/v4/chat/completions"
        );
        assert_eq!(
            normalize_endpoint_url("https://router.huggingface.co/v1/", "openai_compatible", "models", None).unwrap(),
            "https://router.huggingface.co/v1/models"
        );
        assert_eq!(
            normalize_endpoint_url("https://api.anthropic.com/v1/messages", "anthropic_messages", "chat", Some("claude")).unwrap(),
            "https://api.anthropic.com/v1/messages"
        );
        assert_eq!(
            normalize_endpoint_url("http://127.0.0.1:11434/v1", "ollama_native", "models", None).unwrap(),
            "http://127.0.0.1:11434/api/tags"
        );
        assert_eq!(
            normalize_endpoint_url("https://generativelanguage.googleapis.com/v1beta", "gemini_native", "chat", Some("models/gemini-2.5-pro")).unwrap(),
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-pro:streamGenerateContent?alt=sse"
        );
        assert!(normalize_endpoint_url("ftp://bad.host", "openai_compatible", "chat", None).is_err());
    }

    #[test]
    fn classifies_404_model_vs_endpoint_and_redacts_secrets() {
        let ctx = ProviderErrorContext {
            provider_id: "nararouter",
            provider_name: "NaraRouter",
            protocol: "openai_compatible",
            endpoint_url: "https://router.bynara.id/v1/chat/completions",
            model_id: "auto/bynara",
            request_id: Some("req-123".to_string()),
        };
        let err_model = classify_http_status_ctx(
            reqwest::StatusCode::NOT_FOUND,
            None,
            r#"{"error":{"code":"model_not_found","message":"Model auto/bynara does not exist"}}"#,
            &ctx,
        );
        let msg = err_model.message();
        assert!(msg.contains("NaraRouter"));
        assert!(msg.contains("auto/bynara"));
        assert!(msg.contains("req-123"));
        assert!(msg.contains("Discover Models"));

        let err_route = classify_http_status_ctx(
            reqwest::StatusCode::NOT_FOUND,
            None,
            r#"{"error":"route not found"}"#,
            &ctx,
        );
        assert!(err_route.message().contains("Endpoint path"));

        let err_auth = classify_http_status_ctx(
            reqwest::StatusCode::UNAUTHORIZED,
            None,
            "bad key sk-secret-should-hide-123456",
            &ctx,
        );
        assert!(!err_auth.message().contains("sk-secret-should-hide-123456"));
        assert!(err_auth.message().contains("Authentication failed"));
    }

    #[tokio::test]
    async fn gemini_adapter_handles_thoughts_trailing_eof_and_utf8_chunks() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let body = concat!(
                "data: {\"candidates\":[{\"content\":{\"parts\":[{\"thought\":true,\"text\":\"internal reasoning\"},{\"text\":\"\"}]}}]}\n\n",
                "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Hello 🌍 \"}]}}]}\n\n",
                "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"Python!\"}]},\"finishReason\":\"STOP\"}],\"usageMetadata\":{\"promptTokenCount\":5,\"candidatesTokenCount\":7}}"
            );
            let hdr = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            sock.write_all(hdr.as_bytes()).await.unwrap();
            // Split right inside the 4-byte UTF-8 emoji sequence to verify byte-safe buffering.
            let bytes = body.as_bytes();
            let split = body.find('🌍').unwrap() + 2;
            sock.write_all(&bytes[..split]).await.unwrap();
            sock.flush().await.unwrap();
            tokio::time::sleep(Duration::from_millis(15)).await;
            sock.write_all(&bytes[split..]).await.unwrap();
            sock.shutdown().await.unwrap();
        });

        let caps = AdapterCapabilities {
            streaming: true,
            tool_calling: true,
            vision: true,
            structured_output: true,
            context_window: 1_000_000,
            output_limit: 8192,
        };
        let adapter = GeminiAdapter {
            client: reqwest::Client::new(),
            provider_id: "gemini".to_string(),
            provider_name: "Google Gemini".to_string(),
            base_url: format!("http://{addr}/v1beta"),
            default_model: "gemini-2.5-flash".to_string(),
            api_key: "test-key-not-logged".to_string(),
            capabilities: caps,
        };
        let deltas = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let deltas_c = Arc::clone(&deltas);
        let cancel = InterruptSignal::new();
        let req = ModelRequest {
            model: "models/gemini-2.5-flash".to_string(),
            messages: vec![ChatMessage {
                role: "user".to_string(),
                content: "Hi".to_string(),
                tool_calls: Vec::new(),
                tool_call_id: None,
                tool_name: None,
            }],
            system_prompt: None,
            tools: Vec::new(),
            temperature: None,
            max_output_tokens: None,
            stream: true,
            timeout: Duration::from_secs(5),
        };
        let resp = adapter
            .execute_turn(
                &req,
                &cancel,
                Arc::new(move |d| {
                    deltas_c.lock().unwrap().push(d);
                }),
            )
            .await
            .unwrap();
        assert_eq!(resp.text, "Hello 🌍 Python!");
        assert!(!resp.text.contains("internal reasoning"));
        assert_eq!(resp.usage.input_tokens, 5);
        assert_eq!(resp.usage.output_tokens, 7);
        assert_eq!(resp.finish_reason, FinishReason::Stop);
        assert_eq!(deltas.lock().unwrap().join(""), "Hello 🌍 Python!");
    }

    #[tokio::test]
    async fn gemini_adapter_reports_inline_error_and_prompt_block() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        for (payload, expected) in [
            (
                "data: {\"error\":{\"message\":\"quota exceeded\"}}\n\n",
                "quota exceeded",
            ),
            (
                "data: {\"promptFeedback\":{\"blockReason\":\"SAFETY\"}}\n\n",
                "SAFETY",
            ),
        ] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let body = payload.to_string();
            tokio::spawn(async move {
                let (mut sock, _) = listener.accept().await.unwrap();
                let mut buf = [0u8; 4096];
                let _ = sock.read(&mut buf).await;
                let hdr = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                sock.write_all(hdr.as_bytes()).await.unwrap();
                sock.write_all(body.as_bytes()).await.unwrap();
                sock.shutdown().await.unwrap();
            });
            let adapter = GeminiAdapter {
                client: reqwest::Client::new(),
                provider_id: "gemini".to_string(),
                provider_name: "Google Gemini".to_string(),
                base_url: format!("http://{addr}/v1beta"),
                default_model: "gemini-2.5-flash".to_string(),
                api_key: "test-key".to_string(),
                capabilities: AdapterCapabilities {
                    streaming: true,
                    tool_calling: true,
                    vision: true,
                    structured_output: true,
                    context_window: 1_000_000,
                    output_limit: 8192,
                },
            };
            let cancel = InterruptSignal::new();
            let req = ModelRequest {
                model: "gemini-2.5-flash".to_string(),
                messages: vec![ChatMessage {
                    role: "user".to_string(),
                    content: "Hi".to_string(),
                    tool_calls: Vec::new(),
                    tool_call_id: None,
                    tool_name: None,
                }],
                system_prompt: None,
                tools: Vec::new(),
                temperature: None,
                max_output_tokens: None,
                stream: true,
                timeout: Duration::from_secs(5),
            };
            let err = adapter
                .execute_turn(&req, &cancel, Arc::new(|_| {}))
                .await
                .unwrap_err();
            assert!(err.message().contains(expected), "got: {}", err.message());
        }
    }
}
