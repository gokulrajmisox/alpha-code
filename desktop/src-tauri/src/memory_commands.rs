//! Real Tauri IPC commands backed directly by `alpha_memory::AlphaMemoryEngine`.
//! Zero fabricated results, zero localStorage substitutes.

use crate::alpha_home;
use crate::logger::log_event;
use crate::secret_store::resolve_provider_env_for_spawn;
use crate::AppState;
use alpha_memory::{
    AlphaMemoryEngine, AssembledContext, BackupReport, CollectionRecord, ContextAssemblyRequest,
    EmbeddingProvider, ExclusionRule, GraphQueryOptions, IndexingJobRecord, IngestOptions,
    IngestReport, KnowledgeGraphSnapshot, LegacyImportReport, LexicalOnlyProvider, MemoryCategory,
    MemoryItemInput, MemoryItemRecord, MemoryStorageStats, OllamaEmbeddingProvider,
    OpenAiCompatibleEmbeddingProvider, PrivacySettings, ProjectIndexRecord, SearchQuery,
    SearchResponse, assemble_agent_context, ingest_repository,
};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use tauri::{Emitter, State};

pub fn open_memory_engine(state: &AppState) -> Result<Arc<AlphaMemoryEngine>, String> {
    let mut guard = state
        .memory_engine
        .lock()
        .map_err(|_| "ALPHA MEMORY state lock poisoned".to_string())?;
    if let Some(existing) = guard.as_ref() {
        return Ok(Arc::clone(existing));
    }
    let db_path = AlphaMemoryEngine::default_db_path(&alpha_home());
    let engine = Arc::new(
        AlphaMemoryEngine::open(&db_path)
            .map_err(|e| format!("Failed to open ALPHA MEMORY database at {}: {e}", db_path.display()))?,
    );
    *guard = Some(Arc::clone(&engine));
    Ok(engine)
}

pub fn build_embedder(
    provider: Option<&str>,
    model: Option<&str>,
    endpoint: Option<&str>,
    privacy: &PrivacySettings,
) -> Box<dyn EmbeddingProvider> {
    let kind = provider.unwrap_or("lexical_only").trim().to_ascii_lowercase();
    let model_name = model.unwrap_or("").trim();
    if kind == "lexical_only" || kind.is_empty() || model_name.is_empty() {
        return Box::new(LexicalOnlyProvider);
    }
    if kind == "ollama" {
        let base = endpoint
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("http://127.0.0.1:11434")
            .to_string();
        return Box::new(OllamaEmbeddingProvider::new(
            base,
            model_name.to_string(),
            privacy.clone(),
        ));
    }
    let env_pairs = resolve_provider_env_for_spawn(&alpha_home().join("desktop-secrets.env"));
    let wanted_key = match kind.as_str() {
        "openai" => Some("OPENAI_API_KEY"),
        "openrouter" => Some("OPENROUTER_API_KEY"),
        "gemini" => Some("GEMINI_API_KEY"),
        _ => None,
    };
    let api_key = wanted_key.and_then(|k| {
        std::env::var(k).ok().filter(|v| !v.trim().is_empty()).or_else(|| {
            env_pairs
                .iter()
                .find(|(ek, _)| ek == k)
                .map(|(_, ev)| ev.clone())
        })
    });
    let base = endpoint
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(match kind.as_str() {
            "lm_studio" => "http://127.0.0.1:1234/v1",
            _ => "https://api.openai.com/v1",
        })
        .to_string();
    Box::new(OpenAiCompatibleEmbeddingProvider::new(
        kind,
        base,
        model_name.to_string(),
        api_key,
        privacy.clone(),
    ))
}

#[tauri::command]
pub fn memory_get_stats(state: State<'_, AppState>) -> Result<MemoryStorageStats, String> {
    open_memory_engine(&state)?.storage_stats().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn memory_list_projects(state: State<'_, AppState>) -> Result<Vec<ProjectIndexRecord>, String> {
    open_memory_engine(&state)?.list_projects().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn memory_list_collections(
    state: State<'_, AppState>,
    project_id: Option<String>,
) -> Result<Vec<CollectionRecord>, String> {
    open_memory_engine(&state)?
        .list_collections(project_id.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn memory_list_items(
    state: State<'_, AppState>,
    project_id: Option<String>,
    category: Option<String>,
    requesting_agent_id: Option<String>,
    limit: Option<usize>,
) -> Result<Vec<MemoryItemRecord>, String> {
    let cat = category.as_deref().and_then(MemoryCategory::parse);
    open_memory_engine(&state)?
        .list_items(
            project_id.as_deref(),
            cat,
            requesting_agent_id.as_deref(),
            limit.unwrap_or(100),
        )
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn memory_store_item(
    state: State<'_, AppState>,
    input: MemoryItemInput,
) -> Result<MemoryItemRecord, String> {
    open_memory_engine(&state)?
        .store_item(input)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn memory_delete_item(
    state: State<'_, AppState>,
    memory_id: String,
    requesting_agent_id: Option<String>,
) -> Result<bool, String> {
    open_memory_engine(&state)?
        .delete_item(&memory_id, requesting_agent_id.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn memory_delete_project(
    state: State<'_, AppState>,
    project_id: String,
) -> Result<bool, String> {
    open_memory_engine(&state)?
        .delete_project(&project_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn memory_search(
    state: State<'_, AppState>,
    query: SearchQuery,
    embedding_provider: Option<String>,
    embedding_model: Option<String>,
    embedding_endpoint: Option<String>,
) -> Result<SearchResponse, String> {
    let engine = open_memory_engine(&state)?;
    let privacy = engine.get_privacy_settings().map_err(|e| e.to_string())?;
    let embedder = build_embedder(
        embedding_provider.as_deref(),
        embedding_model.as_deref(),
        embedding_endpoint.as_deref(),
        &privacy,
    );
    engine
        .search_with_provider(&query, Some(embedder.as_ref()), None)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn memory_ingest_project(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    path: String,
    project_name: Option<String>,
    force_reindex: Option<bool>,
    embedding_provider: Option<String>,
    embedding_model: Option<String>,
    embedding_endpoint: Option<String>,
) -> Result<IngestReport, String> {
    let engine = open_memory_engine(&state)?;
    let privacy = engine.get_privacy_settings().map_err(|e| e.to_string())?;
    let cancel = Arc::clone(&state.memory_cancel);
    cancel.store(false, Ordering::Relaxed);
    let root = PathBuf::from(path);
    let opts = IngestOptions {
        project_name,
        force_reindex: force_reindex.unwrap_or(false),
        include_embeddings: embedding_provider
            .as_deref()
            .map(|p| p != "lexical_only" && !p.trim().is_empty())
            .unwrap_or(false),
        ..IngestOptions::default()
    };

    tokio::task::spawn_blocking(move || {
        let embedder = build_embedder(
            embedding_provider.as_deref(),
            embedding_model.as_deref(),
            embedding_endpoint.as_deref(),
            &privacy,
        );
        let res = ingest_repository(
            &engine,
            &root,
            &opts,
            Some(embedder.as_ref()),
            Some(cancel.as_ref()),
            |progress| {
                let _ = app.emit("alpha://memory-progress", &progress);
            },
        );
        if let Ok(ref rep) = res {
            log_event(
                "INFO",
                &format!(
                    "ALPHA MEMORY indexed {} ({} files, {} chunks, {} vectors, {} redacted)",
                    rep.discovery.project_name,
                    rep.files_indexed,
                    rep.chunks_written,
                    rep.vectors_written,
                    rep.secrets_redacted_count
                ),
            );
        }
        res.map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| format!("Indexing worker failed: {e}"))?
}

#[tauri::command]
pub fn memory_cancel_ingest(state: State<'_, AppState>) -> Result<bool, String> {
    state.memory_cancel.store(true, Ordering::Relaxed);
    Ok(true)
}

#[tauri::command]
pub fn memory_query_graph(
    state: State<'_, AppState>,
    options: GraphQueryOptions,
) -> Result<KnowledgeGraphSnapshot, String> {
    open_memory_engine(&state)?
        .query_graph(&options)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn memory_list_exclusions(
    state: State<'_, AppState>,
    project_id: Option<String>,
) -> Result<Vec<ExclusionRule>, String> {
    let engine = open_memory_engine(&state)?;
    let mut rules = alpha_memory::builtin_exclusions();
    rules.extend(
        engine
            .list_exclusion_rules(project_id.as_deref())
            .map_err(|e| e.to_string())?,
    );
    Ok(rules)
}

#[tauri::command]
pub fn memory_add_exclusion(
    state: State<'_, AppState>,
    project_id: Option<String>,
    pattern: String,
    reason: String,
) -> Result<ExclusionRule, String> {
    open_memory_engine(&state)?
        .add_exclusion_rule(project_id.as_deref(), &pattern, &reason)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn memory_remove_exclusion(
    state: State<'_, AppState>,
    rule_id: String,
) -> Result<bool, String> {
    open_memory_engine(&state)?
        .remove_exclusion_rule(&rule_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn memory_get_privacy(state: State<'_, AppState>) -> Result<PrivacySettings, String> {
    open_memory_engine(&state)?
        .get_privacy_settings()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn memory_update_privacy(
    state: State<'_, AppState>,
    settings: PrivacySettings,
) -> Result<PrivacySettings, String> {
    open_memory_engine(&state)?
        .update_privacy_settings(&settings)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn memory_list_jobs(
    state: State<'_, AppState>,
    project_id: Option<String>,
) -> Result<Vec<IndexingJobRecord>, String> {
    open_memory_engine(&state)?
        .list_indexing_jobs(project_id.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn memory_create_backup(
    state: State<'_, AppState>,
    dest_path: String,
) -> Result<BackupReport, String> {
    open_memory_engine(&state)?
        .create_backup(&PathBuf::from(dest_path))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn memory_restore_backup(
    state: State<'_, AppState>,
    backup_path: String,
) -> Result<MemoryStorageStats, String> {
    let db_path = AlphaMemoryEngine::default_db_path(&alpha_home());
    let restored = AlphaMemoryEngine::restore_from_backup(&PathBuf::from(backup_path), &db_path)
        .map_err(|e| e.to_string())?;
    let stats = restored.storage_stats().map_err(|e| e.to_string())?;
    let mut guard = state
        .memory_engine
        .lock()
        .map_err(|_| "ALPHA MEMORY state lock poisoned".to_string())?;
    *guard = Some(Arc::new(restored));
    Ok(stats)
}

#[tauri::command]
pub fn memory_assemble_context(
    state: State<'_, AppState>,
    request: ContextAssemblyRequest,
) -> Result<AssembledContext, String> {
    let engine = open_memory_engine(&state)?;
    assemble_agent_context(&engine, &request, None).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn memory_import_legacy(
    state: State<'_, AppState>,
    json_path: String,
    project_id: Option<String>,
) -> Result<LegacyImportReport, String> {
    open_memory_engine(&state)?
        .import_legacy_json(&PathBuf::from(json_path), project_id.as_deref())
        .map_err(|e| e.to_string())
}
