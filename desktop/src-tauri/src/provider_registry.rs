//! Universal model & provider registry covering the 12 Phase 2 provider families
//! plus user-defined custom OpenAI-compatible endpoints.
//!
//! API keys are NEVER stored in `desktop-providers.json`; only `api_key_ref`
//! (environment variable / keyring lookup key) is persisted.

use crate::mcp_config::{strip_utf8_bom, write_json_atomic};
use crate::secret_store::{keyring_has_secret, legacy_secret_keys};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::time::Duration;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProviderCapabilities {
    pub streaming: bool,
    pub tool_calling: bool,
    pub vision: bool,
    pub structured_output: bool,
    pub context_window: usize,
    pub output_limit: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProviderRegistryEntry {
    pub id: String,
    pub name: String,
    pub description: String,
    pub protocol: String,
    pub base_url: String,
    pub env_var: String,
    pub configured: bool,
    pub local: bool,
    pub custom: bool,
    pub default_model: String,
    pub capabilities: ProviderCapabilities,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CustomProviderConfig {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub protocol: String,
    pub env_var: String,
    pub default_model: String,
    #[serde(default)]
    pub streaming: bool,
    #[serde(default)]
    pub tool_calling: bool,
    #[serde(default)]
    pub vision: bool,
    #[serde(default)]
    pub structured_output: bool,
    #[serde(default = "default_ctx")]
    pub context_window: usize,
    #[serde(default = "default_out")]
    pub output_limit: usize,
    #[serde(default)]
    pub local: bool,
}

fn default_ctx() -> usize {
    32_768
}
fn default_out() -> usize {
    4_096
}

#[derive(Clone, Debug, Serialize)]
pub struct ProviderProbeResult {
    pub provider_id: String,
    pub reachable: bool,
    pub status_code: Option<u16>,
    pub discovered_models: Vec<String>,
    pub message: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DiscoveredModelInfo {
    pub id: String,
    pub name: String,
    pub context_length: Option<usize>,
    pub supports_vision: Option<bool>,
    pub supports_tools: Option<bool>,
    pub supports_streaming: Option<bool>,
    pub pricing_input_per_m: Option<f64>,
    pub pricing_output_per_m: Option<f64>,
    pub inference_providers: Vec<String>,
    pub owned_by: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModelDiscoveryResult {
    pub provider_id: String,
    pub endpoint: String,
    pub reachable: bool,
    pub status_code: Option<u16>,
    pub models: Vec<DiscoveredModelInfo>,
    pub message: String,
}

struct BuiltinProviderSpec {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    protocol: &'static str,
    base_url: &'static str,
    env_var: &'static str,
    local: bool,
    default_model: &'static str,
    streaming: bool,
    tool_calling: bool,
    vision: bool,
    structured_output: bool,
    context_window: usize,
    output_limit: usize,
}

const BUILTIN_PROVIDERS: [BuiltinProviderSpec; 14] = [
    BuiltinProviderSpec {
        id: "openai",
        name: "OpenAI / Codex",
        description: "GPT & Codex models via API key or OAuth",
        protocol: "openai_responses",
        base_url: "https://api.openai.com/v1",
        env_var: "OPENAI_API_KEY",
        local: false,
        default_model: "gpt-5",
        streaming: true,
        tool_calling: true,
        vision: true,
        structured_output: true,
        context_window: 200_000,
        output_limit: 32_768,
    },
    BuiltinProviderSpec {
        id: "anthropic",
        name: "Anthropic Claude",
        description: "Claude models via API key or CLI login",
        protocol: "anthropic_messages",
        base_url: "https://api.anthropic.com/v1",
        env_var: "ANTHROPIC_API_KEY",
        local: false,
        default_model: "claude-sonnet-4-5",
        streaming: true,
        tool_calling: true,
        vision: true,
        structured_output: false,
        context_window: 200_000,
        output_limit: 16_384,
    },
    BuiltinProviderSpec {
        id: "gemini",
        name: "Google Gemini",
        description: "Gemini multimodal & coding models",
        protocol: "gemini_native",
        base_url: "https://generativelanguage.googleapis.com/v1beta",
        env_var: "GEMINI_API_KEY",
        local: false,
        default_model: "gemini-2.5-pro",
        streaming: true,
        tool_calling: true,
        vision: true,
        structured_output: true,
        context_window: 1_000_000,
        output_limit: 65_536,
    },
    BuiltinProviderSpec {
        id: "deepseek",
        name: "DeepSeek",
        description: "DeepSeek chat & reasoning endpoints",
        protocol: "openai_compatible",
        base_url: "https://api.deepseek.com/v1",
        env_var: "DEEPSEEK_API_KEY",
        local: false,
        default_model: "deepseek-chat",
        streaming: true,
        tool_calling: true,
        vision: false,
        structured_output: true,
        context_window: 128_000,
        output_limit: 8_192,
    },
    BuiltinProviderSpec {
        id: "mistral",
        name: "Mistral AI",
        description: "Mistral Codestral & frontier models",
        protocol: "openai_compatible",
        base_url: "https://api.mistral.ai/v1",
        env_var: "MISTRAL_API_KEY",
        local: false,
        default_model: "codestral-latest",
        streaming: true,
        tool_calling: true,
        vision: false,
        structured_output: true,
        context_window: 128_000,
        output_limit: 8_192,
    },
    BuiltinProviderSpec {
        id: "openrouter",
        name: "OpenRouter",
        description: "Multi-vendor OpenAI-compatible router",
        protocol: "openai_compatible",
        base_url: "https://openrouter.ai/api/v1",
        env_var: "OPENROUTER_API_KEY",
        local: false,
        default_model: "openrouter/auto",
        streaming: true,
        tool_calling: true,
        vision: false,
        structured_output: false,
        context_window: 128_000,
        output_limit: 8_192,
    },
    BuiltinProviderSpec {
        id: "ollama",
        name: "Ollama (Local)",
        description: "Local models with zero cloud egress",
        protocol: "ollama_native",
        base_url: "http://127.0.0.1:11434",
        env_var: "OLLAMA_HOST",
        local: true,
        default_model: "qwen2.5-coder",
        streaming: true,
        tool_calling: false,
        vision: false,
        structured_output: true,
        context_window: 32_768,
        output_limit: 4_096,
    },
    BuiltinProviderSpec {
        id: "lm_studio",
        name: "LM Studio (Local)",
        description: "Local OpenAI-compatible desktop server",
        protocol: "openai_compatible",
        base_url: "http://127.0.0.1:1234/v1",
        env_var: "LM_STUDIO_BASE_URL",
        local: true,
        default_model: "local-model",
        streaming: true,
        tool_calling: false,
        vision: false,
        structured_output: false,
        context_window: 32_768,
        output_limit: 4_096,
    },
    BuiltinProviderSpec {
        id: "groq",
        name: "Groq",
        description: "Low-latency OpenAI-compatible inference",
        protocol: "openai_compatible",
        base_url: "https://api.groq.com/openai/v1",
        env_var: "GROQ_API_KEY",
        local: false,
        default_model: "openai/gpt-oss-120b",
        streaming: true,
        tool_calling: true,
        vision: false,
        structured_output: true,
        context_window: 128_000,
        output_limit: 8_192,
    },
    BuiltinProviderSpec {
        id: "together",
        name: "Together AI",
        description: "Hosted open-weights OpenAI-compatible API",
        protocol: "openai_compatible",
        base_url: "https://api.together.xyz/v1",
        env_var: "TOGETHER_API_KEY",
        local: false,
        default_model: "meta-llama/Llama-3.3-70B-Instruct-Turbo",
        streaming: true,
        tool_calling: true,
        vision: false,
        structured_output: true,
        context_window: 128_000,
        output_limit: 8_192,
    },
    BuiltinProviderSpec {
        id: "fireworks",
        name: "Fireworks AI",
        description: "Fast hosted open-weights inference",
        protocol: "openai_compatible",
        base_url: "https://api.fireworks.ai/inference/v1",
        env_var: "FIREWORKS_API_KEY",
        local: false,
        default_model: "accounts/fireworks/models/llama-v3p3-70b-instruct",
        streaming: true,
        tool_calling: true,
        vision: false,
        structured_output: true,
        context_window: 128_000,
        output_limit: 8_192,
    },
    BuiltinProviderSpec {
        id: "huggingface",
        name: "Hugging Face Inference",
        description: "OpenAI-compatible Hugging Face Inference Providers router",
        protocol: "openai_compatible",
        base_url: "https://router.huggingface.co/v1",
        env_var: "HF_TOKEN",
        local: false,
        default_model: "meta-llama/Llama-3.3-70B-Instruct",
        streaming: true,
        tool_calling: false,
        vision: false,
        structured_output: false,
        context_window: 128_000,
        output_limit: 8_192,
    },
    BuiltinProviderSpec {
        id: "zai",
        name: "Z.AI GLM",
        description: "Z.AI GLM coding & reasoning models (OpenAI-compatible)",
        protocol: "openai_compatible",
        base_url: "https://api.z.ai/api/paas/v4",
        env_var: "ZAI_API_KEY",
        local: false,
        default_model: "glm-4.7",
        streaming: true,
        tool_calling: true,
        vision: false,
        structured_output: false,
        context_window: 200_000,
        output_limit: 16_384,
    },
    BuiltinProviderSpec {
        id: "nararouter",
        name: "NaraRouter",
        description: "Configurable NaraRouter OpenAI-compatible gateway",
        protocol: "openai_compatible",
        base_url: "https://router.bynara.id/v1",
        env_var: "NARAROUTER_API_KEY",
        local: false,
        default_model: "deepseek-v4.1-flash",
        streaming: true,
        tool_calling: false,
        vision: false,
        structured_output: false,
        context_window: 128_000,
        output_limit: 8_192,
    },
];

pub fn load_custom_providers(path: &Path) -> Vec<CustomProviderConfig> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(strip_utf8_bom(&raw)).unwrap_or_default()
}

pub fn save_custom_provider_to(path: &Path, mut cfg: CustomProviderConfig) -> Result<Vec<CustomProviderConfig>, String> {
    cfg.id = cfg.id.trim().to_ascii_lowercase().replace(' ', "-");
    cfg.name = cfg.name.trim().to_string();
    cfg.base_url = cfg.base_url.trim().trim_end_matches('/').to_string();
    cfg.env_var = cfg.env_var.trim().to_ascii_uppercase();
    if cfg.id.is_empty() || cfg.name.is_empty() {
        return Err("Provider id and name are required.".to_string());
    }
    if !(cfg.base_url.starts_with("http://") || cfg.base_url.starts_with("https://")) {
        return Err("Base URL must start with http:// or https://.".to_string());
    }
    if !cfg.id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) {
        return Err("Provider id may only contain ASCII letters, digits, '-' and '_'.".to_string());
    }
    if BUILTIN_PROVIDERS.iter().any(|b| b.id == cfg.id) {
        return Err(format!("Cannot overwrite built-in provider '{}'. Choose a unique custom id.", cfg.id));
    }
    if cfg.env_var.is_empty() {
        cfg.env_var = format!("ALPHA_CUSTOM_{}_API_KEY", cfg.id.to_ascii_uppercase().replace('-', "_"));
    }

    let mut list = load_custom_providers(path);
    list.retain(|item| item.id != cfg.id);
    list.push(cfg);
    write_json_atomic(path, &list)?;
    Ok(list)
}

pub fn remove_custom_provider_from(path: &Path, provider_id: &str) -> Result<Vec<CustomProviderConfig>, String> {
    let mut list = load_custom_providers(path);
    let before = list.len();
    list.retain(|item| item.id != provider_id);
    if list.len() == before {
        return Err(format!("Custom provider '{provider_id}' not found."));
    }
    write_json_atomic(path, &list)?;
    Ok(list)
}

pub fn build_provider_registry(alpha_home: &Path, legacy_secrets_path: &Path) -> Vec<ProviderRegistryEntry> {
    let legacy_keys = legacy_secret_keys(legacy_secrets_path);
    let has_auth_file = alpha_home.join("auth.json").is_file()
        || alpha_home.join(".auth.json").is_file()
        || alpha_home.join(".openai-auth.json").is_file();

    let mut entries = Vec::new();
    for spec in BUILTIN_PROVIDERS {
        let env_present = std::env::var(spec.env_var)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false);
        let in_keyring = !spec.local && keyring_has_secret(spec.env_var);
        let in_legacy = legacy_keys.contains(spec.env_var);
        let configured = env_present
            || in_keyring
            || in_legacy
            || (has_auth_file && (spec.id == "anthropic" || spec.id == "openai"));
        let base_url = match spec.id {
            "ollama" => std::env::var("OLLAMA_HOST")
                .ok()
                .map(|v| v.trim().trim_end_matches('/').to_string())
                .filter(|v| v.starts_with("http://") || v.starts_with("https://"))
                .unwrap_or_else(|| spec.base_url.to_string()),
            "lm_studio" => std::env::var("LM_STUDIO_BASE_URL")
                .ok()
                .map(|v| v.trim().trim_end_matches('/').to_string())
                .filter(|v| v.starts_with("http://") || v.starts_with("https://"))
                .unwrap_or_else(|| spec.base_url.to_string()),
            "nararouter" => std::env::var("NARAROUTER_BASE_URL")
                .ok()
                .map(|v| v.trim().trim_end_matches('/').to_string())
                .filter(|v| v.starts_with("http://") || v.starts_with("https://"))
                .unwrap_or_else(|| spec.base_url.to_string()),
            _ => spec.base_url.to_string(),
        };
        entries.push(ProviderRegistryEntry {
            id: spec.id.to_string(),
            name: spec.name.to_string(),
            description: spec.description.to_string(),
            protocol: spec.protocol.to_string(),
            base_url,
            env_var: spec.env_var.to_string(),
            configured,
            local: spec.local,
            custom: false,
            default_model: spec.default_model.to_string(),
            capabilities: ProviderCapabilities {
                streaming: spec.streaming,
                tool_calling: spec.tool_calling,
                vision: spec.vision,
                structured_output: spec.structured_output,
                context_window: spec.context_window,
                output_limit: spec.output_limit,
            },
        });
    }

    for custom in load_custom_providers(&alpha_home.join("desktop-providers.json")) {
        let env_present = std::env::var(&custom.env_var)
            .map(|v| !v.trim().is_empty())
            .unwrap_or(false);
        let in_keyring = !custom.local && keyring_has_secret(&custom.env_var);
        let in_legacy = legacy_keys.contains(&custom.env_var);
        entries.push(ProviderRegistryEntry {
            id: custom.id,
            name: custom.name,
            description: format!("Custom {} endpoint", custom.protocol),
            protocol: custom.protocol,
            base_url: custom.base_url,
            env_var: custom.env_var,
            configured: custom.local || env_present || in_keyring || in_legacy,
            local: custom.local,
            custom: true,
            default_model: custom.default_model,
            capabilities: ProviderCapabilities {
                streaming: custom.streaming,
                tool_calling: custom.tool_calling,
                vision: custom.vision,
                structured_output: custom.structured_output,
                context_window: custom.context_window,
                output_limit: custom.output_limit,
            },
        });
    }

    entries
}

/// Probe a provider endpoint honestly (model discovery for Ollama / OpenAI-compatible).
/// Never echoes API keys in errors or messages.
pub async fn probe_provider_endpoint(entry: &ProviderRegistryEntry) -> ProviderProbeResult {
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_millis(2500))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return ProviderProbeResult {
                provider_id: entry.id.clone(),
                reachable: false,
                status_code: None,
                discovered_models: Vec::new(),
                message: format!("HTTP client error: {e}"),
            };
        }
    };

    let url = if entry.protocol == "ollama_native" {
        format!("{}/api/tags", entry.base_url.trim_end_matches('/'))
    } else if entry.protocol == "anthropic_messages" {
        format!("{}/models", entry.base_url.trim_end_matches('/'))
    } else if entry.protocol == "gemini_native" {
        format!("{}/models", entry.base_url.trim_end_matches('/'))
    } else {
        format!("{}/models", entry.base_url.trim_end_matches('/'))
    };

    let mut req = client.get(&url);
    if !entry.local {
        if let Some(key) = std::env::var(&entry.env_var)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| crate::secret_store::get_secret_from_keyring(&entry.env_var))
        {
            if entry.protocol == "anthropic_messages" {
                req = req.header("x-api-key", key).header("anthropic-version", "2023-06-01");
            } else if entry.protocol == "gemini_native" {
                req = req.header("x-goog-api-key", key);
            } else {
                req = req.bearer_auth(key);
            }
        }
    }

    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            return ProviderProbeResult {
                provider_id: entry.id.clone(),
                reachable: false,
                status_code: None,
                discovered_models: Vec::new(),
                message: format!("Endpoint unreachable: {}", crate::logger::redact_secrets(&e.to_string())),
            };
        }
    };
    let status = resp.status();
    let code = status.as_u16();
    if !status.is_success() {
        return ProviderProbeResult {
            provider_id: entry.id.clone(),
            reachable: true,
            status_code: Some(code),
            discovered_models: Vec::new(),
            message: format!("Endpoint responded HTTP {code} (check credentials or endpoint URL)."),
        };
    }

    let body: Value = resp.json().await.unwrap_or(Value::Null);
    let mut models = Vec::new();
    if let Some(arr) = body.get("models").and_then(Value::as_array) {
        for item in arr {
            if let Some(name) = item.get("name").and_then(Value::as_str) {
                models.push(name.to_string());
            }
        }
    } else if let Some(arr) = body.get("data").and_then(Value::as_array) {
        for item in arr {
            if let Some(id) = item.get("id").and_then(Value::as_str) {
                models.push(id.to_string());
            }
        }
    }
    models.truncate(64);
    ProviderProbeResult {
        provider_id: entry.id.clone(),
        reachable: true,
        status_code: Some(code),
        message: if models.is_empty() {
            format!("Connected (HTTP {code}); no models returned.")
        } else {
            format!("Connected (HTTP {code}); discovered {} model(s).", models.len())
        },
        discovered_models: models,
    }
}

/// Parse real live model discovery payloads from OpenAI-compatible `/v1/models`
/// (including Hugging Face Inference Providers `router.huggingface.co/v1/models`),
/// Anthropic/Gemini `/models`, or Ollama `/api/tags`. Never fabricates model IDs.
pub fn parse_discovered_models_json(body: &Value) -> Vec<DiscoveredModelInfo> {
    let mut out = Vec::new();
    let arr = body
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| body.get("models").and_then(Value::as_array));
    let Some(items) = arr else {
        return out;
    };

    for item in items.iter().take(128) {
        let id = item
            .get("id")
            .and_then(Value::as_str)
            .or_else(|| item.get("name").and_then(Value::as_str))
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let Some(id) = id else {
            continue;
        };
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .or_else(|| item.get("displayName").and_then(Value::as_str))
            .unwrap_or(id)
            .to_string();

        let owned_by = item
            .get("owned_by")
            .and_then(Value::as_str)
            .map(str::to_string);

        let context_length = item
            .get("context_length")
            .or_else(|| item.get("inputTokenLimit"))
            .or_else(|| item.get("max_context_length"))
            .and_then(Value::as_u64)
            .map(|n| n as usize)
            .or_else(|| {
                item.get("providers")
                    .and_then(Value::as_array)
                    .and_then(|ps| {
                        ps.iter()
                            .filter_map(|p| p.get("context_length").and_then(Value::as_u64))
                            .max()
                    })
                    .map(|n| n as usize)
            });

        let mut supports_vision = None;
        let mut supports_tools = None;
        let mut supports_streaming = None;
        let mut inference_providers = Vec::new();
        let mut pricing_input_per_m = None;
        let mut pricing_output_per_m = None;

        // Hugging Face Router `architecture.input_modalities`
        if let Some(mods) = item
            .pointer("/architecture/input_modalities")
            .and_then(Value::as_array)
        {
            supports_vision = Some(mods.iter().any(|m| {
                m.as_str()
                    .map(|s| s.eq_ignore_ascii_case("image") || s.eq_ignore_ascii_case("vision"))
                    .unwrap_or(false)
            }));
        }
        // OpenAI-compatible / Hugging Face `providers[]` metadata
        if let Some(providers) = item.get("providers").and_then(Value::as_array) {
            for p in providers {
                if let Some(pname) = p.get("provider").and_then(Value::as_str) {
                    inference_providers.push(pname.to_string());
                }
                if p.get("supports_tools").and_then(Value::as_bool) == Some(true) {
                    supports_tools = Some(true);
                } else if supports_tools.is_none() {
                    if let Some(v) = p.get("supports_tools").and_then(Value::as_bool) {
                        supports_tools = Some(v);
                    }
                }
                if p.get("supports_structured_output").and_then(Value::as_bool).is_some()
                    && supports_streaming.is_none()
                {
                    supports_streaming = Some(true);
                }
                if pricing_input_per_m.is_none() {
                    pricing_input_per_m = p.pointer("/pricing/input").and_then(Value::as_f64);
                }
                if pricing_output_per_m.is_none() {
                    pricing_output_per_m = p.pointer("/pricing/output").and_then(Value::as_f64);
                }
            }
        }
        if let Some(params) = item.get("supported_parameters").and_then(Value::as_array) {
            if supports_tools.is_none() {
                supports_tools = Some(params.iter().any(|p| p.as_str() == Some("tools")));
            }
        }
        if pricing_input_per_m.is_none() {
            pricing_input_per_m = item
                .pointer("/pricing/input")
                .or_else(|| item.pointer("/pricing/prompt"))
                .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
        }
        if pricing_output_per_m.is_none() {
            pricing_output_per_m = item
                .pointer("/pricing/output")
                .or_else(|| item.pointer("/pricing/completion"))
                .and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())));
        }
        if item.get("details").is_some() && supports_streaming.is_none() {
            // Ollama `/api/tags` models support streaming by default.
            supports_streaming = Some(true);
        }

        out.push(DiscoveredModelInfo {
            id: id.to_string(),
            name,
            context_length,
            supports_vision,
            supports_tools,
            supports_streaming,
            pricing_input_per_m,
            pricing_output_per_m,
            inference_providers,
            owned_by,
        });
    }
    out
}

/// Live model discovery against the configured provider endpoint.
pub async fn discover_provider_models(entry: &ProviderRegistryEntry) -> ModelDiscoveryResult {
    let url = if entry.protocol == "ollama_native" {
        format!("{}/api/tags", entry.base_url.trim_end_matches('/'))
    } else {
        format!("{}/models", entry.base_url.trim_end_matches('/'))
    };
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .build()
    {
        Ok(c) => c,
        Err(e) => {
            return ModelDiscoveryResult {
                provider_id: entry.id.clone(),
                endpoint: url,
                reachable: false,
                status_code: None,
                models: Vec::new(),
                message: format!("HTTP client error: {e}"),
            };
        }
    };

    let mut req = client.get(&url);
    if !entry.local {
        if let Some(key) = std::env::var(&entry.env_var)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .or_else(|| crate::secret_store::get_secret_from_keyring(&entry.env_var))
        {
            if entry.protocol == "anthropic_messages" {
                req = req.header("x-api-key", key).header("anthropic-version", "2023-06-01");
            } else if entry.protocol == "gemini_native" {
                req = req.header("x-goog-api-key", key);
            } else {
                req = req.bearer_auth(key);
            }
        }
    }

    let resp = match req.send().await {
        Ok(r) => r,
        Err(e) => {
            return ModelDiscoveryResult {
                provider_id: entry.id.clone(),
                endpoint: url,
                reachable: false,
                status_code: None,
                models: Vec::new(),
                message: format!("Could not reach provider endpoint: {}", crate::logger::redact_secrets(&e.to_string())),
            };
        }
    };
    let code = resp.status().as_u16();
    if !resp.status().is_success() {
        return ModelDiscoveryResult {
            provider_id: entry.id.clone(),
            endpoint: url,
            reachable: true,
            status_code: Some(code),
            models: Vec::new(),
            message: format!("Provider returned HTTP {code}. Verify API key and endpoint permissions."),
        };
    }

    let body: Value = resp.json().await.unwrap_or(Value::Null);
    let models = parse_discovered_models_json(&body);
    ModelDiscoveryResult {
        provider_id: entry.id.clone(),
        endpoint: url,
        reachable: true,
        status_code: Some(code),
        message: if models.is_empty() {
            format!("Connected (HTTP {code}), but endpoint returned zero models.")
        } else {
            format!("Discovered {} live model(s) (HTTP {code}).", models.len())
        },
        models,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn parses_huggingface_and_ollama_model_discovery_payloads() {
        let hf_payload = serde_json::json!({
            "data": [
                {
                    "id": "Qwen/Qwen2.5-VL-72B-Instruct",
                    "owned_by": "Qwen",
                    "architecture": { "input_modalities": ["text", "image"] },
                    "providers": [
                        {
                            "provider": "hyperbolic",
                            "context_length": 131072,
                            "supports_tools": true,
                            "supports_structured_output": true,
                            "pricing": { "input": 0.4, "output": 0.8 }
                        }
                    ]
                }
            ]
        });
        let hf_models = parse_discovered_models_json(&hf_payload);
        assert_eq!(hf_models.len(), 1);
        assert_eq!(hf_models[0].id, "Qwen/Qwen2.5-VL-72B-Instruct");
        assert_eq!(hf_models[0].supports_vision, Some(true));
        assert_eq!(hf_models[0].supports_tools, Some(true));
        assert_eq!(hf_models[0].context_length, Some(131072));
        assert_eq!(hf_models[0].pricing_input_per_m, Some(0.4));
        assert_eq!(hf_models[0].inference_providers, vec!["hyperbolic"]);

        let ollama_payload = serde_json::json!({
            "models": [
                { "name": "qwen2.5-coder:7b", "details": { "family": "qwen2" } }
            ]
        });
        let ollama_models = parse_discovered_models_json(&ollama_payload);
        assert_eq!(ollama_models.len(), 1);
        assert_eq!(ollama_models[0].id, "qwen2.5-coder:7b");
        assert_eq!(ollama_models[0].supports_streaming, Some(true));
    }

    #[test]
    fn registry_includes_all_required_providers_and_custom_roundtrip() {
        let dir = std::env::temp_dir().join(format!("alpha-providers-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let custom_path = dir.join("desktop-providers.json");

        let bad = save_custom_provider_to(
            &custom_path,
            CustomProviderConfig {
                id: "openai".to_string(),
                name: "Dup".to_string(),
                base_url: "https://example.com/v1".to_string(),
                protocol: "openai_compatible".to_string(),
                env_var: String::new(),
                default_model: "m1".to_string(),
                streaming: true,
                tool_calling: false,
                vision: false,
                structured_output: false,
                context_window: 32000,
                output_limit: 4096,
                local: false,
            },
        );
        assert!(bad.is_err());

        save_custom_provider_to(
            &custom_path,
            CustomProviderConfig {
                id: "vllm-local".to_string(),
                name: "Local vLLM".to_string(),
                base_url: "http://127.0.0.1:8000/v1".to_string(),
                protocol: "openai_compatible".to_string(),
                env_var: "VLLM_KEY".to_string(),
                default_model: "qwen".to_string(),
                streaming: true,
                tool_calling: false,
                vision: false,
                structured_output: true,
                context_window: 65536,
                output_limit: 4096,
                local: true,
            },
        )
        .unwrap();

        let entries = build_provider_registry(&dir, &dir.join("desktop-secrets.env"));
        for required in [
            "openai", "anthropic", "gemini", "deepseek", "mistral", "openrouter",
            "ollama", "lm_studio", "groq", "together", "fireworks",
            "huggingface", "zai", "nararouter", "vllm-local",
        ] {
            assert!(entries.iter().any(|e| e.id == required), "missing {required}");
        }
        // Ollama must NOT falsely advertise tool_calling or vision unconditionally.
        let ollama = entries.iter().find(|e| e.id == "ollama").unwrap();
        assert!(!ollama.capabilities.tool_calling);
        assert!(!ollama.capabilities.vision);

        remove_custom_provider_from(&custom_path, "vllm-local").unwrap();
        let _ = fs::remove_dir_all(&dir);
    }
}
