//! Server-side collaborative coding coordinator wrapping
//! [`CollaborationCoordinator`] with async Git diff inspection and
//! non-mutating merge validation (`git merge-tree`).

use alpha_swarm_core::{
    CollaborationCoordinator, DiffInspectionSummary, FileIntentRecord, FileLease,
    LeaseAcquisitionResult, MergeValidationStatus, SymbolConflict, WorkspacePlacementAdvice,
    WorktreeIntegrationRecord, inspect_unified_diff,
};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Clone, Default)]
pub(crate) struct ServerCollabEngine {
    coordinators: Arc<RwLock<HashMap<String, CollaborationCoordinator>>>,
}

impl ServerCollabEngine {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) async fn declare_intent(
        &self,
        swarm_id: &str,
        record: FileIntentRecord,
    ) -> Vec<SymbolConflict> {
        let now_ms = super::swarm::now_unix_ms();
        let mut map = self.coordinators.write().await;
        map.entry(swarm_id.to_string())
            .or_default()
            .declare_intent(record, now_ms)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn acquire_lease(
        &self,
        swarm_id: &str,
        session_id: &str,
        path: &str,
        exclusive: bool,
        line_range: Option<(u64, u64)>,
        symbols: Vec<String>,
        ttl_ms: u64,
    ) -> LeaseAcquisitionResult {
        let now_ms = super::swarm::now_unix_ms();
        let mut map = self.coordinators.write().await;
        map.entry(swarm_id.to_string())
            .or_default()
            .acquire_lease(session_id, path, exclusive, line_range, symbols, ttl_ms, now_ms)
    }

    pub(crate) async fn release_all_for_session(&self, swarm_id: &str, session_id: &str) -> usize {
        let mut map = self.coordinators.write().await;
        map.get_mut(swarm_id)
            .map(|c| c.release_all_for_session(session_id))
            .unwrap_or(0)
    }

    pub(crate) async fn advise_workspace_placement(
        &self,
        swarm_id: &str,
        session_id: &str,
        file_scope: &[String],
        high_risk_refactor: bool,
    ) -> WorkspacePlacementAdvice {
        let now_ms = super::swarm::now_unix_ms();
        let mut map = self.coordinators.write().await;
        map.entry(swarm_id.to_string())
            .or_default()
            .advise_workspace_placement(session_id, file_scope, high_risk_refactor, now_ms)
    }

    pub(crate) async fn register_worktree(&self, swarm_id: &str, record: WorktreeIntegrationRecord) {
        let mut map = self.coordinators.write().await;
        map.entry(swarm_id.to_string())
            .or_default()
            .register_worktree(record);
    }

    pub(crate) async fn active_leases(&self, swarm_id: &str) -> Vec<FileLease> {
        let now_ms = super::swarm::now_unix_ms();
        let mut map = self.coordinators.write().await;
        map.get_mut(swarm_id)
            .map(|c| c.active_leases(now_ms))
            .unwrap_or_default()
    }
}

/// Inspect uncommitted changes in `working_dir` without modifying the repo.
pub(crate) async fn inspect_repo_diff(working_dir: &Path) -> anyhow::Result<DiffInspectionSummary> {
    let mut cmd = crate::env::tokio_command("git");
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let output = cmd
        .current_dir(working_dir)
        .args(["diff", "HEAD"])
        .output()
        .await?;
    let diff = String::from_utf8_lossy(&output.stdout);
    Ok(inspect_unified_diff(&diff))
}

/// Dry-run merge validation using `git merge-tree --write-tree` (non-mutating).
pub(crate) async fn validate_branch_merge(
    repo_dir: &Path,
    base_branch: &str,
    head_branch: &str,
) -> MergeValidationStatus {
    let mut cmd = crate::env::tokio_command("git");
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let output = match cmd
        .current_dir(repo_dir)
        .args(["merge-tree", "--write-tree", base_branch, head_branch])
        .output()
        .await
    {
        Ok(out) => out,
        Err(err) => return MergeValidationStatus::Conflicts(vec![err.to_string()]),
    };

    if output.status.success() {
        MergeValidationStatus::Clean
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let lines: Vec<String> = stdout
            .lines()
            .chain(stderr.lines())
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(str::to_string)
            .collect();
        MergeValidationStatus::Conflicts(lines)
    }
}
