#![forbid(unsafe_code)]

pub mod chunker;
pub mod context;
pub mod conversations;
pub mod embeddings;
pub mod executions;
pub mod graph;
pub mod ingest;
pub mod privacy;
pub mod retrieval;
pub mod schema;
pub mod store;
pub mod types;

pub use chunker::{CodeChunk, chunk_file, detect_language};
pub use context::{AssembledContext, ContextAssemblyRequest, ContextSection, assemble_agent_context};
pub use embeddings::{
    EmbeddingError, EmbeddingModelInfo, EmbeddingProvider, LexicalOnlyProvider,
    OllamaEmbeddingProvider, OpenAiCompatibleEmbeddingProvider, ReembedMigrationPlan,
    cosine_similarity, deserialize_f32_le, normalize_l2, serialize_f32_le, validate_vector,
};
pub use conversations::{
    ConversationMessageRecord, ConversationRecord, generate_title_from_prompt,
};
pub use executions::{
    ExecutionSessionSummary, PersistedExecutionAgent, PersistedExecutionEvent,
    PersistedExecutionRun, TERMINAL_STATUSES, is_terminal_status,
};
pub use graph::{GraphQueryOptions, extract_file_graph};
pub use ingest::{
    IngestOptions, IngestProgress, IngestReport, RepositoryDiscovery, discover_repository,
    ingest_repository,
};
pub use privacy::{
    GitignoreMatcher, builtin_exclusions, contains_secret_material, is_excluded_path,
    redact_secrets,
};
pub use retrieval::{ExactSqliteVectorIndex, Reranker, VectorIndex, sanitize_fts5_query};
pub use schema::{SCHEMA_VERSION, run_integrity_check};
pub use store::{AlphaMemoryEngine, MemoryError};
pub use types::*;
