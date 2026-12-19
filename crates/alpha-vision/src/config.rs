use alpha_config_types::VisionConfig;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisionProviderKind {
    DeepSeek,
    GeminiLive,
    Ollama,
    OpenAiCompatible,
    Custom,
}

impl VisionProviderKind {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "deepseek" => Self::DeepSeek,
            "gemini" | "gemini_live" | "gemini-live" => Self::GeminiLive,
            "ollama" => Self::Ollama,
            "openai" | "openai_compatible" | "openai-compatible" => Self::OpenAiCompatible,
            _ => Self::Custom,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::DeepSeek => "deepseek",
            Self::GeminiLive => "gemini_live",
            Self::Ollama => "ollama",
            Self::OpenAiCompatible => "openai_compatible",
            Self::Custom => "custom",
        }
    }

    pub fn default_endpoint(&self) -> &'static str {
        match self {
            Self::DeepSeek => "https://api.deepseek.com/v1/chat/completions",
            Self::GeminiLive => {
                "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1alpha.GenerativeService.BidiGenerateContent"
            }
            Self::Ollama => "http://127.0.0.1:11434/api/chat",
            Self::OpenAiCompatible => "https://api.openai.com/v1/chat/completions",
            Self::Custom => "http://127.0.0.1:8080/v1/chat/completions",
        }
    }

    pub fn is_local_default(&self) -> bool {
        matches!(self, Self::Ollama)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImageEncoding {
    Png,
    Jpeg,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureConfig {
    pub max_width: u32,
    pub max_height: u32,
    pub encoding: ImageEncoding,
    pub jpeg_quality: u8,
    pub exclude_hud: bool,
    pub on_demand_only: bool,
}

impl Default for CaptureConfig {
    fn default() -> Self {
        Self {
            max_width: 1920,
            max_height: 1080,
            encoding: ImageEncoding::Png,
            jpeg_quality: 85,
            exclude_hud: true,
            on_demand_only: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisionSafetyConfig {
    pub max_actions_per_session: u32,
    pub max_frame_age_ms: u64,
    pub double_escape_window_ms: u64,
    pub physical_takeover_cursor_delta_px: i32,
    pub require_window_geometry_match: bool,
    pub max_audit_entries: usize,
}

impl Default for VisionSafetyConfig {
    fn default() -> Self {
        Self {
            max_actions_per_session: 100,
            max_frame_age_ms: 15_000,
            double_escape_window_ms: 600,
            physical_takeover_cursor_delta_px: 12,
            require_window_geometry_match: true,
            max_audit_entries: 512,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyPolicy {
    pub local_only: bool,
    pub require_active_session_for_transmission: bool,
    pub excluded_apps: Vec<String>,
    pub blocked_apps: Vec<String>,
    pub excluded_title_patterns: Vec<String>,
    pub retention_summary: String,
}

impl Default for PrivacyPolicy {
    fn default() -> Self {
        Self {
            local_only: false,
            require_active_session_for_transmission: true,
            excluded_apps: vec![
                "1Password".to_string(),
                "Bitwarden".to_string(),
                "KeePassXC".to_string(),
            ],
            blocked_apps: vec![
                "1Password".to_string(),
                "Bitwarden".to_string(),
                "KeePassXC".to_string(),
                "Keychain Access".to_string(),
            ],
            excluded_title_patterns: vec![
                "Private Browsing".to_string(),
                "InPrivate".to_string(),
            ],
            retention_summary: "Captures are held only in bounded in-memory buffers for the active session and cleared on stop; no background capture.".to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceMode {
    TextOnly,
    LocalWhisper,
    GeminiLiveAudio,
    AlphaVoiceBridge,
}

impl VoiceMode {
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "local_whisper" | "whisper" => Self::LocalWhisper,
            "gemini_live_audio" | "gemini_live" => Self::GeminiLiveAudio,
            "alpha_voice_bridge" | "voice_bridge" => Self::AlphaVoiceBridge,
            _ => Self::TextOnly,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::TextOnly => "text_only",
            Self::LocalWhisper => "local_whisper",
            Self::GeminiLiveAudio => "gemini_live_audio",
            Self::AlphaVoiceBridge => "alpha_voice_bridge",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceConfig {
    pub mode: VoiceMode,
    pub whisper_endpoint: Option<String>,
    pub whisper_binary: Option<String>,
}

impl Default for VoiceConfig {
    fn default() -> Self {
        Self {
            mode: VoiceMode::TextOnly,
            whisper_endpoint: None,
            whisper_binary: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GpuGroundingWorkerConfig {
    pub enabled: bool,
    pub endpoint: String,
    pub model: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlphaVisionConfig {
    pub enabled: bool,
    pub provider: VisionProviderKind,
    pub model: String,
    pub endpoint_override: Option<String>,
    pub capture: CaptureConfig,
    pub safety: VisionSafetyConfig,
    pub privacy: PrivacyPolicy,
    pub voice: VoiceConfig,
    pub gpu_worker: Option<GpuGroundingWorkerConfig>,
}

impl Default for AlphaVisionConfig {
    fn default() -> Self {
        Self::from_vision_config(&VisionConfig::default())
    }
}

impl AlphaVisionConfig {
    pub fn from_vision_config(cfg: &VisionConfig) -> Self {
        let mut enabled = cfg.enabled;
        if let Ok(v) = alpha_env::var("ALPHA_VISION_ENABLED") {
            if matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes") {
                enabled = true;
            }
        }
        Self {
            enabled,
            provider: VisionProviderKind::parse(&cfg.provider),
            model: cfg.model.clone(),
            endpoint_override: cfg.endpoint.clone(),
            capture: CaptureConfig {
                exclude_hud: cfg.hud_exclusion,
                ..CaptureConfig::default()
            },
            safety: VisionSafetyConfig {
                max_actions_per_session: cfg.max_actions_per_session,
                ..VisionSafetyConfig::default()
            },
            privacy: PrivacyPolicy {
                local_only: cfg.local_only,
                excluded_apps: cfg.excluded_apps.clone(),
                blocked_apps: cfg.blocked_apps.clone(),
                ..PrivacyPolicy::default()
            },
            voice: VoiceConfig {
                mode: VoiceMode::parse(&cfg.voice_mode),
                ..VoiceConfig::default()
            },
            gpu_worker: None,
        }
    }

    pub fn effective_endpoint(&self) -> String {
        if let Some(ep) = &self.endpoint_override {
            return ep.clone();
        }
        if self.provider == VisionProviderKind::Ollama {
            if let Ok(host) = alpha_env::var("OLLAMA_HOST") {
                let base = host.trim_end_matches('/');
                return format!("{base}/api/chat");
            }
        }
        self.provider.default_endpoint().to_string()
    }
}

/// Resolve credentials from existing ALPHA CODE / standard provider env vars
/// without duplicating API keys.
pub fn resolve_provider_api_key(provider: VisionProviderKind) -> Option<String> {
    if let Ok(v) = alpha_env::var("ALPHA_VISION_API_KEY") {
        if !v.trim().is_empty() {
            return Some(v);
        }
    }
    let keys: &[&str] = match provider {
        VisionProviderKind::DeepSeek => &["DEEPSEEK_API_KEY"],
        VisionProviderKind::GeminiLive => &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
        VisionProviderKind::Ollama => return None,
        VisionProviderKind::OpenAiCompatible | VisionProviderKind::Custom => {
            &["OPENAI_API_KEY", "ALPHA_API_KEY"]
        }
    };
    for key in keys {
        if let Ok(v) = alpha_env::var(key) {
            if !v.trim().is_empty() {
                return Some(v);
            }
        }
    }
    None
}
