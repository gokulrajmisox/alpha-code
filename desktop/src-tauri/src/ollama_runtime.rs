//! Local-first Ollama runtime client, dual-model router (`qwen3-vl:2b` + `qwen3.5:2b`),
//! and memory/VRAM resource manager (tuned for 16 GB RAM / 4 GB GPU VRAM).
//!
//! Strictly local: enforces loopback endpoints by default, never falls back to cloud APIs,
//! never auto-downloads models, and never transmits desktop screenshots off-device.

use crate::mcp_config::{strip_utf8_bom, write_json_atomic};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use sysinfo::System;

pub const DEFAULT_OLLAMA_ENDPOINT: &str = "http://127.0.0.1:11434";
pub const DEFAULT_VISION_MODEL: &str = "qwen3-vl:2b";
pub const DEFAULT_REASONING_MODEL: &str = "qwen3.5:2b";
pub const DEFAULT_MAX_CONTEXT: u32 = 4096;
pub const DEFAULT_IDLE_UNLOAD_SECS: u64 = 180;
pub const DEFAULT_TIMEOUT_SECS: u64 = 90;
pub const DUAL_MODEL_MIN_FREE_VRAM_MB: u64 = 3500;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OllamaConfig {
    #[serde(default = "default_endpoint")]
    pub endpoint: String,
    #[serde(default = "default_vision_model")]
    pub vision_model: String,
    #[serde(default = "default_reasoning_model")]
    pub reasoning_model: String,
    /// Single-model loading by default (safe for 4 GB VRAM).
    #[serde(default)]
    pub dual_model_mode: bool,
    #[serde(default = "default_max_context")]
    pub max_context_tokens: u32,
    #[serde(default = "default_idle_unload_secs")]
    pub idle_unload_secs: u64,
    #[serde(default = "default_timeout_secs")]
    pub inference_timeout_secs: u64,
    #[serde(default = "default_true")]
    pub local_only_enforced: bool,
    #[serde(default = "default_max_image_width")]
    pub max_image_width: u32,
}

fn default_endpoint() -> String { DEFAULT_OLLAMA_ENDPOINT.to_string() }
fn default_vision_model() -> String { DEFAULT_VISION_MODEL.to_string() }
fn default_reasoning_model() -> String { DEFAULT_REASONING_MODEL.to_string() }
fn default_max_context() -> u32 { DEFAULT_MAX_CONTEXT }
fn default_idle_unload_secs() -> u64 { DEFAULT_IDLE_UNLOAD_SECS }
fn default_timeout_secs() -> u64 { DEFAULT_TIMEOUT_SECS }
fn default_true() -> bool { true }
fn default_max_image_width() -> u32 { 1280 }

impl Default for OllamaConfig {
    fn default() -> Self {
        Self {
            endpoint: default_endpoint(),
            vision_model: default_vision_model(),
            reasoning_model: default_reasoning_model(),
            dual_model_mode: false,
            max_context_tokens: DEFAULT_MAX_CONTEXT,
            idle_unload_secs: DEFAULT_IDLE_UNLOAD_SECS,
            inference_timeout_secs: DEFAULT_TIMEOUT_SECS,
            local_only_enforced: true,
            max_image_width: 1280,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OllamaModelTag {
    pub name: String,
    pub size_bytes: u64,
    pub modified_at: Option<String>,
    pub parameter_size: Option<String>,
    pub quantization_level: Option<String>,
    pub family: Option<String>,
    pub supports_vision_hint: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OllamaRunningModel {
    pub name: String,
    pub size_bytes: u64,
    pub size_vram_bytes: u64,
    pub context_length: Option<u64>,
    pub expires_at: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GpuMemoryInfo {
    pub name: String,
    pub total_mb: u64,
    pub used_mb: u64,
    pub free_mb: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HostResourceSnapshot {
    pub total_ram_mb: u64,
    pub available_ram_mb: u64,
    pub gpu: Option<GpuMemoryInfo>,
    pub dual_model_recommended: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OllamaRuntimeStatus {
    pub reachable: bool,
    pub endpoint: String,
    pub version: Option<String>,
    pub error: Option<String>,
    pub installed_models: Vec<OllamaModelTag>,
    pub running_models: Vec<OllamaRunningModel>,
    pub vision_model_installed: bool,
    pub reasoning_model_installed: bool,
    pub config: OllamaConfig,
    pub resources: HostResourceSnapshot,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OllamaChatMessage {
    pub role: String,
    pub content: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OllamaChatResponse {
    pub ok: bool,
    pub model: String,
    pub content: String,
    pub done_reason: Option<String>,
    pub prompt_eval_count: u64,
    pub eval_count: u64,
    pub duration_ms: u64,
    pub cancelled: bool,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelRole {
    Vision,
    Reasoning,
}

pub fn config_path(alpha_home: &Path) -> PathBuf {
    alpha_home.join("desktop-local-vision.json")
}

pub fn is_loopback_endpoint(raw: &str) -> bool {
    let trimmed = raw.trim().to_ascii_lowercase();
    let without_scheme = trimmed
        .strip_prefix("http://")
        .or_else(|| trimmed.strip_prefix("https://"))
        .unwrap_or(&trimmed);
    let host_port = without_scheme.split('/').next().unwrap_or("");
    let host = if let Some(rest) = host_port.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        host_port.split(':').next().unwrap_or("")
    };
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

pub fn normalize_endpoint(raw: &str) -> String {
    let t = raw.trim().trim_end_matches('/');
    if t.is_empty() {
        DEFAULT_OLLAMA_ENDPOINT.to_string()
    } else {
        t.to_string()
    }
}

pub fn strip_data_url_prefix(b64_or_data_url: &str) -> String {
    let s = b64_or_data_url.trim();
    if let Some(idx) = s.find(";base64,") {
        s[idx + 8..].trim().to_string()
    } else {
        s.to_string()
    }
}

fn looks_like_vision_model(name: &str, family: Option<&str>) -> bool {
    let n = name.to_ascii_lowercase();
    let f = family.unwrap_or("").to_ascii_lowercase();
    ["vl", "vision", "llava", "minicpm-v", "pixtral", "moondream", "gemma3", "bakllava"]
        .iter()
        .any(|h| n.contains(h) || f.contains(h))
}

pub fn probe_host_resources() -> HostResourceSnapshot {
    let mut sys = System::new();
    sys.refresh_memory();
    let total_ram_mb = sys.total_memory() / (1024 * 1024);
    let available_ram_mb = sys.available_memory() / (1024 * 1024);
    let gpu = probe_nvidia_gpu();
    let dual_model_recommended = gpu
        .as_ref()
        .is_some_and(|g| g.free_mb >= DUAL_MODEL_MIN_FREE_VRAM_MB && available_ram_mb >= 6000);
    HostResourceSnapshot {
        total_ram_mb,
        available_ram_mb,
        gpu,
        dual_model_recommended,
    }
}

fn probe_nvidia_gpu() -> Option<GpuMemoryInfo> {
    let output = Command::new("nvidia-smi")
        .args([
            "--query-gpu=name,memory.total,memory.used,memory.free",
            "--format=csv,noheader,nounits",
        ])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let line = String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()?
        .trim()
        .to_string();
    let parts: Vec<&str> = line.split(',').map(str::trim).collect();
    if parts.len() < 4 {
        return None;
    }
    Some(GpuMemoryInfo {
        name: parts[0].to_string(),
        total_mb: parts[1].parse().ok()?,
        used_mb: parts[2].parse().ok()?,
        free_mb: parts[3].parse().ok()?,
    })
}

pub fn load_config(alpha_home: &Path) -> OllamaConfig {
    let Ok(raw) = fs::read_to_string(config_path(alpha_home)) else {
        return OllamaConfig::default();
    };
    let mut cfg: OllamaConfig = serde_json::from_str(strip_utf8_bom(&raw)).unwrap_or_default();
    cfg.endpoint = normalize_endpoint(&cfg.endpoint);
    if cfg.max_context_tokens == 0 {
        cfg.max_context_tokens = DEFAULT_MAX_CONTEXT;
    }
    cfg.max_context_tokens = cfg.max_context_tokens.clamp(512, 32_768);
    if cfg.inference_timeout_secs == 0 {
        cfg.inference_timeout_secs = DEFAULT_TIMEOUT_SECS;
    }
    if cfg.max_image_width == 0 {
        cfg.max_image_width = 1280;
    }
    cfg
}

pub fn save_config(alpha_home: &Path, mut cfg: OllamaConfig) -> Result<OllamaConfig, String> {
    cfg.endpoint = normalize_endpoint(&cfg.endpoint);
    if cfg.local_only_enforced && !is_loopback_endpoint(&cfg.endpoint) {
        return Err(format!(
            "Local-only mode blocks non-loopback Ollama endpoint '{}'. Use http://127.0.0.1:11434 or http://localhost:11434.",
            cfg.endpoint
        ));
    }
    cfg.vision_model = cfg.vision_model.trim().to_string();
    cfg.reasoning_model = cfg.reasoning_model.trim().to_string();
    cfg.max_context_tokens = cfg.max_context_tokens.clamp(512, 32_768);
    cfg.inference_timeout_secs = cfg.inference_timeout_secs.clamp(5, 600);
    cfg.max_image_width = cfg.max_image_width.clamp(320, 3840);
    write_json_atomic(&config_path(alpha_home), &cfg)?;
    Ok(cfg)
}

pub struct OllamaManager {
    alpha_home: PathBuf,
    http: Client,
    last_used: Mutex<HashMap<String, Instant>>,
}

impl OllamaManager {
    pub fn new(alpha_home: PathBuf) -> Self {
        let http = Client::builder()
            .connect_timeout(Duration::from_secs(4))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            alpha_home,
            http,
            last_used: Mutex::new(HashMap::new()),
        }
    }

    pub fn config(&self) -> OllamaConfig {
        load_config(&self.alpha_home)
    }

    pub fn update_config(&self, cfg: OllamaConfig) -> Result<OllamaConfig, String> {
        save_config(&self.alpha_home, cfg)
    }

    fn validated_endpoint(&self, cfg: &OllamaConfig) -> Result<String, String> {
        let ep = normalize_endpoint(&cfg.endpoint);
        if cfg.local_only_enforced && !is_loopback_endpoint(&ep) {
            return Err(format!(
                "Refusing non-loopback endpoint '{ep}' while local-only mode is enabled."
            ));
        }
        Ok(ep)
    }

    pub async fn get_status(&self) -> OllamaRuntimeStatus {
        let cfg = self.config();
        let resources = probe_host_resources();
        let endpoint = match self.validated_endpoint(&cfg) {
            Ok(ep) => ep,
            Err(e) => {
                return OllamaRuntimeStatus {
                    reachable: false,
                    endpoint: cfg.endpoint.clone(),
                    version: None,
                    error: Some(e),
                    installed_models: Vec::new(),
                    running_models: Vec::new(),
                    vision_model_installed: false,
                    reasoning_model_installed: false,
                    config: cfg,
                    resources,
                };
            }
        };

        let ver_resp = self
            .http
            .get(format!("{endpoint}/api/version"))
            .timeout(Duration::from_secs(3))
            .send()
            .await;

        let version = match ver_resp {
            Ok(r) if r.status().is_success() => r
                .json::<Value>()
                .await
                .ok()
                .and_then(|v| v.get("version").and_then(|x| x.as_str()).map(String::from)),
            Ok(r) => {
                return OllamaRuntimeStatus {
                    reachable: false,
                    endpoint,
                    version: None,
                    error: Some(format!("Ollama returned HTTP {} on /api/version.", r.status())),
                    installed_models: Vec::new(),
                    running_models: Vec::new(),
                    vision_model_installed: false,
                    reasoning_model_installed: false,
                    config: cfg,
                    resources,
                };
            }
            Err(e) => {
                return OllamaRuntimeStatus {
                    reachable: false,
                    endpoint: endpoint.clone(),
                    version: None,
                    error: Some(format!(
                        "Ollama is not reachable at {endpoint} ({e}). Start Ollama locally to enable local vision and reasoning."
                    )),
                    installed_models: Vec::new(),
                    running_models: Vec::new(),
                    vision_model_installed: false,
                    reasoning_model_installed: false,
                    config: cfg,
                    resources,
                };
            }
        };

        let installed_models = self.fetch_tags(&endpoint).await.unwrap_or_default();
        let running_models = self.fetch_ps(&endpoint).await.unwrap_or_default();

        let vision_model_installed = !cfg.vision_model.is_empty()
            && installed_models.iter().any(|m| {
                m.name == cfg.vision_model
                    || m.name.split(':').next() == Some(cfg.vision_model.as_str())
            });
        let reasoning_model_installed = !cfg.reasoning_model.is_empty()
            && installed_models.iter().any(|m| {
                m.name == cfg.reasoning_model
                    || m.name.split(':').next() == Some(cfg.reasoning_model.as_str())
            });

        OllamaRuntimeStatus {
            reachable: true,
            endpoint,
            version,
            error: None,
            installed_models,
            running_models,
            vision_model_installed,
            reasoning_model_installed,
            config: cfg,
            resources,
        }
    }

    pub async fn fetch_tags(&self, endpoint: &str) -> Result<Vec<OllamaModelTag>, String> {
        let resp = self
            .http
            .get(format!("{endpoint}/api/tags"))
            .timeout(Duration::from_secs(5))
            .send()
            .await
            .map_err(|e| format!("Failed querying /api/tags: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Ollama /api/tags returned HTTP {}", resp.status()));
        }
        let val: Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid /api/tags JSON: {e}"))?;
        let mut out = Vec::new();
        if let Some(arr) = val.get("models").and_then(|v| v.as_array()) {
            for item in arr {
                let name = item
                    .get("name")
                    .or_else(|| item.get("model"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if name.is_empty() {
                    continue;
                }
                let details = item.get("details");
                let family = details
                    .and_then(|d| d.get("family"))
                    .and_then(|v| v.as_str())
                    .map(String::from);
                out.push(OllamaModelTag {
                    supports_vision_hint: looks_like_vision_model(&name, family.as_deref()),
                    name,
                    size_bytes: item.get("size").and_then(|v| v.as_u64()).unwrap_or(0),
                    modified_at: item.get("modified_at").and_then(|v| v.as_str()).map(String::from),
                    parameter_size: details
                        .and_then(|d| d.get("parameter_size"))
                        .and_then(|v| v.as_str())
                        .map(String::from),
                    quantization_level: details
                        .and_then(|d| d.get("quantization_level"))
                        .and_then(|v| v.as_str())
                        .map(String::from),
                    family,
                });
            }
        }
        Ok(out)
    }

    pub async fn fetch_ps(&self, endpoint: &str) -> Result<Vec<OllamaRunningModel>, String> {
        let resp = self
            .http
            .get(format!("{endpoint}/api/ps"))
            .timeout(Duration::from_secs(5))
            .send()
            .await
            .map_err(|e| format!("Failed querying /api/ps: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Ollama /api/ps returned HTTP {}", resp.status()));
        }
        let val: Value = resp
            .json()
            .await
            .map_err(|e| format!("Invalid /api/ps JSON: {e}"))?;
        let mut out = Vec::new();
        if let Some(arr) = val.get("models").and_then(|v| v.as_array()) {
            for item in arr {
                let name = item
                    .get("name")
                    .or_else(|| item.get("model"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if name.is_empty() {
                    continue;
                }
                out.push(OllamaRunningModel {
                    name,
                    size_bytes: item.get("size").and_then(|v| v.as_u64()).unwrap_or(0),
                    size_vram_bytes: item.get("size_vram").and_then(|v| v.as_u64()).unwrap_or(0),
                    context_length: item.get("context_length").and_then(|v| v.as_u64()),
                    expires_at: item.get("expires_at").and_then(|v| v.as_str()).map(String::from),
                });
            }
        }
        Ok(out)
    }

    /// Warm/load a model via official `POST /api/generate` (`prompt: ""`).
    pub async fn load_model(&self, model: &str) -> Result<(), String> {
        let cfg = self.config();
        let endpoint = self.validated_endpoint(&cfg)?;
        let target = model.trim();
        if target.is_empty() {
            return Err("Model ID is required.".to_string());
        }
        if !cfg.dual_model_mode {
            self.unload_other_models(&endpoint, target).await;
        }
        let body = json!({
            "model": target,
            "prompt": "",
            "keep_alive": format!("{}s", cfg.idle_unload_secs.max(30)),
            "options": { "num_ctx": cfg.max_context_tokens },
            "stream": false
        });
        let resp = self
            .http
            .post(format!("{endpoint}/api/generate"))
            .timeout(Duration::from_secs(cfg.inference_timeout_secs.max(15)))
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Failed loading '{target}' via Ollama: {e}"))?;
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            return Err(format!("Ollama failed loading '{target}' (HTTP {status}): {}", text.trim()));
        }
        self.mark_used(target);
        Ok(())
    }

    /// Unload a model immediately via official `POST /api/generate` (`keep_alive: 0`).
    pub async fn unload_model(&self, model: &str) -> Result<(), String> {
        let cfg = self.config();
        let endpoint = self.validated_endpoint(&cfg)?;
        self.unload_model_at(&endpoint, model.trim()).await
    }

    async fn unload_model_at(&self, endpoint: &str, model: &str) -> Result<(), String> {
        if model.is_empty() {
            return Ok(());
        }
        let body = json!({
            "model": model,
            "prompt": "",
            "keep_alive": 0,
            "stream": false
        });
        let resp = self
            .http
            .post(format!("{endpoint}/api/generate"))
            .timeout(Duration::from_secs(10))
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Failed unloading '{model}': {e}"))?;
        if !resp.status().is_success() {
            return Err(format!(
                "Ollama returned HTTP {} unloading '{model}'",
                resp.status()
            ));
        }
        if let Ok(mut g) = self.last_used.lock() {
            g.remove(model);
        }
        Ok(())
    }

    async fn unload_other_models(&self, endpoint: &str, keep_model: &str) {
        if let Ok(running) = self.fetch_ps(endpoint).await {
            for m in running {
                if m.name != keep_model {
                    let _ = self.unload_model_at(endpoint, &m.name).await;
                }
            }
        }
    }

    pub async fn unload_all(&self) -> Result<usize, String> {
        let cfg = self.config();
        let endpoint = self.validated_endpoint(&cfg)?;
        let running = self.fetch_ps(&endpoint).await?;
        let mut count = 0;
        for m in running {
            if self.unload_model_at(&endpoint, &m.name).await.is_ok() {
                count += 1;
            }
        }
        Ok(count)
    }

    #[allow(dead_code)]
    pub async fn unload_idle_models(&self) -> usize {
        let cfg = self.config();
        if cfg.idle_unload_secs == 0 {
            return 0;
        }
        let Ok(endpoint) = self.validated_endpoint(&cfg) else {
            return 0;
        };
        let idle_limit = Duration::from_secs(cfg.idle_unload_secs);
        let stale: Vec<String> = self
            .last_used
            .lock()
            .map(|g| {
                g.iter()
                    .filter(|(_, ts)| ts.elapsed() >= idle_limit)
                    .map(|(name, _)| name.clone())
                    .collect()
            })
            .unwrap_or_default();
        let mut count = 0;
        for name in stale {
            if self.unload_model_at(&endpoint, &name).await.is_ok() {
                count += 1;
            }
        }
        count
    }

    fn mark_used(&self, model: &str) {
        if let Ok(mut g) = self.last_used.lock() {
            g.insert(model.to_string(), Instant::now());
        }
    }

    /// Resolve the active local model for a role, failing honestly if unavailable (ZERO cloud fallback).
    pub async fn resolve_and_check_role(&self, role: ModelRole) -> Result<(String, String), String> {
        let status = self.get_status().await;
        if !status.reachable {
            let role_name = match role {
                ModelRole::Vision => "visual operations",
                ModelRole::Reasoning => "reasoning",
            };
            return Err(format!(
                "Local Ollama is unavailable ({}), so {role_name} cannot run locally. No cloud fallback was used.",
                status.error.unwrap_or_else(|| "connection refused".to_string())
            ));
        }
        let target = match role {
            ModelRole::Vision => status.config.vision_model.clone(),
            ModelRole::Reasoning => status.config.reasoning_model.clone(),
        };
        let installed = match role {
            ModelRole::Vision => status.vision_model_installed,
            ModelRole::Reasoning => status.reasoning_model_installed,
        };
        if target.is_empty() || !installed {
            let role_desc = match role {
                ModelRole::Vision => format!(
                    "Vision model '{target}' is not installed in Ollama, so visual operations are unavailable. Install it with `ollama pull {target}` or pick an installed vision model."
                ),
                ModelRole::Reasoning => format!(
                    "Reasoning model '{target}' is not installed in Ollama, so local reasoning is unavailable. Install it with `ollama pull {target}` or pick an installed reasoning model."
                ),
            };
            return Err(role_desc);
        }
        Ok((status.endpoint, target))
    }

    /// Execute an official Ollama `/api/chat` call (supports multimodal `images` base64 array,
    /// streaming NDJSON delta callback, single-model VRAM swap, timeout, and cancellation).
    pub async fn chat(
        &self,
        role: ModelRole,
        model_override: Option<&str>,
        messages: Vec<OllamaChatMessage>,
        temperature: f32,
        cancel: Option<&Arc<AtomicBool>>,
        mut on_delta: Option<&mut (dyn FnMut(&str) + Send)>,
    ) -> OllamaChatResponse {
        let start = Instant::now();
        let cfg = self.config();
        let (endpoint, model) = if let Some(ov) = model_override.map(str::trim).filter(|s| !s.is_empty()) {
            match self.validated_endpoint(&cfg) {
                Ok(ep) => (ep, ov.to_string()),
                Err(e) => {
                    return OllamaChatResponse {
                        ok: false,
                        model: ov.to_string(),
                        content: String::new(),
                        done_reason: None,
                        prompt_eval_count: 0,
                        eval_count: 0,
                        duration_ms: start.elapsed().as_millis() as u64,
                        cancelled: false,
                        error: Some(e),
                    };
                }
            }
        } else {
            match self.resolve_and_check_role(role).await {
                Ok(pair) => pair,
                Err(e) => {
                    return OllamaChatResponse {
                        ok: false,
                        model: match role {
                            ModelRole::Vision => cfg.vision_model,
                            ModelRole::Reasoning => cfg.reasoning_model,
                        },
                        content: String::new(),
                        done_reason: None,
                        prompt_eval_count: 0,
                        eval_count: 0,
                        duration_ms: start.elapsed().as_millis() as u64,
                        cancelled: false,
                        error: Some(e),
                    };
                }
            }
        };

        if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
            return OllamaChatResponse {
                ok: false,
                model,
                content: String::new(),
                done_reason: Some("cancelled".to_string()),
                prompt_eval_count: 0,
                eval_count: 0,
                duration_ms: start.elapsed().as_millis() as u64,
                cancelled: true,
                error: Some("Cancelled before inference started.".to_string()),
            };
        }

        // Resource discipline: single-model loading by default on 4 GB VRAM GPUs.
        if !cfg.dual_model_mode {
            self.unload_other_models(&endpoint, &model).await;
        }

        let norm_msgs: Vec<Value> = messages
            .into_iter()
            .map(|m| {
                let mut obj = json!({
                    "role": m.role,
                    "content": m.content,
                });
                if !m.images.is_empty() {
                    let imgs: Vec<String> = m
                        .images
                        .into_iter()
                        .map(|i| strip_data_url_prefix(&i))
                        .filter(|i| !i.is_empty())
                        .collect();
                    if !imgs.is_empty() {
                        obj["images"] = Value::Array(imgs.into_iter().map(Value::String).collect());
                    }
                }
                obj
            })
            .collect();

        let use_stream = on_delta.is_some();
        let body = json!({
            "model": model,
            "messages": norm_msgs,
            "stream": use_stream,
            "keep_alive": format!("{}s", cfg.idle_unload_secs.max(30)),
            "options": {
                "num_ctx": cfg.max_context_tokens,
                "temperature": temperature
            }
        });

        let timeout_dur = Duration::from_secs(cfg.inference_timeout_secs.max(5));
        let send_res = self
            .http
            .post(format!("{endpoint}/api/chat"))
            .timeout(timeout_dur)
            .json(&body)
            .send()
            .await;

        let mut resp = match send_res {
            Ok(r) => r,
            Err(e) => {
                let msg = if e.is_timeout() {
                    format!("Ollama inference timed out after {}s for '{model}'.", timeout_dur.as_secs())
                } else {
                    format!("Failed contacting Ollama at {endpoint}: {e}")
                };
                return OllamaChatResponse {
                    ok: false,
                    model,
                    content: String::new(),
                    done_reason: None,
                    prompt_eval_count: 0,
                    eval_count: 0,
                    duration_ms: start.elapsed().as_millis() as u64,
                    cancelled: false,
                    error: Some(msg),
                };
            }
        };

        if !resp.status().is_success() {
            let status = resp.status();
            let err_body = resp.text().await.unwrap_or_default();
            let lower = err_body.to_ascii_lowercase();
            let msg = if lower.contains("out of memory") || lower.contains("cuda") && lower.contains("memory") {
                format!(
                    "Out of GPU/system memory while running '{model}'. Unload unused models or reduce context length in Local Models settings. ({})",
                    err_body.trim()
                )
            } else if status.as_u16() == 404 {
                format!("Ollama model '{model}' was not found (HTTP 404). Verify installed tags via /api/tags.")
            } else {
                format!("Ollama /api/chat failed (HTTP {status}): {}", err_body.trim())
            };
            return OllamaChatResponse {
                ok: false,
                model,
                content: String::new(),
                done_reason: None,
                prompt_eval_count: 0,
                eval_count: 0,
                duration_ms: start.elapsed().as_millis() as u64,
                cancelled: false,
                error: Some(msg),
            };
        }

        self.mark_used(&model);

        if !use_stream {
            let parsed: Value = match resp.json().await {
                Ok(v) => v,
                Err(e) => {
                    return OllamaChatResponse {
                        ok: false,
                        model,
                        content: String::new(),
                        done_reason: None,
                        prompt_eval_count: 0,
                        eval_count: 0,
                        duration_ms: start.elapsed().as_millis() as u64,
                        cancelled: false,
                        error: Some(format!("Invalid Ollama /api/chat response JSON: {e}")),
                    };
                }
            };
            let content = parsed
                .get("message")
                .and_then(|m| m.get("content"))
                .and_then(|c| c.as_str())
                .unwrap_or("")
                .to_string();
            return OllamaChatResponse {
                ok: true,
                model,
                content,
                done_reason: parsed.get("done_reason").and_then(|v| v.as_str()).map(String::from),
                prompt_eval_count: parsed.get("prompt_eval_count").and_then(|v| v.as_u64()).unwrap_or(0),
                eval_count: parsed.get("eval_count").and_then(|v| v.as_u64()).unwrap_or(0),
                duration_ms: start.elapsed().as_millis() as u64,
                cancelled: false,
                error: None,
            };
        }

        // NDJSON streaming response with real cancellation check per chunk.
        let mut buf = String::new();
        let mut full_content = String::new();
        let mut done_reason = None;
        let mut prompt_eval_count = 0u64;
        let mut eval_count = 0u64;

        loop {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return OllamaChatResponse {
                    ok: false,
                    model,
                    content: full_content,
                    done_reason: Some("cancelled".to_string()),
                    prompt_eval_count,
                    eval_count,
                    duration_ms: start.elapsed().as_millis() as u64,
                    cancelled: true,
                    error: Some("Inference cancelled.".to_string()),
                };
            }
            if start.elapsed() > timeout_dur {
                return OllamaChatResponse {
                    ok: false,
                    model,
                    content: full_content,
                    done_reason: Some("timeout".to_string()),
                    prompt_eval_count,
                    eval_count,
                    duration_ms: start.elapsed().as_millis() as u64,
                    cancelled: false,
                    error: Some(format!("Ollama streaming timed out after {}s.", timeout_dur.as_secs())),
                };
            }
            match resp.chunk().await {
                Ok(Some(bytes)) => {
                    buf.push_str(&String::from_utf8_lossy(&bytes));
                    while let Some(pos) = buf.find('\n') {
                        let line = buf[..pos].trim().to_string();
                        buf.drain(..=pos);
                        if line.is_empty() {
                            continue;
                        }
                        if let Ok(val) = serde_json::from_str::<Value>(&line) {
                            if let Some(err) = val.get("error").and_then(|v| v.as_str()) {
                                return OllamaChatResponse {
                                    ok: false,
                                    model,
                                    content: full_content,
                                    done_reason: None,
                                    prompt_eval_count,
                                    eval_count,
                                    duration_ms: start.elapsed().as_millis() as u64,
                                    cancelled: false,
                                    error: Some(err.to_string()),
                                };
                            }
                            if let Some(chunk) = val
                                .get("message")
                                .and_then(|m| m.get("content"))
                                .and_then(|c| c.as_str())
                            {
                                if !chunk.is_empty() {
                                    full_content.push_str(chunk);
                                    if let Some(cb) = on_delta.as_deref_mut() {
                                        cb(chunk);
                                    }
                                }
                            }
                            if val.get("done").and_then(|v| v.as_bool()).unwrap_or(false) {
                                done_reason = val.get("done_reason").and_then(|v| v.as_str()).map(String::from);
                                prompt_eval_count = val.get("prompt_eval_count").and_then(|v| v.as_u64()).unwrap_or(0);
                                eval_count = val.get("eval_count").and_then(|v| v.as_u64()).unwrap_or(0);
                                return OllamaChatResponse {
                                    ok: true,
                                    model,
                                    content: full_content,
                                    done_reason,
                                    prompt_eval_count,
                                    eval_count,
                                    duration_ms: start.elapsed().as_millis() as u64,
                                    cancelled: false,
                                    error: None,
                                };
                            }
                        }
                    }
                }
                Ok(None) => break,
                Err(e) => {
                    return OllamaChatResponse {
                        ok: false,
                        model,
                        content: full_content,
                        done_reason: None,
                        prompt_eval_count,
                        eval_count,
                        duration_ms: start.elapsed().as_millis() as u64,
                        cancelled: false,
                        error: Some(format!("Ollama stream dropped: {e}")),
                    };
                }
            }
        }

        OllamaChatResponse {
            ok: true,
            model,
            content: full_content,
            done_reason,
            prompt_eval_count,
            eval_count,
            duration_ms: start.elapsed().as_millis() as u64,
            cancelled: false,
            error: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use uuid::Uuid;

    fn temp_home() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("alpha-ollama-test-{}", Uuid::new_v4().simple()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    async fn spawn_mock_ollama(
        tags_models: Vec<Value>,
        running_models: Vec<Value>,
        reply_text: &'static str,
        delay_ms: u64,
    ) -> (String, Arc<Mutex<Vec<(String, String)>>>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let seen_bg = Arc::clone(&seen);

        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else { break };
                let tags = tags_models.clone();
                let running = running_models.clone();
                let seen_req = Arc::clone(&seen_bg);
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 65536];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    if n == 0 { return; }
                    let raw = String::from_utf8_lossy(&buf[..n]).to_string();
                    let first_line = raw.lines().next().unwrap_or("");
                    let path = first_line.split_whitespace().nth(1).unwrap_or("/");
                    let body = raw.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
                    seen_req.lock().unwrap().push((path.to_string(), body.clone()));
                    if path == "/api/chat" && delay_ms > 0 {
                        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                    }
                    let (status, resp_body) = if path == "/api/version" {
                        ("200 OK", json!({ "version": "0.12.0-mock" }).to_string())
                    } else if path == "/api/tags" {
                        ("200 OK", json!({ "models": tags }).to_string())
                    } else if path == "/api/ps" {
                        ("200 OK", json!({ "models": running }).to_string())
                    } else if path == "/api/generate" {
                        ("200 OK", json!({ "model": "ok", "done": true }).to_string())
                    } else if path == "/api/chat" {
                        if body.contains("\"stream\":true") {
                            let chunk = format!(
                                "{}\n{}\n",
                                json!({ "message": { "role": "assistant", "content": reply_text }, "done": false }),
                                json!({ "message": { "role": "assistant", "content": "" }, "done": true, "done_reason": "stop", "prompt_eval_count": 5, "eval_count": 4 })
                            );
                            let hdr = format!(
                                "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                chunk.len()
                            );
                            let _ = sock.write_all(hdr.as_bytes()).await;
                            let _ = sock.write_all(chunk.as_bytes()).await;
                            return;
                        }
                        if body.contains("missing-model") {
                            ("404 Not Found", json!({ "error": "model not found" }).to_string())
                        } else {
                            (
                                "200 OK",
                                json!({
                                    "message": { "role": "assistant", "content": reply_text },
                                    "done": true,
                                    "done_reason": "stop",
                                    "prompt_eval_count": 10,
                                    "eval_count": 6
                                })
                                .to_string(),
                            )
                        }
                    } else {
                        ("404 Not Found", "{}".to_string())
                    };
                    let hdr = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        resp_body.len()
                    );
                    let _ = sock.write_all(hdr.as_bytes()).await;
                    let _ = sock.write_all(resp_body.as_bytes()).await;
                });
            }
        });

        (format!("http://127.0.0.1:{}", addr.port()), seen)
    }

    #[test]
    fn enforces_loopback_and_persists_config() {
        let dir = temp_home();
        assert!(is_loopback_endpoint("http://localhost:11434"));
        assert!(is_loopback_endpoint("http://127.0.0.1:11434"));
        assert!(!is_loopback_endpoint("https://api.openai.com/v1"));

        let bad = save_config(
            &dir,
            OllamaConfig {
                endpoint: "https://example.com".to_string(),
                local_only_enforced: true,
                ..Default::default()
            },
        );
        assert!(bad.is_err());

        let saved = save_config(
            &dir,
            OllamaConfig {
                vision_model: "qwen3-vl:2b".to_string(),
                reasoning_model: "qwen3.5:2b".to_string(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(saved.vision_model, "qwen3-vl:2b");
        assert_eq!(load_config(&dir).reasoning_model, "qwen3.5:2b");
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn ollama_unavailable_and_model_missing_report_honestly() {
        let dir = temp_home();
        let mgr = OllamaManager::new(dir.clone());
        mgr.update_config(OllamaConfig {
            endpoint: "http://127.0.0.1:1".to_string(),
            ..Default::default()
        })
        .unwrap();
        let st = mgr.get_status().await;
        assert!(!st.reachable);
        let r = mgr.chat(ModelRole::Vision, None, vec![], 0.1, None, None).await;
        assert!(!r.ok);
        assert!(r.error.unwrap().contains("No cloud fallback"));

        // One model installed, one missing
        let (ep, _) = spawn_mock_ollama(
            vec![json!({ "name": "qwen3-vl:2b", "size": 1_500_000_000u64, "details": { "family": "qwen3vl" } })],
            vec![],
            "ok",
            0,
        )
        .await;
        mgr.update_config(OllamaConfig { endpoint: ep, ..Default::default() }).unwrap();
        let st2 = mgr.get_status().await;
        assert!(st2.reachable);
        assert!(st2.vision_model_installed);
        assert!(!st2.reasoning_model_installed);
        let r2 = mgr.chat(ModelRole::Reasoning, None, vec![], 0.2, None, None).await;
        assert!(!r2.ok);
        assert!(r2.error.unwrap().contains("qwen3.5:2b"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn dual_model_routing_multimodal_format_single_swap_stream_and_cancel() {
        let dir = temp_home();
        let (ep, seen) = spawn_mock_ollama(
            vec![
                json!({ "name": "qwen3-vl:2b", "size": 1_600_000_000u64, "details": { "family": "qwen3vl" } }),
                json!({ "name": "qwen3.5:2b", "size": 1_500_000_000u64, "details": { "family": "qwen3" } }),
            ],
            vec![json!({ "name": "qwen3.5:2b", "size": 1_500_000_000u64, "size_vram": 1_400_000_000u64 })],
            "visual-ok",
            0,
        )
        .await;
        let mgr = OllamaManager::new(dir.clone());
        mgr.update_config(OllamaConfig {
            endpoint: ep,
            dual_model_mode: false,
            ..Default::default()
        })
        .unwrap();

        // Vision request strips data URL prefix, sends multimodal `images: [...]`, AND unloads idle reasoning model!
        let mut streamed = String::new();
        let mut cb = |d: &str| streamed.push_str(d);
        let resp = mgr
            .chat(
                ModelRole::Vision,
                None,
                vec![OllamaChatMessage {
                    role: "user".to_string(),
                    content: "What is visible?".to_string(),
                    images: vec!["data:image/png;base64,iVBORw0KGgo=".to_string()],
                }],
                0.1,
                None,
                Some(&mut cb),
            )
            .await;
        assert!(resp.ok);
        assert_eq!(streamed, "visual-ok");

        let reqs = seen.lock().unwrap().clone();
        assert!(
            reqs.iter().any(|(p, b)| p == "/api/generate" && b.contains("\"keep_alive\":0") && b.contains("qwen3.5:2b")),
            "expected single-model unload of idle qwen3.5:2b before loading qwen3-vl:2b"
        );
        let chat_req = reqs.iter().find(|(p, _)| p == "/api/chat").unwrap();
        assert!(chat_req.1.contains("\"images\":[\"iVBORw0KGgo=\"]"));
        assert!(!chat_req.1.contains("data:image/png;base64,"));

        // Wrong model ID returns HTTP 404 honestly
        let bad = mgr
            .chat(ModelRole::Reasoning, Some("missing-model"), vec![], 0.1, None, None)
            .await;
        assert!(!bad.ok);
        assert!(bad.error.unwrap().contains("404"));

        // Cancellation short-circuits cleanly
        let cancel = Arc::new(AtomicBool::new(true));
        let cancelled = mgr
            .chat(ModelRole::Vision, None, vec![], 0.1, Some(&cancel), None)
            .await;
        assert!(!cancelled.ok);
        assert!(cancelled.cancelled);

        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn inference_timeout_triggers_cleanly() {
        let dir = temp_home();
        let (ep, _) = spawn_mock_ollama(
            vec![json!({ "name": "qwen3.5:2b", "size": 1_500_000_000u64 })],
            vec![],
            "late",
            6000,
        )
        .await;
        let mgr = OllamaManager::new(dir.clone());
        mgr.update_config(OllamaConfig {
            endpoint: ep,
            inference_timeout_secs: 5,
            dual_model_mode: true,
            ..Default::default()
        })
        .unwrap();
        let resp = mgr.chat(ModelRole::Reasoning, None, vec![], 0.1, None, None).await;
        assert!(!resp.ok);
        assert!(resp.error.unwrap().contains("timed out"));
        let _ = fs::remove_dir_all(&dir);
    }
}
