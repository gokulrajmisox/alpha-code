use crate::embeddings::EmbeddingProvider;
use crate::store::AlphaMemoryEngine;
use crate::types::{EvidenceCitation, MemoryCategory, SearchMode, SearchQuery};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ContextAssemblyRequest {
    pub project_id: Option<String>,
    pub task_description: String,
    pub requesting_agent_id: Option<String>,
    pub token_budget: usize,
    #[serde(default)]
    pub include_failures: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ContextSection {
    pub heading: String,
    pub items: Vec<EvidenceCitation>,
    pub content: String,
    pub estimated_tokens: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AssembledContext {
    pub project_id: Option<String>,
    pub task_description: String,
    pub token_budget: usize,
    pub estimated_tokens_used: usize,
    pub deduplicated_count: usize,
    pub sections: Vec<ContextSection>,
    pub citations: Vec<EvidenceCitation>,
    pub warnings: Vec<String>,
}

fn estimate_tokens(text: &str) -> usize {
    (text.len() + 3) / 4
}

pub fn assemble_agent_context(
    engine: &AlphaMemoryEngine,
    req: &ContextAssemblyRequest,
    embedder: Option<&dyn EmbeddingProvider>,
) -> Result<AssembledContext> {
    let budget = req.token_budget.clamp(256, 64_000);
    let mut used_tokens = 0usize;
    let mut seen_hashes: HashSet<String> = HashSet::new();
    let mut deduped = 0usize;
    let mut sections = Vec::new();
    let mut citations = Vec::new();
    let mut warnings = Vec::new();

    let buckets: Vec<(&str, Vec<MemoryCategory>, usize)> = vec![
        ("Project Architecture & Code", vec![MemoryCategory::Project], 6),
        ("Durable Decisions & Conventions", vec![MemoryCategory::Semantic], 4),
        (
            if req.include_failures {
                "Episodic History & Failure Patterns"
            } else {
                "Similar Completed Tasks"
            },
            vec![MemoryCategory::Episodic],
            4,
        ),
        ("Approved Preferences", vec![MemoryCategory::Preference], 2),
        ("Agent Scoped Notes", vec![MemoryCategory::Agent], 2),
    ];

    for (heading, cats, limit) in buckets {
        if used_tokens >= budget {
            break;
        }
        let resp = engine.search_with_provider(
            &SearchQuery {
                query: req.task_description.clone(),
                mode: SearchMode::Hybrid,
                project_id: req.project_id.clone(),
                categories: cats,
                scopes: Vec::new(),
                requesting_agent_id: req.requesting_agent_id.clone(),
                limit,
                ..Default::default()
            },
            embedder,
            None,
        )?;
        warnings.extend(resp.warnings);

        let mut sec_text = String::new();
        let mut sec_cites = Vec::new();
        let mut sec_tokens = 0usize;

        for hit in resp.hits {
            if !seen_hashes.insert(hit.item.content_hash.clone()) {
                deduped += 1;
                continue;
            }
            let loc = match (&hit.item.source_path, hit.item.line_start, hit.item.line_end) {
                (Some(p), Some(ls), Some(le)) => format!("{p}:{ls}-{le}"),
                (Some(p), _, _) => p.clone(),
                _ => hit.item.title.clone(),
            };
            let block = format!("### {loc}\n{}\n\n", hit.citation.excerpt.trim());
            let tok = estimate_tokens(&block);
            if used_tokens + sec_tokens + tok > budget {
                continue;
            }
            sec_text.push_str(&block);
            sec_tokens += tok;
            citations.push(hit.citation.clone());
            sec_cites.push(hit.citation);
        }

        if !sec_cites.is_empty() {
            used_tokens += sec_tokens;
            sections.push(ContextSection {
                heading: heading.to_string(),
                items: sec_cites,
                content: sec_text.trim().to_string(),
                estimated_tokens: sec_tokens,
            });
        }
    }

    warnings.sort();
    warnings.dedup();

    Ok(AssembledContext {
        project_id: req.project_id.clone(),
        task_description: req.task_description.clone(),
        token_budget: budget,
        estimated_tokens_used: used_tokens,
        deduplicated_count: deduped,
        sections,
        citations,
        warnings,
    })
}
