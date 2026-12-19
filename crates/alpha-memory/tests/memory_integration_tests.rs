use alpha_memory::{
    AlphaMemoryEngine, ContextAssemblyRequest, EmbeddingError, EmbeddingModelInfo,
    EmbeddingProvider, GraphQueryOptions, IngestOptions, LexicalOnlyProvider, MemoryCategory,
    MemoryItemInput, MemoryScope, PrivacySettings, SearchMode, SearchQuery, TrustLevel,
    assemble_agent_context, chunk_file, contains_secret_material, ingest_repository,
    redact_secrets,
};
use std::collections::BTreeMap;
use std::fs;
use std::sync::atomic::AtomicBool;
use tempfile::tempdir;

struct DeterministicMockEmbedder {
    model_id: String,
    dims: usize,
}

impl EmbeddingProvider for DeterministicMockEmbedder {
    fn info(&self) -> EmbeddingModelInfo {
        EmbeddingModelInfo {
            provider: "mock".to_string(),
            model_id: self.model_id.clone(),
            endpoint: Some("http://127.0.0.1:0".to_string()),
            dimensions: Some(self.dims),
            max_batch_size: 16,
            is_local: true,
        }
    }

    fn embed_batch_blocking(
        &self,
        texts: &[String],
        expected_dims: Option<usize>,
        _cancel: Option<&AtomicBool>,
    ) -> Result<Vec<Vec<f32>>, EmbeddingError> {
        if let Some(exp) = expected_dims {
            if exp != self.dims {
                return Err(EmbeddingError::DimensionMismatch {
                    expected: exp,
                    actual: self.dims,
                });
            }
        }
        Ok(texts
            .iter()
            .map(|t| {
                let lower = t.to_ascii_lowercase();
                let mut v = vec![0.0f32; self.dims];
                v[0] = if lower.contains("auth") || lower.contains("token") || lower.contains("login") {
                    1.0
                } else {
                    0.1
                };
                if self.dims > 1 {
                    v[1] = if lower.contains("sqlite") || lower.contains("database") || lower.contains("fts") {
                        1.0
                    } else {
                        0.1
                    };
                }
                if self.dims > 2 {
                    v[2] = if lower.contains("vision") || lower.contains("screen") || lower.contains("ocr") {
                        1.0
                    } else {
                        0.1
                    };
                }
                if self.dims > 3 {
                    v[3] = 0.05;
                }
                v
            })
            .collect())
    }
}

#[test]
fn initializes_schema_migrations_fts5_and_integrity() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("alpha-memory.db");
    let engine = AlphaMemoryEngine::open(&db_path).unwrap();
    let stats = engine.storage_stats().unwrap();
    assert_eq!(stats.schema_version, alpha_memory::SCHEMA_VERSION);
    assert!(stats.integrity_ok);
    assert!(stats.fts5_enabled);
    assert_eq!(stats.total_items, 0);
}

#[test]
fn chunks_rust_and_typescript_along_semantic_boundaries() {
    let rs = "use std::fmt;\n\npub struct TokenCache {\n    ttl: u64,\n}\n\npub fn refresh_token() {\n    println!(\"ok\");\n}\n";
    let chunks = chunk_file("src/auth.rs", rs);
    assert!(chunks.len() >= 2);
    assert!(chunks.iter().any(|c| c.symbol_name.as_deref() == Some("TokenCache")));
    assert!(chunks.iter().any(|c| c.symbol_name.as_deref() == Some("refresh_token")));
    assert!(chunks.iter().all(|c| c.line_start >= 1 && c.line_end >= c.line_start));

    let ts = "import React from 'react';\n\nexport interface UserProfile {\n  id: string;\n}\n\nexport function ProfileCard() {\n  return null;\n}\n";
    let ts_chunks = chunk_file("src/Profile.tsx", ts);
    assert!(ts_chunks.iter().any(|c| c.symbol_name.as_deref() == Some("UserProfile")));
    assert!(ts_chunks.iter().any(|c| c.symbol_name.as_deref() == Some("ProfileCard")));
}

#[test]
fn redacts_secrets_and_enforces_exclusions_and_privacy_permissions() {
    let sample = "OPENAI_API_KEY=sk-1234567890abcdefghijklmnop\nBearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9\n";
    assert!(contains_secret_material(sample));
    let (redacted, changed) = redact_secrets(sample);
    assert!(changed);
    assert!(!redacted.contains("sk-1234567890"));
    assert!(redacted.contains("[REDACTED_SECRET]"));
    assert!(redacted.contains("[REDACTED_TOKEN]"));

    let engine = AlphaMemoryEngine::open_in_memory().unwrap();
    // Unapproved preference rejected by default.
    let err = engine
        .store_item(MemoryItemInput {
            project_id: None,
            collection_id: None,
            category: MemoryCategory::Preference,
            scope: MemoryScope::Global,
            agent_id: None,
            agent_role: None,
            title: "Pref".into(),
            content: "Prefer concise diffs".into(),
            source_path: None,
            symbol_name: None,
            language: None,
            line_start: None,
            line_end: None,
            repo_revision: None,
            chunk_type: None,
            metadata: BTreeMap::new(),
            trust: TrustLevel::High,
            user_approved: false,
        })
        .unwrap_err();
    assert!(err.to_string().contains("explicit user approval"));

    // Approved preference succeeds and redacts secrets.
    let saved = engine
        .store_item(MemoryItemInput {
            project_id: None,
            collection_id: None,
            category: MemoryCategory::Preference,
            scope: MemoryScope::Global,
            agent_id: None,
            agent_role: None,
            title: "Pref".into(),
            content: "Use key sk-abcdefghijklmnopqrstuvwxyz".into(),
            source_path: None,
            symbol_name: None,
            language: None,
            line_start: None,
            line_end: None,
            repo_revision: None,
            chunk_type: None,
            metadata: BTreeMap::new(),
            trust: TrustLevel::High,
            user_approved: true,
        })
        .unwrap();
    assert!(saved.redacted);
    assert!(!saved.content.contains("sk-abcdefghij"));

    // Remote embedding blocked under default local-only privacy.
    let privacy = PrivacySettings::default();
    let remote = alpha_memory::OpenAiCompatibleEmbeddingProvider::new(
        "openai".into(),
        "https://api.openai.com/v1".into(),
        "text-embedding-3-small".into(),
        Some("test".into()),
        privacy,
    );
    let err = remote
        .embed_batch_blocking(&["hello".into()], None, None)
        .unwrap_err();
    assert!(matches!(err, EmbeddingError::PrivacyBlocked(_)));
}

#[test]
fn incremental_ingestion_dedup_secret_exclusion_and_deletion() {
    let repo = tempdir().unwrap();
    fs::create_dir_all(repo.path().join("src")).unwrap();
    fs::create_dir_all(repo.path().join("tests")).unwrap();
    fs::write(repo.path().join(".gitignore"), "ignored_dir/\n").unwrap();
    fs::create_dir_all(repo.path().join("ignored_dir")).unwrap();
    fs::write(repo.path().join("ignored_dir/skip.rs"), "pub fn secret_skip() {}\n").unwrap();
    fs::write(repo.path().join(".env"), "OPENAI_API_KEY=sk-shouldneverbeindexed123456\n").unwrap();
    fs::write(
        repo.path().join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(
        repo.path().join("src/lib.rs"),
        "use std::collections::HashMap;\n\npub fn compute_embedding_score() -> f32 {\n    1.0\n}\n",
    )
    .unwrap();
    fs::write(
        repo.path().join("tests/basic_test.rs"),
        "use demo::compute_embedding_score;\n\n#[test]\nfn verifies_score() {}\n",
    )
    .unwrap();

    let engine = AlphaMemoryEngine::open_in_memory().unwrap();
    let embedder = DeterministicMockEmbedder {
        model_id: "mock:v1".into(),
        dims: 4,
    };
    let report1 = ingest_repository(
        &engine,
        repo.path(),
        &IngestOptions::default(),
        Some(&embedder),
        None,
        |_| {},
    )
    .unwrap();

    assert_eq!(report1.status, "completed");
    assert_eq!(report1.files_indexed, 4); // .gitignore, Cargo.toml, src/lib.rs, tests/basic_test.rs
    assert!(report1.vectors_written > 0);
    assert!(report1.graph_nodes_written > 0);
    assert!(report1.graph_edges_written > 0);

    // Ensure .env and .gitignore targets were never indexed.
    let env_hits = engine
        .search(&SearchQuery {
            query: "shouldneverbeindexed".into(),
            mode: SearchMode::Keyword,
            ..Default::default()
        })
        .unwrap();
    assert!(env_hits.hits.is_empty());
    let skip_hits = engine
        .search(&SearchQuery {
            query: "secret_skip".into(),
            mode: SearchMode::Keyword,
            ..Default::default()
        })
        .unwrap();
    assert!(skip_hits.hits.is_empty());

    // Second run with no changes indexes 0 files (incremental!).
    let report2 = ingest_repository(
        &engine,
        repo.path(),
        &IngestOptions::default(),
        Some(&embedder),
        None,
        |_| {},
    )
    .unwrap();
    assert_eq!(report2.files_indexed, 0);
    assert_eq!(report2.files_unchanged, 4);

    // Remove a file and verify cleanup.
    fs::remove_file(repo.path().join("tests/basic_test.rs")).unwrap();
    let report3 = ingest_repository(
        &engine,
        repo.path(),
        &IngestOptions::default(),
        Some(&embedder),
        None,
        |_| {},
    )
    .unwrap();
    assert_eq!(report3.files_removed, 1);

    // Verify graph query returns real module & symbol nodes.
    let g = engine
        .query_graph(&GraphQueryOptions {
            project_id: report1.project_id,
            ..Default::default()
        })
        .unwrap();
    assert!(g.nodes.iter().any(|n| n.name == "compute_embedding_score"));
}

#[test]
fn prevents_mixing_incompatible_embedding_dimensions_and_supports_hybrid_search() {
    let engine = AlphaMemoryEngine::open_in_memory().unwrap();
    let proj_dir = tempdir().unwrap();
    let pid = engine.ensure_project_for_path(proj_dir.path(), Some("alpha-test")).unwrap();

    let auth_item = engine
        .store_item(MemoryItemInput {
            project_id: Some(pid.clone()),
            collection_id: None,
            category: MemoryCategory::Semantic,
            scope: MemoryScope::Project,
            agent_id: None,
            agent_role: None,
            title: "Authentication design".into(),
            content: "Bearer tokens are validated in auth middleware and cached safely.".into(),
            source_path: Some("src/auth.rs".into()),
            symbol_name: Some("validate_token".into()),
            language: Some("rust".into()),
            line_start: Some(10),
            line_end: Some(42),
            repo_revision: Some("abc123".into()),
            chunk_type: Some("function".into()),
            metadata: BTreeMap::new(),
            trust: TrustLevel::High,
            user_approved: false,
        })
        .unwrap();
    engine.store_vector(&auth_item.id, "mock:v1", &[1.0, 0.1, 0.1, 0.05]).unwrap();

    // Incompatible vector dimension in same collection MUST be rejected.
    let err = engine
        .store_vector(&auth_item.id, "mock:v2", &[1.0, 0.2])
        .unwrap_err();
    assert!(err.to_string().contains("Cannot mix vector dimension"));

    // Re-embed migration plan detects dimension/model mismatch.
    let plan = engine
        .plan_collection_reembed(&auth_item.collection_id, "mock:v2", Some(2))
        .unwrap();
    assert!(plan.required);
    assert_eq!(plan.items_to_reembed, 1);

    let embedder = DeterministicMockEmbedder {
        model_id: "mock:v1".into(),
        dims: 4,
    };
    let resp = engine
        .search_with_provider(
            &SearchQuery {
                query: "token auth middleware".into(),
                mode: SearchMode::Hybrid,
                project_id: Some(pid.clone()),
                limit: 5,
                ..Default::default()
            },
            Some(&embedder),
            None,
        )
        .unwrap();
    assert!(resp.vector_search_available);
    assert_eq!(resp.hits.len(), 1);
    assert_eq!(resp.hits[0].citation.source_path.as_deref(), Some("src/auth.rs"));
    assert_eq!(resp.hits[0].citation.line_start, Some(10));
    assert!(resp.hits[0].match_source.contains("vector"));
    assert!(resp.hits[0].match_source.contains("fts5"));

    // Test budget-aware context assembly.
    let ctx = assemble_agent_context(
        &engine,
        &ContextAssemblyRequest {
            project_id: Some(pid),
            task_description: "token auth".into(),
            requesting_agent_id: None,
            token_budget: 1024,
            include_failures: true,
        },
        Some(&embedder),
    )
    .unwrap();
    assert!(!ctx.sections.is_empty());
    assert!(ctx.estimated_tokens_used <= 1024);
    assert_eq!(ctx.citations[0].source_path.as_deref(), Some("src/auth.rs"));
}

#[test]
fn enforces_project_and_agent_isolation_and_backup_restore() {
    let dir = tempdir().unwrap();
    let db_path = dir.path().join("mem.db");
    let backup_path = dir.path().join("backup.db");
    let restored_path = dir.path().join("restored.db");

    let engine = AlphaMemoryEngine::open(&db_path).unwrap();
    let p1 = engine.ensure_project_for_path(dir.path(), Some("p1")).unwrap();

    // Private memory for agent-a.
    let private = engine
        .store_item(MemoryItemInput {
            project_id: Some(p1.clone()),
            collection_id: None,
            category: MemoryCategory::Agent,
            scope: MemoryScope::Agent,
            agent_id: Some("agent-a".into()),
            agent_role: Some("architect".into()),
            title: "Agent A note".into(),
            content: "Secret architectural scratch note".into(),
            source_path: None,
            symbol_name: None,
            language: None,
            line_start: None,
            line_end: None,
            repo_revision: None,
            chunk_type: None,
            metadata: BTreeMap::new(),
            trust: TrustLevel::Medium,
            user_approved: false,
        })
        .unwrap();

    assert!(engine.get_item(&private.id, Some("agent-b")).is_err());
    assert!(engine.get_item(&private.id, Some("agent-a")).is_ok());

    let other_search = engine
        .search(&SearchQuery {
            query: "scratch note".into(),
            project_id: Some(p1.clone()),
            requesting_agent_id: Some("agent-b".into()),
            ..Default::default()
        })
        .unwrap();
    assert!(other_search.hits.is_empty());

    // Backup & restore roundtrip.
    let report = engine.create_backup(&backup_path).unwrap();
    assert!(report.integrity_ok);
    assert!(report.bytes > 0);
    drop(engine);

    let restored = AlphaMemoryEngine::restore_from_backup(&backup_path, &restored_path).unwrap();
    let stats = restored.storage_stats().unwrap();
    assert!(stats.integrity_ok);
    assert_eq!(stats.active_items, 1);

    // Lexical-only provider never fabricates vectors.
    assert!(matches!(
        LexicalOnlyProvider.embed_batch_blocking(&["test".into()], None, None),
        Err(EmbeddingError::Disabled)
    ));
}
