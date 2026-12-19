use crate::embeddings::{EmbeddingError, EmbeddingProvider, cosine_similarity, deserialize_f32_le};
use crate::types::{
    EvidenceCitation, MemoryCategory, MemoryItemRecord, MemoryScope, SearchHit, SearchMode,
    SearchQuery, SearchResponse, TrustLevel,
};
use anyhow::Result;
use rusqlite::{Connection, params_from_iter};
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

/// Abstract vector index interface so SQLite exact search can be swapped for ANN/HNSW later
/// without changing higher-level retrieval or context assembly.
pub trait VectorIndex: Send + Sync {
    fn search(
        &self,
        conn: &Connection,
        query_vec: &[f32],
        query_model_id: &str,
        project_id: Option<&str>,
        limit: usize,
    ) -> Result<(Vec<(String, f32)>, usize)>;
}

/// Exact cosine similarity scan over L2-normalized f32 BLOBs stored in SQLite.
/// Enforces strict `(model_id, dimensions)` isolation so vectors from different
/// models or dimensions are never compared.
pub struct ExactSqliteVectorIndex;

impl VectorIndex for ExactSqliteVectorIndex {
    fn search(
        &self,
        conn: &Connection,
        query_vec: &[f32],
        query_model_id: &str,
        project_id: Option<&str>,
        limit: usize,
    ) -> Result<(Vec<(String, f32)>, usize)> {
        let q_dims = query_vec.len();
        let sql = if project_id.is_some() {
            "SELECT v.memory_id, v.model_id, v.dimensions, v.vector_blob
             FROM memory_vectors v
             JOIN memory_items m ON m.id = v.memory_id
             WHERE m.active = 1 AND m.project_id = ?1"
        } else {
            "SELECT v.memory_id, v.model_id, v.dimensions, v.vector_blob
             FROM memory_vectors v
             JOIN memory_items m ON m.id = v.memory_id
             WHERE m.active = 1"
        };
        let mut stmt = conn.prepare(sql)?;
        let rows = if let Some(pid) = project_id {
            stmt.query_map([pid], map_vec_row)?
        } else {
            stmt.query_map([], map_vec_row)?
        };

        let mut scored: Vec<(String, f32)> = Vec::new();
        let mut skipped = 0usize;
        for row in rows {
            let (id, model_id, dims, blob) = row?;
            if model_id != query_model_id || dims != q_dims {
                skipped += 1;
                continue;
            }
            let Ok(vec) = deserialize_f32_le(&blob) else {
                skipped += 1;
                continue;
            };
            if let Ok(sim) = cosine_similarity(query_vec, &vec) {
                scored.push((id, sim));
            } else {
                skipped += 1;
            }
        }
        scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        scored.truncate(limit);
        Ok((scored, skipped))
    }
}

fn map_vec_row(
    row: &rusqlite::Row<'_>,
) -> rusqlite::Result<(String, String, usize, Vec<u8>)> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get::<_, i64>(2)? as usize,
        row.get(3)?,
    ))
}

/// Optional post-retrieval reranker hook.
pub trait Reranker: Send + Sync {
    fn rerank(&self, query: &str, hits: &mut Vec<SearchHit>);
}

/// Convert arbitrary user/code queries into a safe FTS5 MATCH expression so punctuation,
/// colons, brackets, or reserved keywords never trigger SQLite syntax errors.
pub fn sanitize_fts5_query(raw: &str) -> String {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .map(str::trim)
        .filter(|t| t.len() >= 2 && !matches!(t.to_ascii_uppercase().as_str(), "AND" | "OR" | "NOT" | "NEAR"))
        .take(12)
        .map(|t| format!("\"{}\"*", t.replace('"', "")))
        .collect();
    if tokens.is_empty() {
        return String::new();
    }
    tokens.join(" OR ")
}

pub fn execute_search(
    conn: &Connection,
    req: &SearchQuery,
    embedder: Option<&dyn EmbeddingProvider>,
    vector_index: &dyn VectorIndex,
    reranker: Option<&dyn Reranker>,
) -> Result<SearchResponse> {
    let start = Instant::now();
    let limit = req.limit.clamp(1, 100);
    let candidate_limit = (limit * 4).max(40);
    let mut warnings = Vec::new();
    let mut lexical_ranks: HashMap<String, (usize, f32)> = HashMap::new();
    let mut semantic_ranks: HashMap<String, (usize, f32)> = HashMap::new();
    let mut graph_ranks: HashMap<String, (usize, f32)> = HashMap::new();
    let mut skipped_mismatches = 0usize;
    let mut vector_available = false;
    let mut active_model: Option<String> = None;

    // 1. Lexical search via SQLite FTS5 BM25.
    let fts_query = sanitize_fts5_query(&req.query);
    if !fts_query.is_empty()
        && matches!(req.mode, SearchMode::Hybrid | SearchMode::Keyword)
    {
        let mut stmt = conn.prepare(
            "SELECT f.memory_id, bm25(memory_fts) AS rank
             FROM memory_fts f
             JOIN memory_items m ON m.id = f.memory_id
             WHERE memory_fts MATCH ?1
               AND (?2 = 1 OR m.active = 1)
               AND (?3 IS NULL OR m.project_id = ?3)
             ORDER BY rank
             LIMIT ?4",
        )?;
        let rows = stmt.query_map(
            rusqlite::params![
                fts_query,
                if req.include_inactive { 1 } else { 0 },
                req.project_id,
                candidate_limit as i64
            ],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?)),
        );
        match rows {
            Ok(iter) => {
                for (i, item) in iter.enumerate() {
                    if let Ok((id, bm25_raw)) = item {
                        // SQLite bm25() returns more negative for better matches; convert to positive score.
                        let norm = (-bm25_raw).max(0.0) as f32;
                        lexical_ranks.insert(id, (i + 1, norm));
                    }
                }
            }
            Err(e) => {
                warnings.push(format!("FTS5 lexical query fallback triggered: {e}"));
            }
        }
    }

    // 2. Vector similarity search (when embedder is configured and not disabled).
    if matches!(req.mode, SearchMode::Hybrid | SearchMode::Vector) {
        if let Some(provider) = embedder {
            let info = provider.info();
            if info.provider != "lexical_only" {
                active_model = Some(info.model_id.clone());
                match provider.embed_batch_blocking(&[req.query.clone()], None, None) {
                    Ok(mut vecs) => {
                        if let Some(qvec) = vecs.pop() {
                            vector_available = true;
                            let (vhits, skipped) = vector_index.search(
                                conn,
                                &qvec,
                                &info.model_id,
                                req.project_id.as_deref(),
                                candidate_limit,
                            )?;
                            skipped_mismatches = skipped;
                            if skipped > 0 {
                                warnings.push(format!(
                                    "Skipped {skipped} stored vector(s) from incompatible embedding model/dimension."
                                ));
                            }
                            for (i, (id, sim)) in vhits.into_iter().enumerate() {
                                semantic_ranks.insert(id, (i + 1, sim));
                            }
                        }
                    }
                    Err(EmbeddingError::Disabled) => {}
                    Err(e) => {
                        warnings.push(format!(
                            "Vector search unavailable ({e}); continuing with lexical/graph results."
                        ));
                    }
                }
            } else if req.mode == SearchMode::Vector {
                warnings.push(
                    "Vector search requested, but embedding provider is in lexical-only offline mode."
                        .to_string(),
                );
            }
        } else if req.mode == SearchMode::Vector {
            warnings.push("No embedding provider configured; returning empty vector results.".to_string());
        }
    }

    // 3. Graph-assisted matches (match knowledge nodes & map back to source_path items).
    if matches!(req.mode, SearchMode::Hybrid | SearchMode::Graph) && !req.query.trim().is_empty() {
        let like_pat = format!("%{}%", req.query.trim().to_ascii_lowercase());
        let sql = if req.project_id.is_some() {
            "SELECT m.id
             FROM knowledge_nodes n
             JOIN memory_items m ON m.project_id = n.project_id AND m.source_path = n.path
             WHERE n.project_id = ?1
               AND m.active = 1
               AND (lower(n.name) LIKE ?2 OR lower(COALESCE(n.symbol, '')) LIKE ?2)
             LIMIT ?3"
        } else {
            "SELECT m.id
             FROM knowledge_nodes n
             JOIN memory_items m ON m.project_id = n.project_id AND m.source_path = n.path
             WHERE m.active = 1
               AND (lower(n.name) LIKE ?1 OR lower(COALESCE(n.symbol, '')) LIKE ?1)
             LIMIT ?2"
        };
        let mut stmt = conn.prepare(sql)?;
        let ids: Vec<String> = if let Some(pid) = &req.project_id {
            stmt.query_map(rusqlite::params![pid, like_pat, candidate_limit as i64], |r| r.get(0))?
                .filter_map(Result::ok)
                .collect()
        } else {
            stmt.query_map(rusqlite::params![like_pat, candidate_limit as i64], |r| r.get(0))?
                .filter_map(Result::ok)
                .collect()
        };
        for (i, id) in ids.into_iter().enumerate() {
            graph_ranks.entry(id).or_insert((i + 1, 1.0 / (1.0 + i as f32 * 0.1)));
        }
    }

    // Combine via Reciprocal Rank Fusion (RRF, k=60).
    let rrf_k = 60.0f32;
    let mut all_ids: Vec<String> = lexical_ranks
        .keys()
        .chain(semantic_ranks.keys())
        .chain(graph_ranks.keys())
        .cloned()
        .collect();
    all_ids.sort();
    all_ids.dedup();

    let items = load_items_by_ids(conn, &all_ids)?;
    let mut hits = Vec::new();
    let sw = req.semantic_weight.max(0.0);
    let lw = req.lexical_weight.max(0.0);
    let gw = if req.mode == SearchMode::Graph { 1.0 } else { 0.25 };

    for item in items {
        if !passes_filters(&item, req) {
            continue;
        }
        let lex = lexical_ranks.get(&item.id);
        let sem = semantic_ranks.get(&item.id);
        let gr = graph_ranks.get(&item.id);

        let score = sem.map(|(r, _)| sw / (rrf_k + *r as f32)).unwrap_or(0.0)
            + lex.map(|(r, _)| lw / (rrf_k + *r as f32)).unwrap_or(0.0)
            + gr.map(|(r, _)| gw / (rrf_k + *r as f32)).unwrap_or(0.0);

        let mut sources = Vec::new();
        if sem.is_some() {
            sources.push("vector");
        }
        if lex.is_some() {
            sources.push("fts5");
        }
        if gr.is_some() {
            sources.push("graph");
        }

        let citation = EvidenceCitation {
            memory_id: item.id.clone(),
            project_id: item.project_id.clone(),
            source_path: item.source_path.clone(),
            symbol_name: item.symbol_name.clone(),
            language: item.language.clone(),
            line_start: item.line_start,
            line_end: item.line_end,
            repo_revision: item.repo_revision.clone(),
            content_hash: item.content_hash.clone(),
            excerpt: build_excerpt(&item.content, 360),
        };
        hits.push(SearchHit {
            item,
            citation,
            score,
            semantic_score: sem.map(|(_, s)| *s),
            lexical_score: lex.map(|(_, s)| *s),
            graph_score: gr.map(|(_, s)| *s),
            match_source: sources.join("+"),
        });
    }

    hits.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    if let Some(rr) = reranker {
        rr.rerank(&req.query, &mut hits);
    }
    hits.truncate(limit);

    let mode_used = if req.mode == SearchMode::Hybrid && !vector_available {
        SearchMode::Keyword
    } else {
        req.mode
    };

    Ok(SearchResponse {
        query: req.query.clone(),
        mode_used,
        hits,
        vector_search_available: vector_available,
        active_embedding_model: active_model,
        skipped_dimension_mismatches: skipped_mismatches,
        warnings,
        elapsed_ms: start.elapsed().as_millis() as u64,
    })
}

fn passes_filters(item: &MemoryItemRecord, req: &SearchQuery) -> bool {
    if !req.include_inactive && !item.active {
        return false;
    }
    if let Some(ref pid) = req.project_id {
        if item.project_id.as_deref() != Some(pid.as_str()) {
            return false;
        }
    }
    if !req.categories.is_empty() && !req.categories.contains(&item.category) {
        return false;
    }
    if !req.scopes.is_empty() && !req.scopes.contains(&item.scope) {
        return false;
    }
    // Enforce agent-scoped private memory isolation.
    if item.scope == MemoryScope::Agent {
        match (&req.requesting_agent_id, &item.agent_id) {
            (Some(requester), Some(owner)) if requester == owner => {}
            _ => return false,
        }
    }
    if let Some(ref prefix) = req.path_prefix {
        let p = prefix.trim().replace('\\', "/").to_ascii_lowercase();
        if !p.is_empty() {
            let item_path = item
                .source_path
                .as_deref()
                .unwrap_or("")
                .replace('\\', "/")
                .to_ascii_lowercase();
            if !item_path.starts_with(&p) && !item_path.contains(&p) {
                return false;
            }
        }
    }
    if let Some(ref sym) = req.symbol_filter {
        let s = sym.trim().to_ascii_lowercase();
        if !s.is_empty() {
            let item_sym = item.symbol_name.as_deref().unwrap_or("").to_ascii_lowercase();
            if !item_sym.contains(&s) {
                return false;
            }
        }
    }
    if let Some(ref lang) = req.language_filter {
        let l = lang.trim().to_ascii_lowercase();
        if !l.is_empty()
            && !item
                .language
                .as_deref()
                .map(|x| x.eq_ignore_ascii_case(&l))
                .unwrap_or(false)
        {
            return false;
        }
    }
    if let Some(ref since) = req.since_iso {
        if item.updated_at.as_str() < since.as_str() {
            return false;
        }
    }
    if let Some(ref until) = req.until_iso {
        if item.updated_at.as_str() > until.as_str() {
            return false;
        }
    }
    true
}

pub fn load_items_by_ids(conn: &Connection, ids: &[String]) -> Result<Vec<MemoryItemRecord>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = vec!["?"; ids.len()].join(",");
    let sql = format!(
        "SELECT m.id, m.project_id, m.collection_id, m.category, m.scope, m.agent_id, m.agent_role,
                m.title, m.content, m.source_path, m.symbol_name, m.language, m.line_start,
                m.line_end, m.repo_revision, m.content_hash, m.chunk_type, m.metadata_json,
                m.trust, m.user_approved, m.active, m.created_at, m.updated_at, m.access_count,
                m.redacted, v.model_id, v.dimensions
         FROM memory_items m
         LEFT JOIN memory_vectors v ON v.memory_id = m.id
         WHERE m.id IN ({placeholders})"
    );
    let mut stmt = conn.prepare(&sql)?;
    let iter = stmt.query_map(params_from_iter(ids.iter()), map_memory_item_row)?;
    let mut out = Vec::new();
    for row in iter {
        out.push(row?);
    }
    Ok(out)
}

pub fn map_memory_item_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<MemoryItemRecord> {
    let cat_str: String = row.get(3)?;
    let scope_str: String = row.get(4)?;
    let meta_json: String = row.get(17)?;
    let trust_str: String = row.get(18)?;
    let embedding_model: Option<String> = row.get(25)?;
    let embedding_dims: Option<i64> = row.get(26)?;
    let metadata: BTreeMap<String, String> = serde_json::from_str(&meta_json).unwrap_or_default();

    Ok(MemoryItemRecord {
        id: row.get(0)?,
        project_id: row.get(1)?,
        collection_id: row.get(2)?,
        category: MemoryCategory::parse(&cat_str).unwrap_or(MemoryCategory::Project),
        scope: MemoryScope::parse(&scope_str).unwrap_or(MemoryScope::Project),
        agent_id: row.get(5)?,
        agent_role: row.get(6)?,
        title: row.get(7)?,
        content: row.get(8)?,
        source_path: row.get(9)?,
        symbol_name: row.get(10)?,
        language: row.get(11)?,
        line_start: row.get::<_, Option<i64>>(12)?.map(|v| v as usize),
        line_end: row.get::<_, Option<i64>>(13)?.map(|v| v as usize),
        repo_revision: row.get(14)?,
        content_hash: row.get(15)?,
        chunk_type: row.get(16)?,
        metadata,
        trust: TrustLevel::parse(&trust_str),
        user_approved: row.get::<_, i64>(19)? != 0,
        active: row.get::<_, i64>(20)? != 0,
        has_embedding: embedding_model.is_some(),
        embedding_model,
        embedding_dims: embedding_dims.map(|d| d as usize),
        created_at: row.get(21)?,
        updated_at: row.get(22)?,
        access_count: row.get::<_, i64>(23)? as u64,
        redacted: row.get::<_, i64>(24)? != 0,
    })
}

fn build_excerpt(content: &str, max_chars: usize) -> String {
    let trimmed = content.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let prefix: String = trimmed.chars().take(max_chars.saturating_sub(1)).collect();
    format!("{prefix}…")
}
