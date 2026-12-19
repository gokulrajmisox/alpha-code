use crate::chunker::{chunk_file, detect_language, is_supported_text_file, sha256_hex};
use crate::embeddings::{EmbeddingProvider, serialize_f32_le};
use crate::graph::{extract_file_graph, node_id};
use crate::privacy::{GitignoreMatcher, is_excluded_path, redact_secrets};
use crate::store::AlphaMemoryEngine;
use crate::types::{MemoryCategory, TrustLevel};
use anyhow::{Context, Result, bail};
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::UNIX_EPOCH;
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RepositoryDiscovery {
    pub root_path: String,
    pub project_name: String,
    pub repo_revision: Option<String>,
    pub languages: Vec<String>,
    pub frameworks: Vec<String>,
    pub manifests: Vec<String>,
    pub entry_points: Vec<String>,
    pub api_files: Vec<String>,
    pub schema_files: Vec<String>,
    pub test_files: Vec<String>,
    pub doc_files: Vec<String>,
    pub config_files: Vec<String>,
    pub source_file_count: usize,
    pub excluded_file_count: usize,
    pub total_bytes_considered: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IngestOptions {
    pub project_name: Option<String>,
    pub max_file_bytes: u64,
    pub max_files: usize,
    pub force_reindex: bool,
    pub include_embeddings: bool,
}

impl Default for IngestOptions {
    fn default() -> Self {
        Self {
            project_name: None,
            max_file_bytes: 512 * 1024,
            max_files: 4_000,
            force_reindex: false,
            include_embeddings: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IngestProgress {
    pub job_id: String,
    pub project_id: String,
    pub processed_files: usize,
    pub total_files: usize,
    pub chunks_written: usize,
    pub chunks_skipped: usize,
    pub current_file: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct IngestReport {
    pub job_id: String,
    pub project_id: String,
    pub status: String,
    pub discovery: RepositoryDiscovery,
    pub files_scanned: usize,
    pub files_indexed: usize,
    pub files_unchanged: usize,
    pub files_removed: usize,
    pub files_failed: usize,
    pub chunks_written: usize,
    pub chunks_deduplicated: usize,
    pub vectors_written: usize,
    pub secrets_redacted_count: usize,
    pub graph_nodes_written: usize,
    pub graph_edges_written: usize,
    pub warnings: Vec<String>,
}

/// Read `.git/HEAD` directly without spawning git subprocesses.
pub fn read_git_revision(root: &Path) -> Option<String> {
    let head = fs::read_to_string(root.join(".git/HEAD")).ok()?;
    let trimmed = head.trim();
    if let Some(ref_path) = trimmed.strip_prefix("ref: ") {
        let full = root.join(".git").join(ref_path.trim());
        if let Ok(hash) = fs::read_to_string(full) {
            let h = hash.trim();
            if !h.is_empty() {
                return Some(h.chars().take(12).collect());
            }
        }
        return Some(ref_path.trim().to_string());
    }
    if trimmed.len() >= 7 {
        Some(trimmed.chars().take(12).collect())
    } else {
        None
    }
}

pub fn discover_repository(
    root: &Path,
    extra_rules: &[crate::types::ExclusionRule],
    max_file_bytes: u64,
    max_files: usize,
) -> Result<(RepositoryDiscovery, Vec<PathBuf>)> {
    let canonical = fs::canonicalize(root)
        .with_context(|| format!("repository path does not exist: {}", root.display()))?;
    if !canonical.is_dir() {
        bail!("repository path is not a directory: {}", canonical.display());
    }
    let project_name = canonical
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("project")
        .to_string();
    let gitignore = GitignoreMatcher::from_repo_root(&canonical);

    let mut stack = vec![canonical.clone()];
    let mut files = Vec::new();
    let mut lang_set = HashSet::new();
    let mut fw_set = HashSet::new();
    let mut manifests = Vec::new();
    let mut entry_points = Vec::new();
    let mut api_files = Vec::new();
    let mut schema_files = Vec::new();
    let mut test_files = Vec::new();
    let mut doc_files = Vec::new();
    let mut config_files = Vec::new();
    let mut excluded_count = 0usize;
    let mut total_bytes = 0u64;

    while let Some(dir) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else {
            continue;
        };
        let mut entries: Vec<_> = rd.filter_map(Result::ok).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            let Ok(rel) = path.strip_prefix(&canonical) else {
                continue;
            };
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if is_excluded_path(&rel_str, Some(&gitignore), extra_rules).is_some() {
                excluded_count += 1;
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                stack.push(path);
                continue;
            }
            if !meta.is_file() || meta.len() > max_file_bytes || !is_supported_text_file(&path) {
                excluded_count += 1;
                continue;
            }
            if files.len() >= max_files {
                break;
            }
            total_bytes += meta.len();
            if let Some(lang) = detect_language(&path) {
                lang_set.insert(lang.to_string());
            }
            let lower = rel_str.to_ascii_lowercase();
            let fname = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.to_ascii_lowercase())
                .unwrap_or_default();

            if matches!(
                fname.as_str(),
                "cargo.toml" | "package.json" | "pyproject.toml" | "go.mod" | "pom.xml" | "cmakelists.txt"
            ) {
                manifests.push(rel_str.clone());
                if fname == "cargo.toml" {
                    fw_set.insert("rust-cargo".to_string());
                } else if fname == "package.json" {
                    if let Ok(raw) = fs::read_to_string(&path) {
                        if raw.contains("\"react\"") {
                            fw_set.insert("react".to_string());
                        }
                        if raw.contains("\"@tauri-apps/") {
                            fw_set.insert("tauri".to_string());
                        }
                        if raw.contains("\"vite\"") {
                            fw_set.insert("vite".to_string());
                        }
                        if raw.contains("\"next\"") {
                            fw_set.insert("nextjs".to_string());
                        }
                        if raw.contains("\"tailwindcss\"") {
                            fw_set.insert("tailwindcss".to_string());
                        }
                    }
                } else if fname == "pyproject.toml" {
                    fw_set.insert("python".to_string());
                } else if fname == "go.mod" {
                    fw_set.insert("go".to_string());
                }
            }
            if matches!(
                fname.as_str(),
                "main.rs" | "lib.rs" | "index.ts" | "index.tsx" | "main.tsx" | "app.tsx" | "main.py" | "main.go"
            ) {
                entry_points.push(rel_str.clone());
            }
            if lower.contains("api") || lower.contains("route") || lower.contains("server") || lower.contains("ipc") {
                api_files.push(rel_str.clone());
            }
            if lower.ends_with(".sql") || lower.contains("schema") || lower.contains("migration") {
                schema_files.push(rel_str.clone());
            }
            if lower.contains("/tests/")
                || lower.starts_with("tests/")
                || lower.contains("_test.")
                || lower.contains(".test.")
                || lower.ends_with("_tests.rs")
            {
                test_files.push(rel_str.clone());
            }
            if lower.ends_with(".md") || lower.ends_with(".mdx") {
                doc_files.push(rel_str.clone());
            }
            if matches!(
                fname.as_str(),
                "tsconfig.json" | "vite.config.ts" | "tauri.conf.json" | "docker-compose.yml" | "dockerfile"
            ) || lower.ends_with(".toml")
                || lower.ends_with(".yml")
                || lower.ends_with(".yaml")
            {
                config_files.push(rel_str.clone());
            }

            files.push(rel.to_path_buf());
        }
    }

    let mut languages: Vec<String> = lang_set.into_iter().collect();
    languages.sort();
    let mut frameworks: Vec<String> = fw_set.into_iter().collect();
    frameworks.sort();

    let discovery = RepositoryDiscovery {
        root_path: canonical.to_string_lossy().to_string(),
        project_name,
        repo_revision: read_git_revision(&canonical),
        languages,
        frameworks,
        manifests,
        entry_points,
        api_files,
        schema_files,
        test_files,
        doc_files,
        config_files,
        source_file_count: files.len(),
        excluded_file_count: excluded_count,
        total_bytes_considered: total_bytes,
    };

    Ok((discovery, files))
}

pub fn ingest_repository(
    engine: &AlphaMemoryEngine,
    root: &Path,
    options: &IngestOptions,
    embedder: Option<&dyn EmbeddingProvider>,
    cancel: Option<&AtomicBool>,
    mut on_progress: impl FnMut(IngestProgress),
) -> Result<IngestReport> {
    let canonical = fs::canonicalize(root)
        .with_context(|| format!("repository path does not exist: {}", root.display()))?;
    let project_id = engine.ensure_project_for_path(
        &canonical,
        options.project_name.as_deref(),
    )?;
    let extra_rules = engine.list_exclusion_rules(Some(&project_id))?;
    let privacy = engine.get_privacy_settings()?;
    let (discovery, rel_files) = discover_repository(
        &canonical,
        &extra_rules,
        options.max_file_bytes,
        options.max_files,
    )?;

    let active_embedder = if options.include_embeddings {
        embedder.filter(|e| e.info().provider != "lexical_only")
    } else {
        None
    };
    let emb_info = active_embedder.map(|e| e.info());
    let collection_id = engine.ensure_default_collection(
        Some(&project_id),
        "project_code",
        MemoryCategory::Project,
        emb_info.as_ref().map(|i| i.provider.as_str()).unwrap_or("lexical_only"),
        emb_info.as_ref().map(|i| i.model_id.as_str()).unwrap_or("none"),
    )?;

    let job_id = format!("job_{}", Uuid::new_v4().simple());
    let started_at = Utc::now().to_rfc3339();
    engine.with_conn(|conn| {
        conn.execute(
            "UPDATE projects SET name = ?1, repo_revision = ?2, languages_json = ?3, frameworks_json = ?4 WHERE id = ?5",
            params![
                options.project_name.as_deref().unwrap_or(&discovery.project_name),
                discovery.repo_revision,
                serde_json::to_string(&discovery.languages)?,
                serde_json::to_string(&discovery.frameworks)?,
                project_id,
            ],
        )?;
        conn.execute(
            "INSERT INTO indexing_jobs (id, project_id, status, total_files, started_at)
             VALUES (?1, ?2, 'running', ?3, ?4)",
            params![job_id, project_id, rel_files.len() as i64, started_at],
        )?;
        // Ensure root project knowledge graph node exists.
        conn.execute(
            "INSERT OR REPLACE INTO knowledge_nodes (id, project_id, kind, name, path, symbol, metadata_json, updated_at)
             VALUES (?1, ?2, 'project', ?3, ?4, NULL, ?5, ?6)",
            params![
                node_id(&project_id, "project", &project_id),
                project_id,
                discovery.project_name,
                discovery.root_path,
                serde_json::to_string(&BTreeMap::from([
                    ("languages".to_string(), discovery.languages.join(",")),
                    ("frameworks".to_string(), discovery.frameworks.join(",")),
                ]))?,
                started_at,
            ],
        )?;
        Ok(())
    })?;

    // Load previously indexed files for incremental sync.
    let existing_files: BTreeMap<String, String> = engine.with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT rel_path, content_hash FROM indexed_files WHERE project_id = ?1",
        )?;
        let rows = stmt.query_map([&project_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        let mut map = BTreeMap::new();
        for r in rows {
            let (p, h) = r?;
            map.insert(p, h);
        }
        Ok(map)
    })?;

    let mut current_rel_set = HashSet::new();
    let mut files_indexed = 0usize;
    let mut files_unchanged = 0usize;
    let mut files_failed = 0usize;
    let mut chunks_written = 0usize;
    let mut chunks_dedup = 0usize;
    let mut vectors_written = 0usize;
    let mut secrets_redacted = 0usize;
    let mut graph_nodes_written = 0usize;
    let mut graph_edges_written = 0usize;
    let mut warnings = Vec::new();
    let mut cancelled = false;

    let mut pending_embed_ids: Vec<(String, String)> = Vec::new();

    for (idx, rel) in rel_files.iter().enumerate() {
        if cancel.map(|c| c.load(Ordering::Relaxed)).unwrap_or(false) {
            cancelled = true;
            break;
        }
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        current_rel_set.insert(rel_str.clone());
        let full_path = canonical.join(rel);

        let raw_bytes = match fs::read(&full_path) {
            Ok(b) => b,
            Err(e) => {
                files_failed += 1;
                warnings.push(format!("Skipped unreadable file {rel_str}: {e}"));
                continue;
            }
        };
        // Reject binary NUL bytes even if extension matched.
        if raw_bytes.iter().take(4096).any(|&b| b == 0) {
            continue;
        }
        let raw_text = String::from_utf8_lossy(&raw_bytes).into_owned();
        let file_hash = sha256_hex(&raw_text);

        if !options.force_reindex && existing_files.get(&rel_str) == Some(&file_hash) {
            files_unchanged += 1;
            continue;
        }

        let (safe_text, did_redact) = if privacy.redact_secrets {
            redact_secrets(&raw_text)
        } else {
            (raw_text, false)
        };
        if did_redact {
            secrets_redacted += 1;
        }

        let chunks = chunk_file(&rel_str, &safe_text);
        let lang = detect_language(&full_path);
        let (gnodes, gedges) = extract_file_graph(&project_id, &rel_str, lang, &safe_text, &chunks);
        let mtime_ms = fs::metadata(&full_path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let now = Utc::now().to_rfc3339();

        let mut seen_chunk_hashes = HashSet::new();
        let mut inserted_for_file = 0usize;
        let file_pending = engine.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            // Remove previous chunks + FTS + vectors for this file.
            {
                let mut stmt = tx.prepare(
                    "SELECT id FROM memory_items WHERE project_id = ?1 AND source_path = ?2 AND category = 'project'",
                )?;
                let old_ids: Vec<String> = stmt
                    .query_map(params![project_id, rel_str], |r| r.get(0))?
                    .filter_map(Result::ok)
                    .collect();
                for old_id in old_ids {
                    tx.execute("DELETE FROM memory_fts WHERE memory_id = ?1", [&old_id])?;
                    tx.execute("DELETE FROM memory_items WHERE id = ?1", [&old_id])?;
                }
            }

            let mut to_embed = Vec::new();
            for chunk in &chunks {
                if !seen_chunk_hashes.insert(chunk.content_hash.clone()) {
                    chunks_dedup += 1;
                    continue;
                }
                let mem_id = format!("mem_{}", Uuid::new_v4().simple());
                tx.execute(
                    "INSERT INTO memory_items (
                        id, project_id, collection_id, category, scope, title, content,
                        source_path, symbol_name, language, line_start, line_end, repo_revision,
                        content_hash, chunk_type, metadata_json, trust, user_approved, active,
                        created_at, updated_at, access_count, redacted
                    ) VALUES (
                        ?1, ?2, ?3, 'project', 'project', ?4, ?5,
                        ?6, ?7, ?8, ?9, ?10, ?11,
                        ?12, ?13, '{}', ?14, 0, 1,
                        ?15, ?15, 0, ?16
                    )",
                    params![
                        mem_id,
                        project_id,
                        collection_id,
                        chunk.title,
                        chunk.content,
                        rel_str,
                        chunk.symbol_name,
                        chunk.language,
                        chunk.line_start as i64,
                        chunk.line_end as i64,
                        discovery.repo_revision,
                        chunk.content_hash,
                        chunk.chunk_type,
                        TrustLevel::Medium.as_str(),
                        now,
                        if did_redact { 1 } else { 0 },
                    ],
                )?;
                tx.execute(
                    "INSERT INTO memory_fts (memory_id, title, content, source_path, symbol_name, category)
                     VALUES (?1, ?2, ?3, ?4, ?5, 'project')",
                    params![
                        mem_id,
                        chunk.title,
                        chunk.content,
                        rel_str,
                        chunk.symbol_name.as_deref().unwrap_or(""),
                    ],
                )?;
                if active_embedder.is_some() {
                    to_embed.push((mem_id, format!("{}\n{}", chunk.title, chunk.content)));
                }
                inserted_for_file += 1;
            }

            // Refresh knowledge graph nodes/edges for this file.
            tx.execute(
                "DELETE FROM knowledge_edges WHERE project_id = ?1 AND evidence_path = ?2",
                params![project_id, rel_str],
            )?;
            for node in &gnodes {
                tx.execute(
                    "INSERT OR REPLACE INTO knowledge_nodes (id, project_id, kind, name, path, symbol, metadata_json, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        node.id,
                        project_id,
                        node.kind,
                        node.name,
                        node.path,
                        node.symbol,
                        serde_json::to_string(&node.metadata)?,
                        now,
                    ],
                )?;
            }
            for edge in &gedges {
                tx.execute(
                    "INSERT OR REPLACE INTO knowledge_edges (id, project_id, from_node, to_node, relation, weight, evidence_path, evidence_line, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        edge.id,
                        project_id,
                        edge.from_node,
                        edge.to_node,
                        edge.relation,
                        edge.weight,
                        edge.evidence_path,
                        edge.evidence_line.map(|n| n as i64),
                        now,
                    ],
                )?;
            }

            tx.execute(
                "INSERT OR REPLACE INTO indexed_files (project_id, rel_path, content_hash, size_bytes, language, last_modified_ms, chunk_count, indexed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    project_id,
                    rel_str,
                    file_hash,
                    raw_bytes.len() as i64,
                    lang,
                    mtime_ms,
                    inserted_for_file as i64,
                    now,
                ],
            )?;
            tx.commit()?;
            Ok(to_embed)
        })?;

        files_indexed += 1;
        chunks_written += inserted_for_file;
        graph_nodes_written += gnodes.len();
        graph_edges_written += gedges.len();
        pending_embed_ids.extend(file_pending);

        if (idx + 1) % 10 == 0 || idx + 1 == rel_files.len() {
            let _ = engine.with_conn(|conn| {
                conn.execute(
                    "UPDATE indexing_jobs SET processed_files = ?1, chunks_written = ?2, chunks_skipped = ?3, last_file = ?4 WHERE id = ?5",
                    params![(idx + 1) as i64, chunks_written as i64, chunks_dedup as i64, rel_str, job_id],
                )?;
                Ok(())
            });
            on_progress(IngestProgress {
                job_id: job_id.clone(),
                project_id: project_id.clone(),
                processed_files: idx + 1,
                total_files: rel_files.len(),
                chunks_written,
                chunks_skipped: chunks_dedup,
                current_file: rel_str,
            });
        }
    }

    // Delete chunks/records for removed files (only if not cancelled mid-walk).
    let mut files_removed = 0usize;
    if !cancelled {
        let removed: Vec<String> = existing_files
            .keys()
            .filter(|k| !current_rel_set.contains(*k))
            .cloned()
            .collect();
        if !removed.is_empty() {
            engine.with_conn(|conn| {
                let tx = conn.unchecked_transaction()?;
                for rel_str in &removed {
                    let mut stmt = tx.prepare(
                        "SELECT id FROM memory_items WHERE project_id = ?1 AND source_path = ?2 AND category = 'project'",
                    )?;
                    let old_ids: Vec<String> = stmt
                        .query_map(params![project_id, rel_str], |r| r.get(0))?
                        .filter_map(Result::ok)
                        .collect();
                    for oid in old_ids {
                        tx.execute("DELETE FROM memory_fts WHERE memory_id = ?1", [&oid])?;
                        tx.execute("DELETE FROM memory_items WHERE id = ?1", [&oid])?;
                    }
                    tx.execute(
                        "DELETE FROM knowledge_edges WHERE project_id = ?1 AND evidence_path = ?2",
                        params![project_id, rel_str],
                    )?;
                    tx.execute(
                        "DELETE FROM knowledge_nodes WHERE project_id = ?1 AND path = ?2",
                        params![project_id, rel_str],
                    )?;
                    tx.execute(
                        "DELETE FROM indexed_files WHERE project_id = ?1 AND rel_path = ?2",
                        params![project_id, rel_str],
                    )?;
                }
                tx.commit()?;
                Ok(())
            })?;
            files_removed = removed.len();
        }
    }

    // Optional batch embedding pass (strictly dimension-checked).
    if !cancelled && !pending_embed_ids.is_empty() {
        if let Some(provider) = active_embedder {
            let info = provider.info();
            let texts: Vec<String> = pending_embed_ids.iter().map(|(_, t)| t.clone()).collect();
            let existing_dims: Option<usize> = engine.with_conn(|conn| {
                Ok(conn
                    .query_row(
                        "SELECT embedding_dims FROM collections WHERE id = ?1",
                        [&collection_id],
                        |r| r.get::<_, Option<i64>>(0),
                    )
                    .ok()
                    .flatten()
                    .map(|d| d as usize))
            })?;
            match provider.embed_batch_blocking(&texts, existing_dims, cancel) {
                Ok(vecs) => {
                    if let Some(first) = vecs.first() {
                        let dims = first.len();
                        let now = Utc::now().to_rfc3339();
                        engine.with_conn(|conn| {
                            let tx = conn.unchecked_transaction()?;
                            for ((mem_id, _), vec) in pending_embed_ids.iter().zip(vecs.iter()) {
                                tx.execute(
                                    "INSERT OR REPLACE INTO memory_vectors (memory_id, collection_id, model_id, dimensions, vector_blob, l2_norm, created_at)
                                     VALUES (?1, ?2, ?3, ?4, ?5, 1.0, ?6)",
                                    params![
                                        mem_id,
                                        collection_id,
                                        info.model_id,
                                        dims as i64,
                                        serialize_f32_le(vec),
                                        now,
                                    ],
                                )?;
                                vectors_written += 1;
                            }
                            tx.execute(
                                "UPDATE collections SET embedding_provider = ?1, embedding_model = ?2, embedding_dims = ?3, updated_at = ?4 WHERE id = ?5",
                                params![info.provider, info.model_id, dims as i64, now, collection_id],
                            )?;
                            tx.commit()?;
                            Ok(())
                        })?;
                    }
                }
                Err(e) => {
                    warnings.push(format!(
                        "Chunks indexed lexically, but embedding generation failed: {e}"
                    ));
                }
            }
        }
    }

    let final_status = if cancelled { "cancelled" } else { "completed" };
    let finished_at = Utc::now().to_rfc3339();
    engine.with_conn(|conn| {
        conn.execute(
            "UPDATE indexing_jobs SET status = ?1, finished_at = ?2, failed_files = ?3, chunks_written = ?4, chunks_skipped = ?5, cancel_requested = ?6 WHERE id = ?7",
            params![
                final_status,
                finished_at,
                files_failed as i64,
                chunks_written as i64,
                chunks_dedup as i64,
                if cancelled { 1 } else { 0 },
                job_id,
            ],
        )?;
        if !cancelled {
            conn.execute(
                "UPDATE projects SET last_indexed_at = ?1 WHERE id = ?2",
                params![finished_at, project_id],
            )?;
        }
        Ok(())
    })?;

    Ok(IngestReport {
        job_id,
        project_id,
        status: final_status.to_string(),
        discovery,
        files_scanned: rel_files.len(),
        files_indexed,
        files_unchanged,
        files_removed,
        files_failed,
        chunks_written,
        chunks_deduplicated: chunks_dedup,
        vectors_written,
        secrets_redacted_count: secrets_redacted,
        graph_nodes_written,
        graph_edges_written,
        warnings,
    })
}
