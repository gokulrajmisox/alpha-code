use crate::chunker::sha256_hex;
use crate::embeddings::{EmbeddingProvider, ReembedMigrationPlan, build_reembed_plan, serialize_f32_le};
use crate::graph::{GraphQueryOptions, edge_id, node_id};
use crate::privacy::{check_storage_permission, redact_secrets};
use crate::retrieval::{ExactSqliteVectorIndex, Reranker, execute_search, load_items_by_ids};
use crate::schema::{
    apply_migrations, backup_database, check_fts5_available, configure_connection,
    current_schema_version, run_integrity_check, validate_backup_file,
};
use crate::types::*;
use anyhow::{Context, Result, bail};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum MemoryError {
    #[error("permission denied: {0}")]
    PermissionDenied(String),
    #[error("not found: {0}")]
    NotFound(String),
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

pub struct AlphaMemoryEngine {
    db_path: Option<PathBuf>,
    conn: Arc<Mutex<Connection>>,
}

impl AlphaMemoryEngine {
    pub fn open(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("failed to create memory directory {}", parent.display()))?;
        }
        let conn = Connection::open(db_path)
            .with_context(|| format!("failed to open ALPHA MEMORY db {}", db_path.display()))?;
        configure_connection(&conn)?;
        // Safety-first: create a verified backup before upgrading an existing on-disk DB.
        let prev_ver = current_schema_version(&conn);
        if prev_ver > 0 && prev_ver < crate::schema::SCHEMA_VERSION {
            let bak = db_path.with_extension(format!("db.v{prev_ver}.bak"));
            if !bak.exists() {
                let _ = backup_database(&conn, &bak);
            }
        }
        apply_migrations(&conn)?;
        Ok(Self {
            db_path: Some(db_path.to_path_buf()),
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        configure_connection(&conn)?;
        apply_migrations(&conn)?;
        Ok(Self {
            db_path: None,
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    pub fn default_db_path(alpha_home: &Path) -> PathBuf {
        alpha_home.join("memory").join("alpha-memory.db")
    }

    pub fn with_conn<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let guard = self.conn.lock().expect("ALPHA MEMORY mutex poisoned");
        f(&guard)
    }

    pub fn ensure_project_for_path(&self, root: &Path, name_override: Option<&str>) -> Result<String> {
        let canonical = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        let root_str = canonical.to_string_lossy().to_string();
        let default_name = canonical
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("project")
            .to_string();
        let name = name_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(&default_name)
            .to_string();

        self.with_conn(|conn| {
            let existing: Option<String> = conn
                .query_row(
                    "SELECT id FROM projects WHERE root_path = ?1",
                    [&root_str],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(id) = existing {
                return Ok(id);
            }
            let id = format!("proj_{}", &sha256_hex(&root_str)[..12]);
            conn.execute(
                "INSERT INTO projects (id, name, root_path) VALUES (?1, ?2, ?3)",
                params![id, name, root_str],
            )?;
            Ok(id)
        })
    }

    pub fn ensure_default_collection(
        &self,
        project_id: Option<&str>,
        name: &str,
        category: MemoryCategory,
        provider: &str,
        model: &str,
    ) -> Result<String> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let existing: Option<String> = match project_id {
                Some(pid) => conn
                    .query_row(
                        "SELECT id FROM collections WHERE project_id = ?1 AND name = ?2",
                        params![pid, name],
                        |r| r.get(0),
                    )
                    .optional()?,
                None => conn
                    .query_row(
                        "SELECT id FROM collections WHERE project_id IS NULL AND name = ?1",
                        [name],
                        |r| r.get(0),
                    )
                    .optional()?,
            };
            if let Some(id) = existing {
                return Ok(id);
            }
            let id = format!("col_{}", Uuid::new_v4().simple());
            conn.execute(
                "INSERT INTO collections (id, project_id, name, category, embedding_provider, embedding_model, status, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'ready', ?7, ?7)",
                params![id, project_id, name, category.as_str(), provider, model, now],
            )?;
            Ok(id)
        })
    }

    pub fn store_item(&self, input: MemoryItemInput) -> Result<MemoryItemRecord, MemoryError> {
        if input.title.trim().is_empty() || input.content.trim().is_empty() {
            return Err(MemoryError::InvalidInput(
                "Memory title and content must be non-empty.".to_string(),
            ));
        }
        if input.scope == MemoryScope::Agent && input.agent_id.as_deref().unwrap_or("").trim().is_empty() {
            return Err(MemoryError::InvalidInput(
                "Agent-scoped memory requires a non-empty agent_id.".to_string(),
            ));
        }
        let privacy = self.get_privacy_settings().map_err(MemoryError::Other)?;
        check_storage_permission(input.category, input.user_approved, &privacy)
            .map_err(MemoryError::PermissionDenied)?;

        let (safe_content, did_redact_c) = if privacy.redact_secrets {
            redact_secrets(&input.content)
        } else {
            (input.content.clone(), false)
        };
        let (safe_title, did_redact_t) = if privacy.redact_secrets {
            redact_secrets(&input.title)
        } else {
            (input.title.clone(), false)
        };
        let redacted = did_redact_c || did_redact_t;
        let content_hash = sha256_hex(&safe_content);
        let collection_id = match input.collection_id {
            Some(cid) => cid,
            None => self
                .ensure_default_collection(
                    input.project_id.as_deref(),
                    &format!("{}_default", input.category.as_str()),
                    input.category,
                    "lexical_only",
                    "none",
                )
                .map_err(MemoryError::Other)?,
        };
        let id = format!("mem_{}", Uuid::new_v4().simple());
        let now = Utc::now().to_rfc3339();
        let meta_json = serde_json::to_string(&input.metadata).unwrap_or_else(|_| "{}".to_string());
        let chunk_type = input.chunk_type.unwrap_or_else(|| "note".to_string());

        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            tx.execute(
                "INSERT INTO memory_items (
                    id, project_id, collection_id, category, scope, agent_id, agent_role,
                    title, content, source_path, symbol_name, language, line_start, line_end,
                    repo_revision, content_hash, chunk_type, metadata_json, trust, user_approved,
                    active, created_at, updated_at, access_count, redacted
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6, ?7,
                    ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                    ?15, ?16, ?17, ?18, ?19, ?20,
                    1, ?21, ?21, 0, ?22
                )",
                params![
                    id,
                    input.project_id,
                    collection_id,
                    input.category.as_str(),
                    input.scope.as_str(),
                    input.agent_id,
                    input.agent_role,
                    safe_title,
                    safe_content,
                    input.source_path,
                    input.symbol_name,
                    input.language,
                    input.line_start.map(|v| v as i64),
                    input.line_end.map(|v| v as i64),
                    input.repo_revision,
                    content_hash,
                    chunk_type,
                    meta_json,
                    input.trust.as_str(),
                    if input.user_approved { 1 } else { 0 },
                    now,
                    if redacted { 1 } else { 0 },
                ],
            )?;
            tx.execute(
                "INSERT INTO memory_fts (memory_id, title, content, source_path, symbol_name, category)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    id,
                    safe_title,
                    safe_content,
                    input.source_path.as_deref().unwrap_or(""),
                    input.symbol_name.as_deref().unwrap_or(""),
                    input.category.as_str(),
                ],
            )?;
            tx.commit()?;
            let mut items = load_items_by_ids(conn, &[id.clone()])?;
            items.pop().context("inserted memory item missing")
        })
        .map_err(MemoryError::Other)
    }

    pub fn store_vector(
        &self,
        memory_id: &str,
        model_id: &str,
        vector: &[f32],
    ) -> Result<(), MemoryError> {
        let norm = crate::embeddings::validate_vector(vector, None)
            .map_err(|e| MemoryError::InvalidInput(e.to_string()))?;
        let normalized: Vec<f32> = vector.iter().map(|v| *v / norm).collect();
        let dims = normalized.len();
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let collection_id: String = conn.query_row(
                "SELECT collection_id FROM memory_items WHERE id = ?1",
                [memory_id],
                |r| r.get(0),
            )?;
            let existing_space: Option<(String, Option<i64>)> = conn
                .query_row(
                    "SELECT embedding_model, embedding_dims FROM collections WHERE id = ?1",
                    [&collection_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            if let Some((col_model, Some(col_dims))) = existing_space {
                if col_model != "none" && col_dims as usize != dims {
                    bail!(
                        "Cannot mix vector dimension {dims} into collection '{collection_id}' configured for model '{col_model}' with dimension {col_dims}"
                    );
                }
            }
            conn.execute(
                "INSERT OR REPLACE INTO memory_vectors (memory_id, collection_id, model_id, dimensions, vector_blob, l2_norm, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 1.0, ?6)",
                params![memory_id, collection_id, model_id, dims as i64, serialize_f32_le(&normalized), now],
            )?;
            conn.execute(
                "UPDATE collections SET embedding_model = ?1, embedding_dims = ?2, updated_at = ?3 WHERE id = ?4",
                params![model_id, dims as i64, now, collection_id],
            )?;
            Ok(())
        })
        .map_err(MemoryError::Other)
    }

    pub fn get_item(&self, memory_id: &str, requesting_agent_id: Option<&str>) -> Result<MemoryItemRecord, MemoryError> {
        let mut items = self
            .with_conn(|conn| load_items_by_ids(conn, &[memory_id.to_string()]))
            .map_err(MemoryError::Other)?;
        let item = items
            .pop()
            .ok_or_else(|| MemoryError::NotFound(memory_id.to_string()))?;
        if item.scope == MemoryScope::Agent && item.agent_id.as_deref() != requesting_agent_id {
            return Err(MemoryError::PermissionDenied(
                "Cannot read another agent's private memory.".to_string(),
            ));
        }
        Ok(item)
    }

    pub fn delete_item(&self, memory_id: &str, requesting_agent_id: Option<&str>) -> Result<bool, MemoryError> {
        let item = self.get_item(memory_id, requesting_agent_id)?;
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            tx.execute("DELETE FROM memory_fts WHERE memory_id = ?1", [&item.id])?;
            let affected = tx.execute("DELETE FROM memory_items WHERE id = ?1", [&item.id])?;
            tx.commit()?;
            Ok(affected > 0)
        })
        .map_err(MemoryError::Other)
    }

    pub fn delete_project(&self, project_id: &str) -> Result<bool> {
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            tx.execute(
                "DELETE FROM memory_fts WHERE memory_id IN (SELECT id FROM memory_items WHERE project_id = ?1)",
                [project_id],
            )?;
            let affected = tx.execute("DELETE FROM projects WHERE id = ?1", [project_id])?;
            tx.commit()?;
            Ok(affected > 0)
        })
    }

    pub fn search(&self, req: &SearchQuery) -> Result<SearchResponse> {
        self.search_with_provider(req, None, None)
    }

    pub fn search_with_provider(
        &self,
        req: &SearchQuery,
        embedder: Option<&dyn EmbeddingProvider>,
        reranker: Option<&dyn Reranker>,
    ) -> Result<SearchResponse> {
        self.with_conn(|conn| {
            let index = ExactSqliteVectorIndex;
            execute_search(conn, req, embedder, &index, reranker)
        })
    }

    pub fn list_projects(&self) -> Result<Vec<ProjectIndexRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT p.id, p.name, p.root_path, p.repo_revision, p.languages_json, p.frameworks_json, p.last_indexed_at,
                        (SELECT COUNT(*) FROM indexed_files f WHERE f.project_id = p.id),
                        (SELECT COUNT(*) FROM memory_items m WHERE m.project_id = p.id AND m.active = 1),
                        (SELECT COUNT(*) FROM memory_vectors v JOIN memory_items m ON m.id = v.memory_id WHERE m.project_id = p.id),
                        (SELECT COUNT(*) FROM knowledge_nodes n WHERE n.project_id = p.id),
                        (SELECT COUNT(*) FROM knowledge_edges e WHERE e.project_id = p.id),
                        (SELECT j.status FROM indexing_jobs j WHERE j.project_id = p.id ORDER BY j.started_at DESC LIMIT 1)
                 FROM projects p
                 ORDER BY COALESCE(p.last_indexed_at, '') DESC, p.name ASC",
            )?;
            let iter = stmt.query_map([], |r| {
                let langs: String = r.get(4)?;
                let fws: String = r.get(5)?;
                Ok(ProjectIndexRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    root_path: r.get(2)?,
                    repo_revision: r.get(3)?,
                    languages: serde_json::from_str(&langs).unwrap_or_default(),
                    frameworks: serde_json::from_str(&fws).unwrap_or_default(),
                    indexed_files: r.get::<_, i64>(7)? as usize,
                    chunk_count: r.get::<_, i64>(8)? as usize,
                    vector_count: r.get::<_, i64>(9)? as usize,
                    graph_node_count: r.get::<_, i64>(10)? as usize,
                    graph_edge_count: r.get::<_, i64>(11)? as usize,
                    last_indexed_at: r.get(6)?,
                    last_job_status: r.get(12)?,
                })
            })?;
            let mut out = Vec::new();
            for row in iter {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn list_collections(&self, project_id: Option<&str>) -> Result<Vec<CollectionRecord>> {
        self.with_conn(|conn| {
            let sql = "SELECT c.id, c.project_id, c.name, c.category, c.embedding_provider,
                              c.embedding_model, c.embedding_dims, c.status, c.created_at, c.updated_at,
                              (SELECT COUNT(*) FROM memory_items m WHERE m.collection_id = c.id AND m.active = 1),
                              (SELECT COUNT(*) FROM memory_vectors v WHERE v.collection_id = c.id)
                       FROM collections c
                       WHERE (?1 IS NULL OR c.project_id = ?1)
                       ORDER BY c.updated_at DESC";
            let mut stmt = conn.prepare(sql)?;
            let iter = stmt.query_map([project_id], |r| {
                let cat: String = r.get(3)?;
                Ok(CollectionRecord {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    name: r.get(2)?,
                    category: MemoryCategory::parse(&cat).unwrap_or(MemoryCategory::Project),
                    embedding_provider: r.get(4)?,
                    embedding_model: r.get(5)?,
                    embedding_dims: r.get::<_, Option<i64>>(6)?.map(|d| d as usize),
                    status: r.get(7)?,
                    created_at: r.get(8)?,
                    updated_at: r.get(9)?,
                    chunk_count: r.get::<_, i64>(10)? as usize,
                    vector_count: r.get::<_, i64>(11)? as usize,
                })
            })?;
            let mut out = Vec::new();
            for row in iter {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn plan_collection_reembed(
        &self,
        collection_id: &str,
        new_model_id: &str,
        new_dims: Option<usize>,
    ) -> Result<ReembedMigrationPlan> {
        self.with_conn(|conn| {
            let (old_model, old_dims, count): (String, Option<i64>, i64) = conn.query_row(
                "SELECT c.embedding_model, c.embedding_dims,
                        (SELECT COUNT(*) FROM memory_items m WHERE m.collection_id = c.id AND m.active = 1)
                 FROM collections c WHERE c.id = ?1",
                [collection_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )?;
            Ok(build_reembed_plan(
                collection_id,
                &old_model,
                old_dims.map(|d| d as usize),
                new_model_id,
                new_dims,
                count as usize,
            ))
        })
    }

    pub fn list_items(
        &self,
        project_id: Option<&str>,
        category: Option<MemoryCategory>,
        requesting_agent_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<MemoryItemRecord>> {
        let cap = limit.clamp(1, 500) as i64;
        let ids: Vec<String> = self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id FROM memory_items
                 WHERE active = 1
                   AND (?1 IS NULL OR project_id = ?1)
                   AND (?2 IS NULL OR category = ?2)
                   AND (scope != 'agent' OR agent_id = ?3)
                 ORDER BY updated_at DESC
                 LIMIT ?4",
            )?;
            let cat_s = category.map(|c| c.as_str().to_string());
            let iter = stmt.query_map(params![project_id, cat_s, requesting_agent_id, cap], |r| r.get(0))?;
            Ok(iter.filter_map(Result::ok).collect())
        })?;
        self.with_conn(|conn| load_items_by_ids(conn, &ids))
    }

    pub fn query_graph(&self, opts: &GraphQueryOptions) -> Result<KnowledgeGraphSnapshot> {
        let cap = opts.limit.unwrap_or(150).clamp(1, 500) as i64;
        let search_like = opts
            .search
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{}%", s.to_ascii_lowercase()));

        self.with_conn(|conn| {
            let mut n_stmt = conn.prepare(
                "SELECT id, project_id, kind, name, path, symbol, metadata_json, updated_at
                 FROM knowledge_nodes
                 WHERE project_id = ?1
                   AND (?2 IS NULL OR kind = ?2)
                   AND (?3 IS NULL OR lower(name) LIKE ?3 OR lower(COALESCE(path, '')) LIKE ?3)
                 ORDER BY kind, name
                 LIMIT ?4",
            )?;
            let nodes: Vec<KnowledgeNode> = n_stmt
                .query_map(params![opts.project_id, opts.node_kind, search_like, cap], |r| {
                    let meta_raw: String = r.get(6)?;
                    Ok(KnowledgeNode {
                        id: r.get(0)?,
                        project_id: r.get(1)?,
                        kind: r.get(2)?,
                        name: r.get(3)?,
                        path: r.get(4)?,
                        symbol: r.get(5)?,
                        metadata: serde_json::from_str(&meta_raw).unwrap_or_default(),
                        updated_at: r.get(7)?,
                    })
                })?
                .filter_map(Result::ok)
                .collect();

            let mut e_stmt = conn.prepare(
                "SELECT id, project_id, from_node, to_node, relation, weight, evidence_path, evidence_line, created_at
                 FROM knowledge_edges
                 WHERE project_id = ?1
                   AND (?2 IS NULL OR relation = ?2)
                 LIMIT ?3",
            )?;
            let edges: Vec<KnowledgeEdge> = e_stmt
                .query_map(params![opts.project_id, opts.relation, cap * 2], |r| {
                    Ok(KnowledgeEdge {
                        id: r.get(0)?,
                        project_id: r.get(1)?,
                        from_node: r.get(2)?,
                        to_node: r.get(3)?,
                        relation: r.get(4)?,
                        weight: r.get(5)?,
                        evidence_path: r.get(6)?,
                        evidence_line: r.get::<_, Option<i64>>(7)?.map(|v| v as usize),
                        created_at: r.get(8)?,
                    })
                })?
                .filter_map(Result::ok)
                .collect();

            Ok(KnowledgeGraphSnapshot {
                project_id: opts.project_id.clone(),
                nodes,
                edges,
            })
        })
    }

    pub fn link_graph_relation(
        &self,
        project_id: &str,
        from_kind: &str,
        from_name: &str,
        relation: &str,
        to_kind: &str,
        to_name: &str,
        evidence_path: Option<&str>,
    ) -> Result<()> {
        let now = Utc::now().to_rfc3339();
        let f_id = node_id(project_id, from_kind, from_name);
        let t_id = node_id(project_id, to_kind, to_name);
        let e_id = edge_id(&f_id, relation, &t_id);
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            tx.execute(
                "INSERT OR IGNORE INTO knowledge_nodes (id, project_id, kind, name, path, symbol, metadata_json, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, NULL, '{}', ?6)",
                params![f_id, project_id, from_kind, from_name, evidence_path, now],
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO knowledge_nodes (id, project_id, kind, name, path, symbol, metadata_json, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, NULL, '{}', ?6)",
                params![t_id, project_id, to_kind, to_name, evidence_path, now],
            )?;
            tx.execute(
                "INSERT OR REPLACE INTO knowledge_edges (id, project_id, from_node, to_node, relation, weight, evidence_path, evidence_line, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 1.0, ?6, NULL, ?7)",
                params![e_id, project_id, f_id, t_id, relation, evidence_path, now],
            )?;
            tx.commit()?;
            Ok(())
        })
    }

    pub fn list_exclusion_rules(&self, project_id: Option<&str>) -> Result<Vec<ExclusionRule>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, project_id, pattern, reason, built_in
                 FROM exclusion_rules
                 WHERE project_id IS NULL OR project_id = ?1
                 ORDER BY pattern ASC",
            )?;
            let iter = stmt.query_map([project_id], |r| {
                Ok(ExclusionRule {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    pattern: r.get(2)?,
                    reason: r.get(3)?,
                    built_in: r.get::<_, i64>(4)? != 0,
                })
            })?;
            Ok(iter.filter_map(Result::ok).collect())
        })
    }

    pub fn add_exclusion_rule(&self, project_id: Option<&str>, pattern: &str, reason: &str) -> Result<ExclusionRule> {
        let pat = pattern.trim();
        if pat.is_empty() {
            bail!("Exclusion pattern cannot be empty.");
        }
        let rule = ExclusionRule {
            id: format!("excl_{}", Uuid::new_v4().simple()),
            project_id: project_id.map(str::to_string),
            pattern: pat.to_string(),
            reason: if reason.trim().is_empty() {
                "User configured exclusion".to_string()
            } else {
                reason.trim().to_string()
            },
            built_in: false,
        };
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO exclusion_rules (id, project_id, pattern, reason, built_in) VALUES (?1, ?2, ?3, ?4, 0)",
                params![rule.id, rule.project_id, rule.pattern, rule.reason],
            )?;
            Ok(())
        })?;
        Ok(rule)
    }

    pub fn remove_exclusion_rule(&self, rule_id: &str) -> Result<bool> {
        self.with_conn(|conn| {
            let affected = conn.execute(
                "DELETE FROM exclusion_rules WHERE id = ?1 AND built_in = 0",
                [rule_id],
            )?;
            Ok(affected > 0)
        })
    }

    pub fn get_privacy_settings(&self) -> Result<PrivacySettings> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT local_only, allow_remote_embeddings, store_episodic,
                        store_preferences_explicit_only, max_storage_mb, retention_days,
                        redact_secrets, max_concurrent_workers
                 FROM privacy_settings WHERE id = 1",
                [],
                |r| {
                    Ok(PrivacySettings {
                        local_only: r.get::<_, i64>(0)? != 0,
                        allow_remote_embeddings: r.get::<_, i64>(1)? != 0,
                        store_episodic: r.get::<_, i64>(2)? != 0,
                        store_preferences_explicit_only: r.get::<_, i64>(3)? != 0,
                        max_storage_mb: r.get::<_, i64>(4)? as u64,
                        retention_days: r.get::<_, i64>(5)? as u32,
                        redact_secrets: r.get::<_, i64>(6)? != 0,
                        max_concurrent_workers: r.get::<_, i64>(7)? as usize,
                    })
                },
            )
            .map_err(Into::into)
        })
    }

    pub fn update_privacy_settings(&self, s: &PrivacySettings) -> Result<PrivacySettings> {
        let clamped_workers = s.max_concurrent_workers.clamp(1, 8);
        let clamped_retention = s.retention_days.clamp(1, 3650);
        let clamped_storage = s.max_storage_mb.clamp(64, 102_400);
        self.with_conn(|conn| {
            conn.execute(
                "UPDATE privacy_settings SET
                    local_only = ?1,
                    allow_remote_embeddings = ?2,
                    store_episodic = ?3,
                    store_preferences_explicit_only = ?4,
                    max_storage_mb = ?5,
                    retention_days = ?6,
                    redact_secrets = ?7,
                    max_concurrent_workers = ?8
                 WHERE id = 1",
                params![
                    if s.local_only { 1 } else { 0 },
                    if s.allow_remote_embeddings { 1 } else { 0 },
                    if s.store_episodic { 1 } else { 0 },
                    if s.store_preferences_explicit_only { 1 } else { 0 },
                    clamped_storage as i64,
                    clamped_retention as i64,
                    if s.redact_secrets { 1 } else { 0 },
                    clamped_workers as i64,
                ],
            )?;
            Ok(())
        })?;
        self.get_privacy_settings()
    }

    pub fn list_indexing_jobs(&self, project_id: Option<&str>) -> Result<Vec<IndexingJobRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, project_id, status, total_files, processed_files, chunks_written,
                        chunks_skipped, failed_files, last_file, started_at, finished_at, error, cancel_requested
                 FROM indexing_jobs
                 WHERE (?1 IS NULL OR project_id = ?1)
                 ORDER BY started_at DESC
                 LIMIT 30",
            )?;
            let iter = stmt.query_map([project_id], |r| {
                Ok(IndexingJobRecord {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    status: r.get(2)?,
                    total_files: r.get::<_, i64>(3)? as usize,
                    processed_files: r.get::<_, i64>(4)? as usize,
                    chunks_written: r.get::<_, i64>(5)? as usize,
                    chunks_skipped: r.get::<_, i64>(6)? as usize,
                    failed_files: r.get::<_, i64>(7)? as usize,
                    last_file: r.get(8)?,
                    started_at: r.get(9)?,
                    finished_at: r.get(10)?,
                    error: r.get(11)?,
                    cancel_requested: r.get::<_, i64>(12)? != 0,
                })
            })?;
            Ok(iter.filter_map(Result::ok).collect())
        })
    }

    pub fn storage_stats(&self) -> Result<MemoryStorageStats> {
        let db_size = self
            .db_path
            .as_ref()
            .and_then(|p| fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(0);
        let wal_size = self
            .db_path
            .as_ref()
            .map(|p| PathBuf::from(format!("{}-wal", p.display())))
            .and_then(|p| fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(0);

        self.with_conn(|conn| {
            let count = |sql: &str| -> usize {
                conn.query_row(sql, [], |r| r.get::<_, i64>(0)).unwrap_or(0) as usize
            };
            let mut cat_stmt =
                conn.prepare("SELECT category, COUNT(*) FROM memory_items WHERE active = 1 GROUP BY category")?;
            let mut category_counts = BTreeMap::new();
            for row in cat_stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))? {
                if let Ok((k, v)) = row {
                    category_counts.insert(k, v as usize);
                }
            }
            let mut emb_stmt = conn.prepare(
                "SELECT model_id, dimensions, COUNT(*) FROM memory_vectors GROUP BY model_id, dimensions",
            )?;
            let embedding_models: Vec<EmbeddingSpaceSummary> = emb_stmt
                .query_map([], |r| {
                    Ok(EmbeddingSpaceSummary {
                        model_id: r.get(0)?,
                        dimensions: r.get::<_, i64>(1)? as usize,
                        vector_count: r.get::<_, i64>(2)? as usize,
                    })
                })?
                .filter_map(Result::ok)
                .collect();

            Ok(MemoryStorageStats {
                db_path: self
                    .db_path
                    .as_ref()
                    .map(|p| p.to_string_lossy().to_string())
                    .unwrap_or_else(|| ":memory:".to_string()),
                schema_version: current_schema_version(conn),
                db_size_bytes: db_size,
                wal_size_bytes: wal_size,
                total_projects: count("SELECT COUNT(*) FROM projects"),
                total_collections: count("SELECT COUNT(*) FROM collections"),
                total_items: count("SELECT COUNT(*) FROM memory_items"),
                active_items: count("SELECT COUNT(*) FROM memory_items WHERE active = 1"),
                total_vectors: count("SELECT COUNT(*) FROM memory_vectors"),
                total_graph_nodes: count("SELECT COUNT(*) FROM knowledge_nodes"),
                total_graph_edges: count("SELECT COUNT(*) FROM knowledge_edges"),
                category_counts,
                embedding_models,
                integrity_ok: run_integrity_check(conn),
                fts5_enabled: check_fts5_available(conn),
            })
        })
    }

    pub fn create_backup(&self, dest_path: &Path) -> Result<BackupReport> {
        let bytes = self.with_conn(|conn| backup_database(conn, dest_path))?;
        let schema_version = validate_backup_file(dest_path)?;
        Ok(BackupReport {
            backup_path: dest_path.to_string_lossy().to_string(),
            bytes,
            integrity_ok: true,
            schema_version,
            created_at: Utc::now().to_rfc3339(),
        })
    }

    /// Validate and restore a backup SQLite database onto the active path cleanly.
    pub fn restore_from_backup(backup_path: &Path, target_db_path: &Path) -> Result<Self> {
        validate_backup_file(backup_path)?;
        if let Some(parent) = target_db_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = target_db_path.with_extension(format!("restore.{}.tmp", Uuid::new_v4().simple()));
        fs::copy(backup_path, &tmp)?;
        // Remove stale WAL/SHM before atomic swap.
        let _ = fs::remove_file(format!("{}-wal", target_db_path.display()));
        let _ = fs::remove_file(format!("{}-shm", target_db_path.display()));
        fs::rename(&tmp, target_db_path)?;
        Self::open(target_db_path)
    }

    /// Read-only import from legacy `alpha-memory-types` JSON store (`global.json` / `projects/*.json`).
    /// Never modifies or deletes legacy files.
    pub fn import_legacy_json(
        &self,
        json_path: &Path,
        project_id: Option<&str>,
    ) -> Result<LegacyImportReport> {
        let raw = fs::read_to_string(json_path)
            .with_context(|| format!("failed reading legacy memory file {}", json_path.display()))?;
        let stripped = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
        let parsed: serde_json::Value = serde_json::from_str(stripped)
            .context("invalid JSON in legacy memory file")?;
        let entries = parsed
            .get("entries")
            .and_then(serde_json::Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut imported = 0usize;
        let mut skipped = 0usize;
        let mut redacted = 0usize;
        let mut warnings = Vec::new();

        for entry in entries {
            let Some(content) = entry.get("content").and_then(serde_json::Value::as_str) else {
                skipped += 1;
                continue;
            };
            let cat_raw = entry
                .get("category")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("fact");
            let (category, approved) = match cat_raw {
                "preference" => (MemoryCategory::Preference, true),
                "correction" => (MemoryCategory::Episodic, false),
                _ => (MemoryCategory::Semantic, false),
            };
            let title = content.lines().next().unwrap_or("Legacy memory").chars().take(80).collect::<String>();
            let res = self.store_item(MemoryItemInput {
                project_id: project_id.map(str::to_string),
                collection_id: None,
                category,
                scope: if project_id.is_some() {
                    MemoryScope::Project
                } else {
                    MemoryScope::Global
                },
                agent_id: None,
                agent_role: None,
                title,
                content: content.to_string(),
                source_path: Some(json_path.to_string_lossy().to_string()),
                symbol_name: None,
                language: None,
                line_start: None,
                line_end: None,
                repo_revision: None,
                chunk_type: Some("legacy_import".to_string()),
                metadata: BTreeMap::from([("legacy_category".to_string(), cat_raw.to_string())]),
                trust: TrustLevel::Medium,
                user_approved: approved,
            });
            match res {
                Ok(rec) => {
                    imported += 1;
                    if rec.redacted {
                        redacted += 1;
                    }
                }
                Err(e) => {
                    skipped += 1;
                    warnings.push(e.to_string());
                }
            }
        }

        Ok(LegacyImportReport {
            source_path: json_path.to_string_lossy().to_string(),
            imported,
            skipped,
            redacted,
            warnings,
        })
    }

    pub fn prune_expired_episodic(&self, older_than_days: u32) -> Result<usize> {
        let cutoff = (Utc::now() - chrono::Duration::days(older_than_days as i64)).to_rfc3339();
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            tx.execute(
                "DELETE FROM memory_fts WHERE memory_id IN (SELECT id FROM memory_items WHERE category = 'episodic' AND updated_at < ?1)",
                [&cutoff],
            )?;
            let deleted = tx.execute(
                "DELETE FROM memory_items WHERE category = 'episodic' AND updated_at < ?1",
                [&cutoff],
            )?;
            tx.commit()?;
            Ok(deleted)
        })
    }
}
