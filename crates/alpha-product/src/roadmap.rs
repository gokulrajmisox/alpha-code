use crate::types::{
    ProductRoadmap, QualityGateKind, QualityGateState, RoadmapItemStatus,
};
use alpha_plan::{PlanItem, PlanItemMeta, VersionedPlan};
use anyhow::{Result, bail};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileScopeConflict {
    pub file_path: String,
    pub item_a: String,
    pub item_b: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RoadmapValidation {
    pub valid: bool,
    pub missing_dependencies: Vec<(String, String)>,
    pub cycle_ids: Vec<String>,
    pub file_scope_conflicts: Vec<FileScopeConflict>,
}

/// Validate roadmap dependencies, detect cycles via DFS, and flag concurrent file_scope overlaps.
pub fn validate_roadmap(roadmap: &ProductRoadmap) -> RoadmapValidation {
    let by_id: HashMap<&str, &crate::types::RoadmapItem> = roadmap
        .items
        .iter()
        .map(|it| (it.id.as_str(), it))
        .collect();

    let mut missing = Vec::new();
    for item in &roadmap.items {
        for dep in &item.dependencies {
            if !by_id.contains_key(dep.as_str()) {
                missing.push((item.id.clone(), dep.clone()));
            }
        }
    }

    // Cycle detection (3-color DFS).
    let mut color: HashMap<&str, u8> = HashMap::new(); // 0=white, 1=gray, 2=black
    let mut cycle_ids: BTreeSet<String> = BTreeSet::new();

    fn dfs<'a>(
        id: &'a str,
        by_id: &HashMap<&'a str, &'a crate::types::RoadmapItem>,
        color: &mut HashMap<&'a str, u8>,
        cycle_ids: &mut BTreeSet<String>,
    ) {
        color.insert(id, 1);
        if let Some(item) = by_id.get(id) {
            for dep in &item.dependencies {
                if !by_id.contains_key(dep.as_str()) {
                    continue;
                }
                match color.get(dep.as_str()).copied().unwrap_or(0) {
                    1 => {
                        cycle_ids.insert(id.to_string());
                        cycle_ids.insert(dep.clone());
                    }
                    0 => dfs(dep.as_str(), by_id, color, cycle_ids),
                    _ => {}
                }
            }
        }
        color.insert(id, 2);
    }

    for item in &roadmap.items {
        if color.get(item.id.as_str()).copied().unwrap_or(0) == 0 {
            dfs(item.id.as_str(), &by_id, &mut color, &mut cycle_ids);
        }
    }

    // File scope conflict detection between items that are not ordered by dependency.
    let mut conflicts = Vec::new();
    for i in 0..roadmap.items.len() {
        for j in (i + 1)..roadmap.items.len() {
            let a = &roadmap.items[i];
            let b = &roadmap.items[j];
            if depends_on(a.id.as_str(), b.id.as_str(), &by_id)
                || depends_on(b.id.as_str(), a.id.as_str(), &by_id)
            {
                continue;
            }
            for fa in &a.file_scope {
                let norm_a = fa.replace('\\', "/");
                for fb in &b.file_scope {
                    let norm_b = fb.replace('\\', "/");
                    if !norm_a.is_empty() && norm_a == norm_b {
                        conflicts.push(FileScopeConflict {
                            file_path: norm_a.clone(),
                            item_a: a.id.clone(),
                            item_b: b.id.clone(),
                        });
                    }
                }
            }
        }
    }

    let valid = missing.is_empty() && cycle_ids.is_empty();
    RoadmapValidation {
        valid,
        missing_dependencies: missing,
        cycle_ids: cycle_ids.into_iter().collect(),
        file_scope_conflicts: conflicts,
    }
}

fn depends_on(
    source: &str,
    target: &str,
    by_id: &HashMap<&str, &crate::types::RoadmapItem>,
) -> bool {
    let mut visited = BTreeSet::new();
    let mut stack = vec![source];
    while let Some(cur) = stack.pop() {
        if !visited.insert(cur) {
            continue;
        }
        if let Some(item) = by_id.get(cur) {
            for dep in &item.dependencies {
                if dep == target {
                    return true;
                }
                stack.push(dep.as_str());
            }
        }
    }
    false
}

pub fn approve_roadmap_item(
    roadmap: &mut ProductRoadmap,
    item_id: &str,
    approved: bool,
    new_priority: Option<u8>,
) -> Result<()> {
    let item = roadmap
        .items
        .iter_mut()
        .find(|i| i.id == item_id)
        .ok_or_else(|| anyhow::anyhow!("Roadmap item not found: {item_id}"))?;
    item.approved = approved;
    if approved && item.status == RoadmapItemStatus::Proposed {
        item.status = RoadmapItemStatus::Approved;
    } else if !approved && item.status == RoadmapItemStatus::Approved {
        item.status = RoadmapItemStatus::Proposed;
    }
    if let Some(p) = new_priority {
        item.priority = p.clamp(1, 5);
    }
    roadmap.last_updated = Utc::now().to_rfc3339();
    Ok(())
}

/// Update one of the 10 mandatory quality gates. Enforces Definition of Done:
/// an item only moves to `Completed` when ALL required gates are Passed or N/A.
pub fn update_quality_gate(
    roadmap: &mut ProductRoadmap,
    item_id: &str,
    gate: QualityGateKind,
    state: QualityGateState,
    evidence: Option<String>,
) -> Result<()> {
    let item = roadmap
        .items
        .iter_mut()
        .find(|i| i.id == item_id)
        .ok_or_else(|| anyhow::anyhow!("Roadmap item not found: {item_id}"))?;
    if state == QualityGateState::Passed && evidence.as_deref().unwrap_or("").trim().is_empty() {
        bail!("Passing quality gate '{gate:?}' requires explicit evidence.");
    }
    let rec = item
        .quality_gates
        .iter_mut()
        .find(|g| g.kind == gate)
        .ok_or_else(|| anyhow::anyhow!("Quality gate {gate:?} missing on {item_id}"))?;
    rec.state = state;
    rec.evidence = evidence;
    rec.updated_at = Some(Utc::now().to_rfc3339());

    if state == QualityGateState::Failed {
        item.status = RoadmapItemStatus::Blocked;
    } else if item.required_gates_passed() {
        item.status = RoadmapItemStatus::Completed;
    } else if item.approved && matches!(item.status, RoadmapItemStatus::Approved | RoadmapItemStatus::Blocked) {
        item.status = RoadmapItemStatus::InProgress;
    }
    roadmap.last_updated = Utc::now().to_rfc3339();
    Ok(())
}

/// Convert approved roadmap items into an executable `alpha_plan::VersionedPlan` DAG.
pub fn roadmap_to_versioned_plan(roadmap: &ProductRoadmap) -> Result<VersionedPlan> {
    let validation = validate_roadmap(roadmap);
    if !validation.valid {
        bail!(
            "Cannot build execution DAG: missing_deps={:?}, cycles={:?}",
            validation.missing_dependencies,
            validation.cycle_ids
        );
    }

    let approved_ids: BTreeSet<&str> = roadmap
        .items
        .iter()
        .filter(|i| i.approved)
        .map(|i| i.id.as_str())
        .collect();

    let mut plan = VersionedPlan::new();
    let mut items = Vec::new();
    let mut meta_map: BTreeMap<String, PlanItemMeta> = BTreeMap::new();

    for it in roadmap.items.iter().filter(|i| i.approved) {
        let priority = match it.priority {
            1 => "high",
            2 | 3 => "normal",
            _ => "low",
        };
        let status = match it.status {
            RoadmapItemStatus::Completed => "completed",
            RoadmapItemStatus::InProgress => "running",
            RoadmapItemStatus::Blocked => "blocked",
            _ => "queued",
        };
        let blocked_by: Vec<String> = it
            .dependencies
            .iter()
            .filter(|d| approved_ids.contains(d.as_str()))
            .cloned()
            .collect();
        items.push(PlanItem {
            id: it.id.clone(),
            content: format!("[{}] {} — {}", it.owner_role, it.title, it.objective),
            status: status.to_string(),
            priority: priority.to_string(),
            subsystem: Some(format!("{:?}", it.track).to_ascii_lowercase()),
            file_scope: it.file_scope.clone(),
            blocked_by,
            assigned_to: Some(it.owner_role.clone()),
        });
        let mut meta = PlanItemMeta::default();
        meta.required_capabilities = vec![it.owner_role.clone()];
        meta_map.insert(it.id.clone(), meta);
    }

    plan.replace_items(items);
    for (k, v) in meta_map {
        plan.item_metadata.insert(k, v);
    }
    plan.version = 1;
    Ok(plan)
}
