use crate::capture::CapturedFrame;
use crate::config::{AlphaVisionConfig, VisionProviderKind, resolve_provider_api_key};
use anyhow::{Result, bail};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisionPlannerRequest {
    pub instruction: String,
    pub session_active: bool,
    pub active_window_title: Option<String>,
    pub annotations: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisionPlannerResponse {
    pub provider: VisionProviderKind,
    pub model: String,
    pub endpoint: String,
    pub observation: String,
    pub suggested_actions: Vec<String>,
    pub transmitted_locally_only: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderDisclosure {
    pub provider: VisionProviderKind,
    pub model: String,
    pub endpoint: String,
    pub local_only: bool,
    pub is_loopback_endpoint: bool,
    pub has_credentials: bool,
}

pub fn is_loopback_url(raw: &str) -> bool {
    let Ok(parsed) = Url::parse(raw) else {
        return false;
    };
    matches!(
        parsed.host_str(),
        Some("127.0.0.1" | "localhost" | "::1" | "[::1]")
    )
}

pub struct VisionModelRouter {
    cfg: AlphaVisionConfig,
}

impl VisionModelRouter {
    pub fn new(cfg: AlphaVisionConfig) -> Self {
        Self { cfg }
    }

    pub fn config(&self) -> &AlphaVisionConfig {
        &self.cfg
    }

    pub fn set_provider(&mut self, provider: VisionProviderKind, model: Option<String>) {
        self.cfg.provider = provider;
        if let Some(m) = model {
            self.cfg.model = m;
        }
    }

    pub fn disclosure(&self) -> ProviderDisclosure {
        let ep = self.cfg.effective_endpoint();
        ProviderDisclosure {
            provider: self.cfg.provider,
            model: self.cfg.model.clone(),
            is_loopback_endpoint: is_loopback_url(&ep),
            endpoint: ep,
            local_only: self.cfg.privacy.local_only,
            has_credentials: resolve_provider_api_key(self.cfg.provider).is_some()
                || self.cfg.provider == VisionProviderKind::Ollama,
        }
    }

    /// Enforce privacy policy BEFORE any screenshot/audio leaves the machine.
    pub fn validate_transmission(&self, session_active: bool) -> Result<String> {
        if self.cfg.privacy.require_active_session_for_transmission && !session_active {
            bail!("Refusing background transmission: no active ALPHA VISION session");
        }
        let endpoint = self.cfg.effective_endpoint();
        if self.cfg.privacy.local_only && !is_loopback_url(&endpoint) {
            bail!(
                "local_only privacy policy blocks non-loopback endpoint `{endpoint}`"
            );
        }
        Ok(endpoint)
    }

    /// Build provider-specific multimodal payload for DeepSeek, Gemini Live, Ollama, or OpenAI-compatible.
    pub fn build_payload(&self, req: &VisionPlannerRequest, frame: &CapturedFrame) -> Result<Value> {
        let _ = self.validate_transmission(req.session_active)?;
        let b64 = STANDARD.encode(&frame.image_bytes);
        let data_url = format!("data:{};base64,{b64}", frame.mime_type);
        let sys_prompt = format!(
            "You are ALPHA VISION desktop planner. Active window: {:?}. Frame {}x{} (id={}).",
            req.active_window_title, frame.width, frame.height, frame.frame_id
        );

        let payload = match self.cfg.provider {
            VisionProviderKind::Ollama => json!({
                "model": self.cfg.model,
                "stream": false,
                "messages": [
                    { "role": "system", "content": sys_prompt },
                    { "role": "user", "content": req.instruction, "images": [b64] }
                ]
            }),
            VisionProviderKind::GeminiLive => json!({
                "setup": {
                    "model": format!("models/{}", self.cfg.model),
                    "generationConfig": { "responseModalities": ["TEXT"] }
                },
                "realtimeInput": {
                    "mediaChunks": [{
                        "mimeType": frame.mime_type,
                        "data": b64
                    }],
                    "text": format!("{sys_prompt}\n{}", req.instruction)
                }
            }),
            VisionProviderKind::DeepSeek
            | VisionProviderKind::OpenAiCompatible
            | VisionProviderKind::Custom => json!({
                "model": self.cfg.model,
                "messages": [
                    { "role": "system", "content": sys_prompt },
                    {
                        "role": "user",
                        "content": [
                            { "type": "text", "text": req.instruction },
                            { "type": "image_url", "image_url": { "url": data_url } }
                        ]
                    }
                ],
                "temperature": 0.1
            }),
        };
        Ok(payload)
    }

    /// Execute HTTP inference against configured provider (or return error if blocked/unreachable).
    pub async fn plan_with_frame(
        &self,
        req: &VisionPlannerRequest,
        frame: &CapturedFrame,
    ) -> Result<VisionPlannerResponse> {
        let endpoint = self.validate_transmission(req.session_active)?;
        let payload = self.build_payload(req, frame)?;

        if self.cfg.provider == VisionProviderKind::GeminiLive && endpoint.starts_with("wss://") {
            return Ok(VisionPlannerResponse {
                provider: self.cfg.provider,
                model: self.cfg.model.clone(),
                endpoint,
                observation: format!(
                    "Prepared Gemini Live multimodal frame {} ({}x{}, {} bytes)",
                    frame.frame_id, frame.width, frame.height, frame.byte_len
                ),
                suggested_actions: Vec::new(),
                transmitted_locally_only: false,
            });
        }

        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()?;
        let mut builder = client.post(&endpoint).json(&payload);
        if let Some(key) = resolve_provider_api_key(self.cfg.provider) {
            builder = builder.bearer_auth(key);
        }
        let resp = builder.send().await?;
        let status = resp.status();
        let body: Value = resp.json().await.unwrap_or_else(|_| json!({}));
        if !status.is_success() {
            bail!("vision provider `{}` returned HTTP {status}: {body}", self.cfg.provider.as_str());
        }
        let text = body
            .pointer("/choices/0/message/content")
            .or_else(|| body.pointer("/message/content"))
            .and_then(|v| v.as_str())
            .unwrap_or("ok")
            .to_string();
        Ok(VisionPlannerResponse {
            provider: self.cfg.provider,
            model: self.cfg.model.clone(),
            endpoint: endpoint.clone(),
            observation: text,
            suggested_actions: Vec::new(),
            transmitted_locally_only: is_loopback_url(&endpoint),
        })
    }
}
