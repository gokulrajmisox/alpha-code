use crate::privacy::{check_remote_embedding_allowed, is_loopback_endpoint};
use crate::types::PrivacySettings;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EmbeddingError {
    #[error("embedding provider is disabled (lexical-only mode)")]
    Disabled,
    #[error("embedding operation cancelled")]
    Cancelled,
    #[error("privacy policy blocked embedding request: {0}")]
    PrivacyBlocked(String),
    #[error("dimension mismatch: expected {expected}, got {actual}")]
    DimensionMismatch { expected: usize, actual: usize },
    #[error("invalid vector: {0}")]
    InvalidVector(String),
    #[error("provider HTTP/network error: {0}")]
    Provider(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EmbeddingModelInfo {
    pub provider: String,
    pub model_id: String,
    pub endpoint: Option<String>,
    pub dimensions: Option<usize>,
    pub max_batch_size: usize,
    pub is_local: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReembedMigrationPlan {
    pub collection_id: String,
    pub old_model_id: String,
    pub old_dimensions: Option<usize>,
    pub new_model_id: String,
    pub new_dimensions: Option<usize>,
    pub items_to_reembed: usize,
    pub required: bool,
    pub reason: String,
}

pub fn build_reembed_plan(
    collection_id: &str,
    old_model_id: &str,
    old_dims: Option<usize>,
    new_model_id: &str,
    new_dims: Option<usize>,
    item_count: usize,
) -> ReembedMigrationPlan {
    let model_changed = old_model_id != new_model_id;
    let dims_changed = old_dims.is_some() && new_dims.is_some() && old_dims != new_dims;
    let required = model_changed || dims_changed;
    let reason = if dims_changed {
        format!(
            "Vector dimension changed from {:?} to {:?}; vectors cannot be mixed and must be re-embedded.",
            old_dims, new_dims
        )
    } else if model_changed {
        format!(
            "Embedding model changed from '{old_model_id}' to '{new_model_id}'; re-embedding is required to keep cosine similarity valid."
        )
    } else {
        "Embedding model and dimensions match existing collection.".to_string()
    };
    ReembedMigrationPlan {
        collection_id: collection_id.to_string(),
        old_model_id: old_model_id.to_string(),
        old_dimensions: old_dims,
        new_model_id: new_model_id.to_string(),
        new_dimensions: new_dims,
        items_to_reembed: if required { item_count } else { 0 },
        required,
        reason,
    }
}

pub trait EmbeddingProvider: Send + Sync {
    fn info(&self) -> EmbeddingModelInfo;
    fn embed_batch_blocking(
        &self,
        texts: &[String],
        expected_dims: Option<usize>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Vec<Vec<f32>>, EmbeddingError>;
}

/// Honest offline provider when no embedding backend is configured.
/// Never synthesizes fake vectors.
pub struct LexicalOnlyProvider;

impl EmbeddingProvider for LexicalOnlyProvider {
    fn info(&self) -> EmbeddingModelInfo {
        EmbeddingModelInfo {
            provider: "lexical_only".to_string(),
            model_id: "none".to_string(),
            endpoint: None,
            dimensions: None,
            max_batch_size: 0,
            is_local: true,
        }
    }

    fn embed_batch_blocking(
        &self,
        _texts: &[String],
        _expected_dims: Option<usize>,
        _cancel: Option<&AtomicBool>,
    ) -> Result<Vec<Vec<f32>>, EmbeddingError> {
        Err(EmbeddingError::Disabled)
    }
}

pub fn validate_vector(vec: &[f32], expected_dims: Option<usize>) -> Result<f32, EmbeddingError> {
    if vec.is_empty() {
        return Err(EmbeddingError::InvalidVector("empty vector".to_string()));
    }
    if let Some(exp) = expected_dims {
        if vec.len() != exp {
            return Err(EmbeddingError::DimensionMismatch {
                expected: exp,
                actual: vec.len(),
            });
        }
    }
    let mut sum_sq = 0.0f64;
    for &x in vec {
        if !x.is_finite() {
            return Err(EmbeddingError::InvalidVector(
                "vector contains NaN or Infinity".to_string(),
            ));
        }
        sum_sq += (x as f64) * (x as f64);
    }
    let norm = sum_sq.sqrt() as f32;
    if norm <= 1e-12 {
        return Err(EmbeddingError::InvalidVector(
            "vector has zero L2 norm".to_string(),
        ));
    }
    Ok(norm)
}

pub fn normalize_l2(vec: &[f32]) -> Result<Vec<f32>, EmbeddingError> {
    let norm = validate_vector(vec, None)?;
    Ok(vec.iter().map(|v| *v / norm).collect())
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> Result<f32, EmbeddingError> {
    if a.len() != b.len() {
        return Err(EmbeddingError::DimensionMismatch {
            expected: a.len(),
            actual: b.len(),
        });
    }
    let mut dot = 0.0f64;
    let mut na = 0.0f64;
    let mut nb = 0.0f64;
    for (&x, &y) in a.iter().zip(b.iter()) {
        dot += (x as f64) * (y as f64);
        na += (x as f64) * (x as f64);
        nb += (y as f64) * (y as f64);
    }
    let denom = (na.sqrt() * nb.sqrt()) as f32;
    if denom <= 1e-12 {
        return Ok(0.0);
    }
    Ok((dot as f32) / denom)
}

pub fn serialize_f32_le(vec: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vec.len() * 4);
    for &x in vec {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out
}

pub fn deserialize_f32_le(bytes: &[u8]) -> Result<Vec<f32>, EmbeddingError> {
    if bytes.len() % 4 != 0 {
        return Err(EmbeddingError::InvalidVector(
            "corrupt vector blob length (not a multiple of 4)".to_string(),
        ));
    }
    let mut out = Vec::with_capacity(bytes.len() / 4);
    for chunk in bytes.chunks_exact(4) {
        let val = f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        if !val.is_finite() {
            return Err(EmbeddingError::InvalidVector(
                "corrupt vector blob contains non-finite float".to_string(),
            ));
        }
        out.push(val);
    }
    Ok(out)
}

/// Ollama local embedding provider (`/api/embed`).
pub struct OllamaEmbeddingProvider {
    base_url: String,
    model: String,
    max_batch_size: usize,
    privacy: PrivacySettings,
    timeout: Duration,
}

impl OllamaEmbeddingProvider {
    pub fn new(base_url: String, model: String, privacy: PrivacySettings) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            model,
            max_batch_size: 16,
            privacy,
            timeout: Duration::from_secs(30),
        }
    }
}

impl EmbeddingProvider for OllamaEmbeddingProvider {
    fn info(&self) -> EmbeddingModelInfo {
        let is_local = is_loopback_endpoint(&self.base_url);
        EmbeddingModelInfo {
            provider: "ollama".to_string(),
            model_id: format!("ollama:{}", self.model),
            endpoint: Some(self.base_url.clone()),
            dimensions: None,
            max_batch_size: self.max_batch_size,
            is_local,
        }
    }

    fn embed_batch_blocking(
        &self,
        texts: &[String],
        expected_dims: Option<usize>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Vec<Vec<f32>>, EmbeddingError> {
        let is_local = is_loopback_endpoint(&self.base_url);
        check_remote_embedding_allowed(is_local, &self.privacy)
            .map_err(EmbeddingError::PrivacyBlocked)?;
        let url = format!("{}/api/embed", self.base_url);
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| EmbeddingError::Provider(e.to_string()))?;

        rt.block_on(async {
            let client = reqwest::Client::builder()
                .timeout(self.timeout)
                .build()
                .map_err(|e| EmbeddingError::Provider(e.to_string()))?;
            let mut results = Vec::with_capacity(texts.len());
            let mut inferred_dims = expected_dims;

            for chunk in texts.chunks(self.max_batch_size.max(1)) {
                if cancel.map(|c| c.load(Ordering::Relaxed)).unwrap_or(false) {
                    return Err(EmbeddingError::Cancelled);
                }
                let body = json!({
                    "model": self.model,
                    "input": chunk,
                });
                let resp = send_with_retry(&client, &url, None, &body).await?;
                let arr = resp
                    .get("embeddings")
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        EmbeddingError::Provider(
                            "Ollama /api/embed response missing 'embeddings' array".to_string(),
                        )
                    })?;
                if arr.len() != chunk.len() {
                    return Err(EmbeddingError::Provider(format!(
                        "Ollama returned {} embeddings for {} inputs",
                        arr.len(),
                        chunk.len()
                    )));
                }
                for item in arr {
                    let vec = parse_json_vector(item)?;
                    validate_vector(&vec, inferred_dims)?;
                    if inferred_dims.is_none() {
                        inferred_dims = Some(vec.len());
                    }
                    results.push(normalize_l2(&vec)?);
                }
            }
            Ok(results)
        })
    }
}

/// OpenAI-compatible `/v1/embeddings` provider (covers OpenAI, LM Studio, vLLM, custom APIs).
pub struct OpenAiCompatibleEmbeddingProvider {
    provider_name: String,
    base_url: String,
    model: String,
    api_key: Option<String>,
    max_batch_size: usize,
    privacy: PrivacySettings,
    timeout: Duration,
}

impl OpenAiCompatibleEmbeddingProvider {
    pub fn new(
        provider_name: String,
        base_url: String,
        model: String,
        api_key: Option<String>,
        privacy: PrivacySettings,
    ) -> Self {
        Self {
            provider_name,
            base_url: base_url.trim_end_matches('/').to_string(),
            model,
            api_key,
            max_batch_size: 32,
            privacy,
            timeout: Duration::from_secs(30),
        }
    }
}

impl EmbeddingProvider for OpenAiCompatibleEmbeddingProvider {
    fn info(&self) -> EmbeddingModelInfo {
        let is_local = is_loopback_endpoint(&self.base_url);
        EmbeddingModelInfo {
            provider: self.provider_name.clone(),
            model_id: format!("{}:{}", self.provider_name, self.model),
            endpoint: Some(self.base_url.clone()),
            dimensions: None,
            max_batch_size: self.max_batch_size,
            is_local,
        }
    }

    fn embed_batch_blocking(
        &self,
        texts: &[String],
        expected_dims: Option<usize>,
        cancel: Option<&AtomicBool>,
    ) -> Result<Vec<Vec<f32>>, EmbeddingError> {
        let is_local = is_loopback_endpoint(&self.base_url);
        check_remote_embedding_allowed(is_local, &self.privacy)
            .map_err(EmbeddingError::PrivacyBlocked)?;
        let url = if self.base_url.ends_with("/embeddings") {
            self.base_url.clone()
        } else {
            format!("{}/embeddings", self.base_url)
        };
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| EmbeddingError::Provider(e.to_string()))?;

        rt.block_on(async {
            let client = reqwest::Client::builder()
                .timeout(self.timeout)
                .build()
                .map_err(|e| EmbeddingError::Provider(e.to_string()))?;
            let mut results = Vec::with_capacity(texts.len());
            let mut inferred_dims = expected_dims;

            for chunk in texts.chunks(self.max_batch_size.max(1)) {
                if cancel.map(|c| c.load(Ordering::Relaxed)).unwrap_or(false) {
                    return Err(EmbeddingError::Cancelled);
                }
                let body = json!({
                    "model": self.model,
                    "input": chunk,
                });
                let resp = send_with_retry(&client, &url, self.api_key.as_deref(), &body).await?;
                let data = resp
                    .get("data")
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        EmbeddingError::Provider(
                            "OpenAI-compatible embeddings response missing 'data' array".to_string(),
                        )
                    })?;
                if data.len() != chunk.len() {
                    return Err(EmbeddingError::Provider(format!(
                        "Provider returned {} embeddings for {} inputs",
                        data.len(),
                        chunk.len()
                    )));
                }
                // Preserve ordering via `index` when present.
                let mut ordered: Vec<(usize, Vec<f32>)> = Vec::with_capacity(data.len());
                for (i, item) in data.iter().enumerate() {
                    let idx = item
                        .get("index")
                        .and_then(Value::as_u64)
                        .map(|n| n as usize)
                        .unwrap_or(i);
                    let emb_val = item.get("embedding").ok_or_else(|| {
                        EmbeddingError::Provider("embedding item missing 'embedding' field".to_string())
                    })?;
                    let vec = parse_json_vector(emb_val)?;
                    validate_vector(&vec, inferred_dims)?;
                    if inferred_dims.is_none() {
                        inferred_dims = Some(vec.len());
                    }
                    ordered.push((idx, normalize_l2(&vec)?));
                }
                ordered.sort_by_key(|(idx, _)| *idx);
                for (_, vec) in ordered {
                    results.push(vec);
                }
            }
            Ok(results)
        })
    }
}

fn parse_json_vector(val: &Value) -> Result<Vec<f32>, EmbeddingError> {
    let arr = val
        .as_array()
        .ok_or_else(|| EmbeddingError::InvalidVector("embedding is not a JSON array".to_string()))?;
    let mut out = Vec::with_capacity(arr.len());
    for elem in arr {
        let f = elem
            .as_f64()
            .ok_or_else(|| EmbeddingError::InvalidVector("non-numeric embedding element".to_string()))?
            as f32;
        if !f.is_finite() {
            return Err(EmbeddingError::InvalidVector(
                "non-finite float in provider response".to_string(),
            ));
        }
        out.push(f);
    }
    Ok(out)
}

async fn send_with_retry(
    client: &reqwest::Client,
    url: &str,
    bearer_key: Option<&str>,
    body: &Value,
) -> Result<Value, EmbeddingError> {
    let mut last_err = String::new();
    for attempt in 0..2 {
        let mut req = client.post(url).json(body);
        if let Some(key) = bearer_key {
            if !key.trim().is_empty() {
                req = req.bearer_auth(key.trim());
            }
        }
        match req.send().await {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    return resp
                        .json::<Value>()
                        .await
                        .map_err(|e| EmbeddingError::Provider(format!("invalid JSON: {e}")));
                }
                last_err = format!("HTTP {status}");
                if status.is_client_error() && status.as_u16() != 429 {
                    return Err(EmbeddingError::Provider(last_err));
                }
            }
            Err(e) => {
                last_err = e.to_string();
            }
        }
        if attempt == 0 {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }
    Err(EmbeddingError::Provider(last_err))
}
