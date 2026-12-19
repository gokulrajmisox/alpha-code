use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryCategory {
    Project,
    Semantic,
    Episodic,
    Agent,
    Preference,
}

impl MemoryCategory {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Semantic => "semantic",
            Self::Episodic => "episodic",
            Self::Agent => "agent",
            Self::Preference => "preference",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "project" => Some(Self::Project),
            "semantic" => Some(Self::Semantic),
            "episodic" => Some(Self::Episodic),
            "agent" => Some(Self::Agent),
            "preference" => Some(Self::Preference),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemoryScope {
    Project,
    Global,
    Agent,
}

impl MemoryScope {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Project => "project",
            Self::Global => "global",
            Self::Agent => "agent",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "project" => Some(Self::Project),
            "global" => Some(Self::Global),
            "agent" => Some(Self::Agent),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TrustLevel {
    High,
    #[default]
    Medium,
    Low,
}

impl TrustLevel {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "high" => Self::High,
            "low" => Self::Low,
            _ => Self::Medium,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SearchMode {
    #[default]
    Hybrid,
    Vector,
    Keyword,
    Graph,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProjectIndexRecord {
    pub id: String,
    pub name: String,
    pub root_path: String,
    pub repo_revision: Option<String>,
    pub languages: Vec<String>,
    pub frameworks: Vec<String>,
    pub indexed_files: usize,
    pub chunk_count: usize,
    pub vector_count: usize,
    pub graph_node_count: usize,
    pub graph_edge_count: usize,
    pub last_indexed_at: Option<String>,
    pub last_job_status: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CollectionRecord {
    pub id: String,
    pub project_id: Option<String>,
    pub name: String,
    pub category: MemoryCategory,
    pub embedding_provider: String,
    pub embedding_model: String,
    pub embedding_dims: Option<usize>,
    pub status: String,
    pub chunk_count: usize,
    pub vector_count: usize,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MemoryItemInput {
    pub project_id: Option<String>,
    pub collection_id: Option<String>,
    pub category: MemoryCategory,
    pub scope: MemoryScope,
    pub agent_id: Option<String>,
    pub agent_role: Option<String>,
    pub title: String,
    pub content: String,
    pub source_path: Option<String>,
    pub symbol_name: Option<String>,
    pub language: Option<String>,
    pub line_start: Option<usize>,
    pub line_end: Option<usize>,
    pub repo_revision: Option<String>,
    pub chunk_type: Option<String>,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
    #[serde(default)]
    pub trust: TrustLevel,
    #[serde(default)]
    pub user_approved: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MemoryItemRecord {
    pub id: String,
    pub project_id: Option<String>,
    pub collection_id: String,
    pub category: MemoryCategory,
    pub scope: MemoryScope,
    pub agent_id: Option<String>,
    pub agent_role: Option<String>,
    pub title: String,
    pub content: String,
    pub source_path: Option<String>,
    pub symbol_name: Option<String>,
    pub language: Option<String>,
    pub line_start: Option<usize>,
    pub line_end: Option<usize>,
    pub repo_revision: Option<String>,
    pub content_hash: String,
    pub chunk_type: String,
    pub metadata: BTreeMap<String, String>,
    pub trust: TrustLevel,
    pub user_approved: bool,
    pub active: bool,
    pub has_embedding: bool,
    pub embedding_model: Option<String>,
    pub embedding_dims: Option<usize>,
    pub created_at: String,
    pub updated_at: String,
    pub access_count: u64,
    pub redacted: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SearchQuery {
    pub query: String,
    #[serde(default)]
    pub mode: SearchMode,
    pub project_id: Option<String>,
    pub categories: Vec<MemoryCategory>,
    pub scopes: Vec<MemoryScope>,
    pub requesting_agent_id: Option<String>,
    pub path_prefix: Option<String>,
    pub symbol_filter: Option<String>,
    pub language_filter: Option<String>,
    pub since_iso: Option<String>,
    pub until_iso: Option<String>,
    #[serde(default = "default_limit")]
    pub limit: usize,
    #[serde(default = "default_semantic_weight")]
    pub semantic_weight: f32,
    #[serde(default = "default_lexical_weight")]
    pub lexical_weight: f32,
    #[serde(default)]
    pub include_inactive: bool,
}

fn default_limit() -> usize {
    12
}
fn default_semantic_weight() -> f32 {
    0.6
}
fn default_lexical_weight() -> f32 {
    0.4
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EvidenceCitation {
    pub memory_id: String,
    pub project_id: Option<String>,
    pub source_path: Option<String>,
    pub symbol_name: Option<String>,
    pub language: Option<String>,
    pub line_start: Option<usize>,
    pub line_end: Option<usize>,
    pub repo_revision: Option<String>,
    pub content_hash: String,
    pub excerpt: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SearchHit {
    pub item: MemoryItemRecord,
    pub citation: EvidenceCitation,
    pub score: f32,
    pub semantic_score: Option<f32>,
    pub lexical_score: Option<f32>,
    pub graph_score: Option<f32>,
    pub match_source: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SearchResponse {
    pub query: String,
    pub mode_used: SearchMode,
    pub hits: Vec<SearchHit>,
    pub vector_search_available: bool,
    pub active_embedding_model: Option<String>,
    pub skipped_dimension_mismatches: usize,
    pub warnings: Vec<String>,
    pub elapsed_ms: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KnowledgeNode {
    pub id: String,
    pub project_id: String,
    pub kind: String,
    pub name: String,
    pub path: Option<String>,
    pub symbol: Option<String>,
    #[serde(default)]
    pub metadata: BTreeMap<String, String>,
    pub updated_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KnowledgeEdge {
    pub id: String,
    pub project_id: String,
    pub from_node: String,
    pub to_node: String,
    pub relation: String,
    pub weight: f32,
    pub evidence_path: Option<String>,
    pub evidence_line: Option<usize>,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct KnowledgeGraphSnapshot {
    pub project_id: String,
    pub nodes: Vec<KnowledgeNode>,
    pub edges: Vec<KnowledgeEdge>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExclusionRule {
    pub id: String,
    pub project_id: Option<String>,
    pub pattern: String,
    pub reason: String,
    pub built_in: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PrivacySettings {
    pub local_only: bool,
    pub allow_remote_embeddings: bool,
    pub store_episodic: bool,
    pub store_preferences_explicit_only: bool,
    pub max_storage_mb: u64,
    pub retention_days: u32,
    pub redact_secrets: bool,
    pub max_concurrent_workers: usize,
}

impl Default for PrivacySettings {
    fn default() -> Self {
        Self {
            local_only: true,
            allow_remote_embeddings: false,
            store_episodic: true,
            store_preferences_explicit_only: true,
            max_storage_mb: 1024,
            retention_days: 90,
            redact_secrets: true,
            max_concurrent_workers: 2,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IndexingJobRecord {
    pub id: String,
    pub project_id: String,
    pub status: String,
    pub total_files: usize,
    pub processed_files: usize,
    pub chunks_written: usize,
    pub chunks_skipped: usize,
    pub failed_files: usize,
    pub last_file: Option<String>,
    pub started_at: String,
    pub finished_at: Option<String>,
    pub error: Option<String>,
    pub cancel_requested: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MemoryStorageStats {
    pub db_path: String,
    pub schema_version: u32,
    pub db_size_bytes: u64,
    pub wal_size_bytes: u64,
    pub total_projects: usize,
    pub total_collections: usize,
    pub total_items: usize,
    pub active_items: usize,
    pub total_vectors: usize,
    pub total_graph_nodes: usize,
    pub total_graph_edges: usize,
    pub category_counts: BTreeMap<String, usize>,
    pub embedding_models: Vec<EmbeddingSpaceSummary>,
    pub integrity_ok: bool,
    pub fts5_enabled: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EmbeddingSpaceSummary {
    pub model_id: String,
    pub dimensions: usize,
    pub vector_count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BackupReport {
    pub backup_path: String,
    pub bytes: u64,
    pub integrity_ok: bool,
    pub schema_version: u32,
    pub created_at: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LegacyImportReport {
    pub source_path: String,
    pub imported: usize,
    pub skipped: usize,
    pub redacted: usize,
    pub warnings: Vec<String>,
}
