use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileAccessIntentMode {
    Read,
    Write,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileIntentRecord {
    pub session_id: String,
    pub path: String,
    pub mode: FileAccessIntentMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_range: Option<(u64, u64)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub symbols: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent: Option<String>,
    pub declared_at_unix_ms: u64,
    pub expires_at_unix_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileLease {
    pub lease_id: String,
    pub path: String,
    pub owner_session_id: String,
    pub exclusive: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_range: Option<(u64, u64)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub symbols: Vec<String>,
    pub acquired_at_unix_ms: u64,
    pub expires_at_unix_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LeaseAcquisitionResult {
    Granted(FileLease),
    Denied {
        conflicting_leases: Vec<FileLease>,
        recommended_action: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolSpan {
    pub name: String,
    pub kind: String,
    pub line: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictSeverity {
    Info,
    Warning,
    Blocking,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SymbolConflict {
    pub path: String,
    pub symbol_name: String,
    pub holder_session_id: String,
    pub contender_session_id: String,
    pub severity: ConflictSeverity,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeValidationStatus {
    Pending,
    Clean,
    Conflicts(Vec<String>),
    Integrated,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeIntegrationRecord {
    pub worktree_path: String,
    pub branch: String,
    pub manager_session_id: String,
    pub member_session_ids: Vec<String>,
    pub base_commit: String,
    pub merge_status: MergeValidationStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkspacePlacementAdvice {
    UseSharedWorkspace {
        reason: String,
    },
    UseIsolatedWorktree {
        reason: String,
        conflicting_sessions: Vec<String>,
        conflicting_paths: Vec<String>,
    },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffInspectionSummary {
    pub files_changed: usize,
    pub lines_added: u64,
    pub lines_removed: u64,
    pub touched_paths: Vec<String>,
    pub conflict_markers_found: bool,
    pub risk_flags: Vec<String>,
}

/// Fast, zero-dependency symbol scanner for Rust, TS/JS, Python, and Go files.
pub fn extract_symbols_in_range(
    path: &str,
    source: &str,
    line_range: Option<(u64, u64)>,
) -> Vec<SymbolSpan> {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let mut symbols = Vec::new();
    for (idx, raw_line) in source.lines().enumerate() {
        let line_no = (idx + 1) as u64;
        if let Some((start, end)) = line_range
            && (line_no < start || line_no > end)
        {
            continue;
        }
        let trimmed = raw_line.trim_start();
        let parsed = match ext.as_str() {
            "rs" => extract_rust_symbol(trimmed),
            "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs" => extract_ts_symbol(trimmed),
            "py" => extract_py_symbol(trimmed),
            "go" => extract_go_symbol(trimmed),
            _ => None,
        };
        if let Some((kind, name)) = parsed {
            symbols.push(SymbolSpan {
                name,
                kind: kind.to_string(),
                line: line_no,
            });
        }
    }
    symbols
}

fn take_ident(rest: &str) -> Option<String> {
    let ident: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    (!ident.is_empty()).then_some(ident)
}

fn extract_rust_symbol(line: &str) -> Option<(&'static str, String)> {
    let mut s = line;
    for prefix in [
        "pub(crate) ",
        "pub(super) ",
        "pub ",
        "async ",
        "unsafe ",
        "const ",
    ] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim_start();
        }
    }
    for (kw, kind) in [
        ("fn ", "fn"),
        ("struct ", "struct"),
        ("enum ", "enum"),
        ("trait ", "trait"),
        ("mod ", "mod"),
        ("impl ", "impl"),
    ] {
        if let Some(rest) = s.strip_prefix(kw) {
            return take_ident(rest.trim_start()).map(|name| (kind, name));
        }
    }
    None
}

fn extract_ts_symbol(line: &str) -> Option<(&'static str, String)> {
    let mut s = line;
    for prefix in ["export ", "default ", "async "] {
        if let Some(rest) = s.strip_prefix(prefix) {
            s = rest.trim_start();
        }
    }
    for (kw, kind) in [
        ("function ", "function"),
        ("class ", "class"),
        ("interface ", "interface"),
        ("type ", "type"),
        ("const ", "const"),
    ] {
        if let Some(rest) = s.strip_prefix(kw) {
            return take_ident(rest.trim_start()).map(|name| (kind, name));
        }
    }
    None
}

fn extract_py_symbol(line: &str) -> Option<(&'static str, String)> {
    let s = line.strip_prefix("async ").unwrap_or(line).trim_start();
    if let Some(rest) = s.strip_prefix("def ") {
        return take_ident(rest.trim_start()).map(|name| ("def", name));
    }
    if let Some(rest) = s.strip_prefix("class ") {
        return take_ident(rest.trim_start()).map(|name| ("class", name));
    }
    None
}

fn extract_go_symbol(line: &str) -> Option<(&'static str, String)> {
    if let Some(rest) = line.strip_prefix("func ") {
        let rest = rest.trim_start();
        let after_recv = if rest.starts_with('(') {
            rest.split_once(')').map(|(_, tail)| tail.trim_start())?
        } else {
            rest
        };
        return take_ident(after_recv).map(|name| ("func", name));
    }
    if let Some(rest) = line.strip_prefix("type ") {
        return take_ident(rest.trim_start()).map(|name| ("type", name));
    }
    None
}

pub fn inspect_unified_diff(diff_text: &str) -> DiffInspectionSummary {
    let mut summary = DiffInspectionSummary::default();
    let mut paths = HashSet::new();
    let mut flags = HashSet::new();

    for line in diff_text.lines() {
        if let Some(path) = line.strip_prefix("+++ b/") {
            let p = path.trim().to_string();
            if paths.insert(p.clone()) {
                summary.touched_paths.push(p.clone());
            }
            if p == ".env"
                || p.ends_with("/.env")
                || p.contains(".git/")
                || p.ends_with(".pem")
                || p.ends_with(".key")
                || p.contains("credentials/")
            {
                flags.insert(format!("sensitive_path:{p}"));
            }
        } else if line.starts_with('+') && !line.starts_with("+++") {
            summary.lines_added += 1;
            let body = &line[1..];
            if body.starts_with("<<<<<<<")
                || body.starts_with("=======")
                || body.starts_with(">>>>>>>")
            {
                summary.conflict_markers_found = true;
                flags.insert("conflict_markers".to_string());
            }
        } else if line.starts_with('-') && !line.starts_with("---") {
            summary.lines_removed += 1;
        }
    }

    summary.files_changed = summary.touched_paths.len();
    summary.risk_flags = flags.into_iter().collect();
    summary.risk_flags.sort();
    summary
}

fn ranges_overlap(a: Option<(u64, u64)>, b: Option<(u64, u64)>) -> bool {
    match (a, b) {
        (Some((a1, a2)), Some((b1, b2))) => a1 <= b2 && b1 <= a2,
        _ => true,
    }
}

fn symbols_overlap(a: &[String], b: &[String]) -> Vec<String> {
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    a.iter()
        .filter(|sym| b.iter().any(|other| other == *sym))
        .cloned()
        .collect()
}

fn leases_conflict(existing: &FileLease, exclusive: bool, line_range: Option<(u64, u64)>, symbols: &[String]) -> bool {
    if !existing.exclusive && !exclusive {
        return false;
    }
    if !symbols.is_empty() && !existing.symbols.is_empty() {
        return !symbols_overlap(&existing.symbols, symbols).is_empty();
    }
    ranges_overlap(existing.line_range, line_range)
}

#[derive(Clone, Debug, Default)]
pub struct CollaborationCoordinator {
    intents: Vec<FileIntentRecord>,
    leases: HashMap<String, FileLease>,
    worktrees: HashMap<String, WorktreeIntegrationRecord>,
    next_lease_seq: u64,
}

impl CollaborationCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    fn purge_expired(&mut self, now_ms: u64) {
        self.intents.retain(|i| i.expires_at_unix_ms > now_ms);
        self.leases.retain(|_, l| l.expires_at_unix_ms > now_ms);
    }

    pub fn declare_intent(&mut self, record: FileIntentRecord, now_ms: u64) -> Vec<SymbolConflict> {
        self.purge_expired(now_ms);
        let mut conflicts = Vec::new();

        for existing in &self.intents {
            if existing.session_id == record.session_id || existing.path != record.path {
                continue;
            }
            if existing.mode == FileAccessIntentMode::Read && record.mode == FileAccessIntentMode::Read {
                continue;
            }
            let overlapping_syms = symbols_overlap(&existing.symbols, &record.symbols);
            if !overlapping_syms.is_empty() {
                for sym in overlapping_syms {
                    conflicts.push(SymbolConflict {
                        path: record.path.clone(),
                        symbol_name: sym,
                        holder_session_id: existing.session_id.clone(),
                        contender_session_id: record.session_id.clone(),
                        severity: if existing.mode == FileAccessIntentMode::Write
                            && record.mode == FileAccessIntentMode::Write
                        {
                            ConflictSeverity::Blocking
                        } else {
                            ConflictSeverity::Warning
                        },
                    });
                }
            } else if ranges_overlap(existing.line_range, record.line_range) {
                conflicts.push(SymbolConflict {
                    path: record.path.clone(),
                    symbol_name: "<file-range>".to_string(),
                    holder_session_id: existing.session_id.clone(),
                    contender_session_id: record.session_id.clone(),
                    severity: ConflictSeverity::Warning,
                });
            }
        }

        self.intents.retain(|i| {
            !(i.session_id == record.session_id && i.path == record.path && i.mode == record.mode)
        });
        self.intents.push(record);
        conflicts
    }

    pub fn acquire_lease(
        &mut self,
        session_id: &str,
        path: &str,
        exclusive: bool,
        line_range: Option<(u64, u64)>,
        symbols: Vec<String>,
        ttl_ms: u64,
        now_ms: u64,
    ) -> LeaseAcquisitionResult {
        self.purge_expired(now_ms);

        let conflicting: Vec<FileLease> = self
            .leases
            .values()
            .filter(|l| l.path == path && l.owner_session_id != session_id)
            .filter(|l| leases_conflict(l, exclusive, line_range, &symbols))
            .cloned()
            .collect();

        if !conflicting.is_empty() {
            let owners: Vec<&str> = conflicting
                .iter()
                .map(|l| l.owner_session_id.as_str())
                .collect();
            return LeaseAcquisitionResult::Denied {
                recommended_action: format!(
                    "Coordinate with [{}] via DM/conflict proposal or isolate into a Git worktree.",
                    owners.join(", ")
                ),
                conflicting_leases: conflicting,
            };
        }

        self.next_lease_seq += 1;
        let lease = FileLease {
            lease_id: format!("lease-{}", self.next_lease_seq),
            path: path.to_string(),
            owner_session_id: session_id.to_string(),
            exclusive,
            line_range,
            symbols,
            acquired_at_unix_ms: now_ms,
            expires_at_unix_ms: now_ms.saturating_add(ttl_ms),
        };
        self.leases.insert(lease.lease_id.clone(), lease.clone());
        LeaseAcquisitionResult::Granted(lease)
    }

    pub fn renew_lease(&mut self, lease_id: &str, ttl_ms: u64, now_ms: u64) -> Result<FileLease, String> {
        let lease = self
            .leases
            .get_mut(lease_id)
            .ok_or_else(|| format!("Unknown lease '{lease_id}'."))?;
        lease.expires_at_unix_ms = now_ms.saturating_add(ttl_ms);
        Ok(lease.clone())
    }

    pub fn release_lease(&mut self, lease_id: &str, session_id: &str) -> bool {
        if let Some(lease) = self.leases.get(lease_id)
            && lease.owner_session_id == session_id
        {
            self.leases.remove(lease_id);
            return true;
        }
        false
    }

    pub fn release_all_for_session(&mut self, session_id: &str) -> usize {
        let before = self.leases.len();
        self.leases.retain(|_, l| l.owner_session_id != session_id);
        self.intents.retain(|i| i.session_id != session_id);
        before.saturating_sub(self.leases.len())
    }

    pub fn advise_workspace_placement(
        &mut self,
        session_id: &str,
        file_scope: &[String],
        high_risk_refactor: bool,
        now_ms: u64,
    ) -> WorkspacePlacementAdvice {
        self.purge_expired(now_ms);
        if high_risk_refactor {
            return WorkspacePlacementAdvice::UseIsolatedWorktree {
                reason: "Task marked as high-risk refactor.".to_string(),
                conflicting_sessions: Vec::new(),
                conflicting_paths: file_scope.to_vec(),
            };
        }

        let mut conflicting_sessions = HashSet::new();
        let mut conflicting_paths = HashSet::new();

        for path in file_scope {
            for lease in self.leases.values() {
                if lease.owner_session_id != session_id
                    && lease.exclusive
                    && (lease.path == *path || lease.path.starts_with(path) || path.starts_with(&lease.path))
                {
                    conflicting_sessions.insert(lease.owner_session_id.clone());
                    conflicting_paths.insert(path.clone());
                }
            }
        }

        if conflicting_sessions.is_empty() {
            WorkspacePlacementAdvice::UseSharedWorkspace {
                reason: "File scope is disjoint from active exclusive leases.".to_string(),
            }
        } else {
            let mut sessions: Vec<String> = conflicting_sessions.into_iter().collect();
            sessions.sort();
            let mut paths: Vec<String> = conflicting_paths.into_iter().collect();
            paths.sort();
            WorkspacePlacementAdvice::UseIsolatedWorktree {
                reason: "File scope overlaps active exclusive leases.".to_string(),
                conflicting_sessions: sessions,
                conflicting_paths: paths,
            }
        }
    }

    pub fn register_worktree(&mut self, record: WorktreeIntegrationRecord) {
        self.worktrees.insert(record.worktree_path.clone(), record);
    }

    pub fn set_merge_status(&mut self, worktree_path: &str, status: MergeValidationStatus) -> bool {
        if let Some(wt) = self.worktrees.get_mut(worktree_path) {
            wt.merge_status = status;
            true
        } else {
            false
        }
    }

    pub fn active_leases(&mut self, now_ms: u64) -> Vec<FileLease> {
        self.purge_expired(now_ms);
        let mut out: Vec<FileLease> = self.leases.values().cloned().collect();
        out.sort_by(|a, b| a.lease_id.cmp(&b.lease_id));
        out
    }

    pub fn worktrees(&self) -> Vec<&WorktreeIntegrationRecord> {
        let mut out: Vec<_> = self.worktrees.values().collect();
        out.sort_by(|a, b| a.worktree_path.cmp(&b.worktree_path));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leases_allow_disjoint_symbols_and_block_overlapping_writes() {
        let mut coord = CollaborationCoordinator::new();
        let l1 = coord.acquire_lease(
            "w1",
            "src/lib.rs",
            true,
            Some((1, 20)),
            vec!["alpha".into()],
            10_000,
            100,
        );
        assert!(matches!(l1, LeaseAcquisitionResult::Granted(_)));

        // Disjoint symbol in same file succeeds
        let l2 = coord.acquire_lease(
            "w2",
            "src/lib.rs",
            true,
            Some((25, 40)),
            vec!["beta".into()],
            10_000,
            100,
        );
        assert!(matches!(l2, LeaseAcquisitionResult::Granted(_)));

        // Same symbol write is denied
        let denied = coord.acquire_lease(
            "w3",
            "src/lib.rs",
            true,
            Some((5, 15)),
            vec!["alpha".into()],
            10_000,
            200,
        );
        assert!(matches!(denied, LeaseAcquisitionResult::Denied { .. }));

        // Releasing w1 allows w3
        coord.release_all_for_session("w1");
        let l3 = coord.acquire_lease(
            "w3",
            "src/lib.rs",
            true,
            Some((5, 15)),
            vec!["alpha".into()],
            10_000,
            250,
        );
        assert!(matches!(l3, LeaseAcquisitionResult::Granted(_)));
    }

    #[test]
    fn symbol_extractor_and_diff_inspector_detect_symbols_markers_and_risks() {
        let src = "pub async fn handle_req() {}\npub struct State {}\n";
        let syms = extract_symbols_in_range("src/server.rs", src, None);
        assert_eq!(syms.len(), 2);
        assert_eq!(syms[0].name, "handle_req");
        assert_eq!(syms[1].name, "State");

        let diff = "+++ b/.env\n+SECRET=1\n+++ b/src/lib.rs\n+<<<<<<< HEAD\n-old\n";
        let report = inspect_unified_diff(diff);
        assert_eq!(report.files_changed, 2);
        assert_eq!(report.lines_added, 2);
        assert_eq!(report.lines_removed, 1);
        assert!(report.conflict_markers_found);
        assert!(report.risk_flags.contains(&"sensitive_path:.env".to_string()));
    }

    #[test]
    fn workspace_placement_keeps_disjoint_shared_and_isolates_overlap() {
        let mut coord = CollaborationCoordinator::new();
        let _ = coord.acquire_lease("w1", "src/a.rs", true, None, vec![], 10_000, 100);

        let shared = coord.advise_workspace_placement("w2", &["src/b.rs".into()], false, 200);
        assert!(matches!(shared, WorkspacePlacementAdvice::UseSharedWorkspace { .. }));

        let isolated = coord.advise_workspace_placement("w2", &["src/a.rs".into()], false, 200);
        assert!(matches!(
            isolated,
            WorkspacePlacementAdvice::UseIsolatedWorktree { .. }
        ));
    }
}
