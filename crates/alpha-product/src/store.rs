use crate::discovery::discover_project;
use crate::docs_gen::{DocKind, generate_documentation_draft};
use crate::health::calculate_product_health;
use crate::intelligence::{build_architecture_report, build_default_roadmap, build_product_definition};
use crate::release::evaluate_release_readiness;
use crate::roadmap::{approve_roadmap_item, roadmap_to_versioned_plan, update_quality_gate};
use crate::types::*;
use alpha_memory::{
    AlphaMemoryEngine, AssembledContext, ContextAssemblyRequest, EmbeddingProvider, IngestOptions,
    IngestReport, MemoryCategory, MemoryItemInput, MemoryScope, SearchMode, SearchQuery,
    TrustLevel, assemble_agent_context, ingest_repository,
};
use alpha_plan::VersionedPlan;
use alpha_swarm_core::RetryPolicy;
use anyhow::{Context, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub struct ProductLifecycleEngine {
    base_dir: PathBuf,
}

impl ProductLifecycleEngine {
    pub fn new(alpha_home: &Path) -> Self {
        Self {
            base_dir: alpha_home.join("product"),
        }
    }

    pub fn workspace_path(&self, project_id: &str) -> PathBuf {
        let safe: String = project_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        self.base_dir.join(format!("{}.json", if safe.is_empty() { "default" } else { &safe }))
    }

    pub fn load(&self, project_id: &str) -> Result<Option<ProductWorkspaceState>> {
        let path = self.workspace_path(project_id);
        if !path.is_file() {
            return Ok(None);
        }
        let raw = fs::read_to_string(&path)?;
        let stripped = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
        let state: ProductWorkspaceState = serde_json::from_str(stripped)
            .with_context(|| format!("invalid product workspace JSON: {}", path.display()))?;
        Ok(Some(state))
    }

    pub fn list(&self) -> Result<Vec<ProductWorkspaceState>> {
        if !self.base_dir.is_dir() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for entry in fs::read_dir(&self.base_dir)?.filter_map(Result::ok) {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            if let Ok(raw) = fs::read_to_string(&p) {
                let s = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
                if let Ok(st) = serde_json::from_str::<ProductWorkspaceState>(s) {
                    out.push(st);
                }
            }
        }
        out.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        Ok(out)
    }

    pub fn save(&self, state: &ProductWorkspaceState) -> Result<()> {
        fs::create_dir_all(&self.base_dir)?;
        let target = self.workspace_path(&state.project_id);
        let tmp = self.base_dir.join(format!(
            ".{}.{}.{}.tmp",
            state.project_id,
            std::process::id(),
            Uuid::new_v4().simple()
        ));
        let json = serde_json::to_vec_pretty(state)?;
        if let Err(e) = fs::write(&tmp, &json) {
            let _ = fs::remove_file(&tmp);
            return Err(e.into());
        }
        if let Err(e) = fs::rename(&tmp, &target) {
            let _ = fs::remove_file(&tmp);
            return Err(e.into());
        }
        Ok(())
    }

    pub fn analyze_repository(
        &self,
        project_id: &str,
        root: &Path,
        intake_mode: IntakeMode,
        idea_summary: Option<String>,
    ) -> Result<ProductWorkspaceState> {
        let discovery = discover_project(project_id, root, intake_mode)?;
        let definition = build_product_definition(&discovery, idea_summary.as_deref());
        let architecture = build_architecture_report(&discovery);
        let roadmap = self
            .load(project_id)?
            .map(|existing| existing.roadmap)
            .unwrap_or_else(|| build_default_roadmap(&discovery));
        let release = evaluate_release_readiness(&discovery, &roadmap, &[], false);
        let health = calculate_product_health(&discovery, &roadmap, &release);
        let state = ProductWorkspaceState {
            project_id: project_id.to_string(),
            intake_mode,
            idea_summary,
            discovery,
            definition,
            architecture,
            roadmap,
            release,
            health,
            generated_docs: BTreeMap::new(),
            updated_at: Utc::now().to_rfc3339(),
        };
        self.save(&state)?;
        Ok(state)
    }

    pub fn approve_item(
        &self,
        project_id: &str,
        item_id: &str,
        approved: bool,
        priority: Option<u8>,
    ) -> Result<ProductWorkspaceState> {
        let mut state = self
            .load(project_id)?
            .ok_or_else(|| anyhow::anyhow!("Product workspace not found: {project_id}"))?;
        approve_roadmap_item(&mut state.roadmap, item_id, approved, priority)?;
        state.release = evaluate_release_readiness(&state.discovery, &state.roadmap, &[], false);
        state.health = calculate_product_health(&state.discovery, &state.roadmap, &state.release);
        state.updated_at = Utc::now().to_rfc3339();
        self.save(&state)?;
        Ok(state)
    }

    pub fn set_quality_gate(
        &self,
        project_id: &str,
        item_id: &str,
        gate: QualityGateKind,
        gate_state: QualityGateState,
        evidence: Option<String>,
    ) -> Result<ProductWorkspaceState> {
        let mut state = self
            .load(project_id)?
            .ok_or_else(|| anyhow::anyhow!("Product workspace not found: {project_id}"))?;
        update_quality_gate(&mut state.roadmap, item_id, gate, gate_state, evidence)?;
        state.release = evaluate_release_readiness(&state.discovery, &state.roadmap, &[], false);
        state.health = calculate_product_health(&state.discovery, &state.roadmap, &state.release);
        state.updated_at = Utc::now().to_rfc3339();
        self.save(&state)?;
        Ok(state)
    }

    pub fn generate_doc(&self, project_id: &str, kind: DocKind) -> Result<(ProductWorkspaceState, String)> {
        let mut state = self
            .load(project_id)?
            .ok_or_else(|| anyhow::anyhow!("Product workspace not found: {project_id}"))?;
        let doc = generate_documentation_draft(&state, kind);
        state.generated_docs.insert(doc.filename.clone(), doc.content.clone());
        state.updated_at = Utc::now().to_rfc3339();
        self.save(&state)?;
        Ok((state, doc.content))
    }

    pub fn export_plan(&self, project_id: &str) -> Result<VersionedPlan> {
        let state = self
            .load(project_id)?
            .ok_or_else(|| anyhow::anyhow!("Product workspace not found: {project_id}"))?;
        roadmap_to_versioned_plan(&state.roadmap)
    }
}

// =========================================================================
// PART 5: ALPHA CORE CROSS-SUBSYSTEM INTEGRATION WORKFLOWS (Scenarios A–D)
// =========================================================================

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScenarioAResult {
    pub project_id: String,
    pub ingest_report: IngestReport,
    pub product_state: ProductWorkspaceState,
    pub initial_context: AssembledContext,
    pub plan_item_count: usize,
}

/// Scenario A: Import repo -> Discovery -> ALPHA MEMORY indexing -> Architecture/Product intelligence -> Context assembly -> Plan.
pub fn run_scenario_a_repo_understanding(
    memory: &AlphaMemoryEngine,
    product: &ProductLifecycleEngine,
    root: &Path,
    intake_mode: IntakeMode,
    embedder: Option<&dyn EmbeddingProvider>,
) -> Result<ScenarioAResult> {
    let ingest_report = ingest_repository(
        memory,
        root,
        &IngestOptions::default(),
        embedder,
        None,
        |_| {},
    )?;
    let product_state = product.analyze_repository(
        &ingest_report.project_id,
        root,
        intake_mode,
        None,
    )?;
    // Persist architecture overview into semantic memory.
    let _ = memory.store_item(MemoryItemInput {
        project_id: Some(ingest_report.project_id.clone()),
        collection_id: None,
        category: MemoryCategory::Semantic,
        scope: MemoryScope::Project,
        agent_id: Some("architect".to_string()),
        agent_role: Some("architect".to_string()),
        title: format!("Architecture overview: {}", product_state.discovery.project_name),
        content: product_state.architecture.system_overview.statement.clone(),
        source_path: product_state.discovery.manifests.first().cloned(),
        symbol_name: None,
        language: None,
        line_start: None,
        line_end: None,
        repo_revision: product_state.discovery.repo_revision.clone(),
        chunk_type: Some("architecture_summary".to_string()),
        metadata: BTreeMap::new(),
        trust: TrustLevel::High,
        user_approved: false,
    });
    let initial_context = assemble_agent_context(
        memory,
        &ContextAssemblyRequest {
            project_id: Some(ingest_report.project_id.clone()),
            task_description: format!(
                "{} architecture entry points core workflows",
                product_state.discovery.project_name
            ),
            requesting_agent_id: Some("architect".to_string()),
            token_budget: 2_048,
            include_failures: true,
        },
        embedder,
    )?;
    let plan_item_count = product_state.roadmap.items.len();
    Ok(ScenarioAResult {
        project_id: ingest_report.project_id.clone(),
        ingest_report,
        product_state,
        initial_context,
        plan_item_count,
    })
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScenarioBTaskPackage {
    pub project_id: String,
    pub task_id: String,
    pub owner_role: String,
    pub architect_context: AssembledContext,
    pub developer_context: AssembledContext,
}

/// Scenario B: Prepare targeted memory context for an approved roadmap item & link it in the knowledge graph.
pub fn run_scenario_b_prepare_task_execution(
    memory: &AlphaMemoryEngine,
    product: &ProductLifecycleEngine,
    project_id: &str,
    item_id: &str,
    embedder: Option<&dyn EmbeddingProvider>,
) -> Result<ScenarioBTaskPackage> {
    let state = product
        .load(project_id)?
        .ok_or_else(|| anyhow::anyhow!("Product workspace not found: {project_id}"))?;
    let item = state
        .roadmap
        .items
        .iter()
        .find(|i| i.id == item_id)
        .ok_or_else(|| anyhow::anyhow!("Roadmap item not found: {item_id}"))?;
    if !item.approved {
        anyhow::bail!("Roadmap item '{item_id}' must be approved before execution.");
    }
    let query = format!("{} {}", item.title, item.objective);
    let architect_context = assemble_agent_context(
        memory,
        &ContextAssemblyRequest {
            project_id: Some(project_id.to_string()),
            task_description: query.clone(),
            requesting_agent_id: Some("architect".to_string()),
            token_budget: 2_048,
            include_failures: true,
        },
        embedder,
    )?;
    let developer_context = assemble_agent_context(
        memory,
        &ContextAssemblyRequest {
            project_id: Some(project_id.to_string()),
            task_description: format!("{query} {}", item.file_scope.join(" ")),
            requesting_agent_id: Some("developer".to_string()),
            token_budget: 3_072,
            include_failures: true,
        },
        embedder,
    )?;

    // Record real ownership/file-modification edges in the project knowledge graph.
    let _ = memory.link_graph_relation(
        project_id,
        "agent",
        &item.owner_role,
        "owns_task",
        "task",
        &item.id,
        None,
    );
    for fp in &item.file_scope {
        let _ = memory.link_graph_relation(
            project_id,
            "task",
            &item.id,
            "modifies_file",
            "module",
            fp,
            Some(fp),
        );
    }

    Ok(ScenarioBTaskPackage {
        project_id: project_id.to_string(),
        task_id: item.id.clone(),
        owner_role: item.owner_role.clone(),
        architect_context,
        developer_context,
    })
}

/// Scenario C: Attach real ALPHA VISION verification outcome to a product task and persist episodic history.
pub fn record_scenario_c_vision_verification(
    memory: &AlphaMemoryEngine,
    product: &ProductLifecycleEngine,
    project_id: &str,
    item_id: &str,
    verification: AttachedVisionVerification,
) -> Result<ProductWorkspaceState> {
    let mut state = product
        .load(project_id)?
        .ok_or_else(|| anyhow::anyhow!("Product workspace not found: {project_id}"))?;
    let item = state
        .roadmap
        .items
        .iter_mut()
        .find(|i| i.id == item_id)
        .ok_or_else(|| anyhow::anyhow!("Roadmap item not found: {item_id}"))?;
    let summary = verification.summary.clone();
    let passed = verification.passed;
    item.vision_verification = Some(verification);
    state.updated_at = Utc::now().to_rfc3339();
    product.save(&state)?;

    let updated = product.set_quality_gate(
        project_id,
        item_id,
        QualityGateKind::UxVerification,
        if passed {
            QualityGateState::Passed
        } else {
            QualityGateState::Failed
        },
        Some(summary.clone()),
    )?;

    let _ = memory.store_item(MemoryItemInput {
        project_id: Some(project_id.to_string()),
        collection_id: None,
        category: MemoryCategory::Episodic,
        scope: MemoryScope::Project,
        agent_id: Some("vision".to_string()),
        agent_role: Some("vision_operator".to_string()),
        title: format!("Vision verification for {item_id}: {}", if passed { "PASS" } else { "FAIL" }),
        content: summary,
        source_path: None,
        symbol_name: None,
        language: None,
        line_start: None,
        line_end: None,
        repo_revision: updated.discovery.repo_revision.clone(),
        chunk_type: Some("vision_verification".to_string()),
        metadata: BTreeMap::from([("task_id".to_string(), item_id.to_string())]),
        trust: TrustLevel::High,
        user_approved: false,
    });

    Ok(updated)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RecoveryPlan {
    pub task_id: String,
    pub retry_attempt: u32,
    pub safe_to_retry: bool,
    pub recommended_action: String,
    pub backoff_ms: u64,
    pub similar_failures_found: usize,
    pub recovery_context: AssembledContext,
}

/// Scenario D: Context-aware failure recovery combining ALPHA MEMORY episodic failure recall
/// with `alpha_swarm_core::RetryPolicy`.
pub fn run_scenario_d_failure_recovery(
    memory: &AlphaMemoryEngine,
    project_id: &str,
    task_id: &str,
    error_message: &str,
    attempt: u32,
    policy: &RetryPolicy,
    embedder: Option<&dyn EmbeddingProvider>,
) -> Result<RecoveryPlan> {
    // Store the failure pattern in episodic memory first (if privacy allows).
    let _ = memory.store_item(MemoryItemInput {
        project_id: Some(project_id.to_string()),
        collection_id: None,
        category: MemoryCategory::Episodic,
        scope: MemoryScope::Project,
        agent_id: Some("orchestrator".to_string()),
        agent_role: Some("orchestrator".to_string()),
        title: format!("Task failure: {task_id} (attempt {attempt})"),
        content: error_message.to_string(),
        source_path: None,
        symbol_name: None,
        language: None,
        line_start: None,
        line_end: None,
        repo_revision: None,
        chunk_type: Some("failure_event".to_string()),
        metadata: BTreeMap::from([("task_id".to_string(), task_id.to_string())]),
        trust: TrustLevel::High,
        user_approved: false,
    });

    let hist = memory.search(&SearchQuery {
        query: error_message.to_string(),
        mode: SearchMode::Keyword,
        project_id: Some(project_id.to_string()),
        categories: vec![MemoryCategory::Episodic],
        limit: 5,
        ..Default::default()
    })?;
    let recovery_context = assemble_agent_context(
        memory,
        &ContextAssemblyRequest {
            project_id: Some(project_id.to_string()),
            task_description: error_message.to_string(),
            requesting_agent_id: Some("architect".to_string()),
            token_budget: 2_048,
            include_failures: true,
        },
        embedder,
    )?;

    let (safe_to_retry, backoff_ms, rec_name) = if attempt < policy.max_attempts {
        let delay_ms = policy.compute_backoff_delay_ms(attempt + 1, attempt as u64);
        (true, delay_ms, "schedule_retry".to_string())
    } else {
        (false, 0, "moved_to_dead_letter".to_string())
    };

    Ok(RecoveryPlan {
        task_id: task_id.to_string(),
        retry_attempt: attempt,
        safe_to_retry,
        recommended_action: rec_name,
        backoff_ms,
        similar_failures_found: hist.hits.len(),
        recovery_context,
    })
}
