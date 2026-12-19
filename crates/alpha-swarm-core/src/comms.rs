use crate::{AgentRoleKind, ChannelIndex};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

const MAX_FEED_ENTRIES: usize = 512;
const MAX_ARTIFACTS: usize = 256;
const MAX_DEDUP_KEYS: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BroadcastScope {
    Subtree,
    Worktree(String),
    Role(AgentRoleKind),
    Swarm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskEventKind {
    Assigned,
    Started,
    CheckpointRecorded,
    DependencyUnblocked,
    Completed,
    Failed,
    Retrying,
    DeadLettered,
    VerificationRequested,
    VerificationPassed,
    VerificationFailed,
}

impl TaskEventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Assigned => "assigned",
            Self::Started => "started",
            Self::CheckpointRecorded => "checkpoint_recorded",
            Self::DependencyUnblocked => "dependency_unblocked",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Retrying => "retrying",
            Self::DeadLettered => "dead_lettered",
            Self::VerificationRequested => "verification_requested",
            Self::VerificationPassed => "verification_passed",
            Self::VerificationFailed => "verification_failed",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructuredReport {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changed_files: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tests_run: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verification_status: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artifacts: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blockers: Vec<String>,
}

impl StructuredReport {
    pub fn to_markdown(&self) -> String {
        let mut out = String::new();
        if let Some(task_id) = &self.task_id {
            out.push_str(&format!("Task: `{task_id}`\n\n"));
        }
        out.push_str(self.summary.trim());
        if !self.changed_files.is_empty() {
            out.push_str("\n\nChanged files:\n");
            for f in &self.changed_files {
                out.push_str(&format!("- {f}\n"));
            }
        }
        if !self.tests_run.is_empty() {
            out.push_str("\nTests run:\n");
            for t in &self.tests_run {
                out.push_str(&format!("- {t}\n"));
            }
        }
        if let Some(status) = &self.verification_status {
            out.push_str(&format!("\nVerification: {status}\n"));
        }
        if !self.artifacts.is_empty() {
            out.push_str("\nArtifacts:\n");
            for a in &self.artifacts {
                out.push_str(&format!("- {a}\n"));
            }
        }
        if !self.blockers.is_empty() {
            out.push_str("\nBlockers:\n");
            for b in &self.blockers {
                out.push_str(&format!("- {b}\n"));
            }
        }
        out.trim_end().to_string()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnowledgeArtifact {
    pub artifact_id: String,
    pub key: String,
    pub kind: String,
    pub version: u64,
    pub author_session_id: String,
    pub summary: String,
    pub payload: String,
    pub created_at_unix_ms: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictResolutionStatus {
    Proposed,
    Accepted,
    Rejected,
    Superseded,
}

impl ConflictResolutionStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Proposed => "proposed",
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
            Self::Superseded => "superseded",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictProposal {
    pub proposal_id: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    pub proposer_session_id: String,
    pub target_session_id: String,
    pub strategy: String,
    pub rationale: String,
    pub status: ConflictResolutionStatus,
    pub created_at_unix_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "data", rename_all = "snake_case")]
pub enum SwarmMessagePayload {
    Direct {
        to_session_id: String,
        body: String,
        tldr: Option<String>,
    },
    Topic {
        topic: String,
        body: String,
        tldr: Option<String>,
    },
    ScopedBroadcast {
        scope: BroadcastScope,
        body: String,
        tldr: Option<String>,
    },
    TaskEvent {
        task_id: String,
        kind: TaskEventKind,
        detail: String,
    },
    CompletionReport(StructuredReport),
    KnowledgeShared(KnowledgeArtifact),
    DependencyReady {
        task_id: String,
        unblocked_by: Vec<String>,
    },
    FileChangeNotice {
        path: String,
        operation: String,
        line_range: Option<(u64, u64)>,
        symbols: Vec<String>,
        intent: Option<String>,
    },
    ConflictResolution(ConflictProposal),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmEnvelope {
    pub envelope_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idempotency_key: Option<String>,
    pub swarm_id: String,
    pub from_session_id: String,
    pub seq: u64,
    pub timestamp_unix_ms: u64,
    /// Ordinary notifications must stay `false` so active turns are not cancelled.
    pub urgent: bool,
    pub payload: SwarmMessagePayload,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommRosterMember {
    pub session_id: String,
    pub parent_session_id: Option<String>,
    pub role: AgentRoleKind,
    pub worktree_path: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishOutcome {
    pub delivered_recipients: Vec<String>,
    pub deduplicated: bool,
    pub seq: u64,
}

/// Bounded, event-driven communication hub for one swarm.
#[derive(Clone, Debug, Default)]
pub struct SwarmCommHub {
    channels: ChannelIndex,
    sender_seqs: HashMap<String, u64>,
    dedup_ring: VecDeque<String>,
    dedup_set: HashSet<String>,
    feed: VecDeque<SwarmEnvelope>,
    knowledge_artifacts: HashMap<String, KnowledgeArtifact>,
    artifact_order: VecDeque<String>,
    conflict_proposals: HashMap<String, ConflictProposal>,
}

impl SwarmCommHub {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn subscribe_topic(&mut self, session_id: &str, swarm_id: &str, topic: &str) {
        self.channels.subscribe(session_id, swarm_id, topic);
    }

    pub fn unsubscribe_topic(&mut self, session_id: &str, swarm_id: &str, topic: &str) {
        self.channels.unsubscribe(session_id, swarm_id, topic);
    }

    pub fn remove_session(&mut self, session_id: &str) {
        self.channels.remove_session(session_id);
    }

    pub fn topic_members(&self, swarm_id: &str, topic: &str) -> Vec<String> {
        self.channels.members(swarm_id, topic)
    }

    pub fn publish(
        &mut self,
        mut envelope: SwarmEnvelope,
        roster: &[CommRosterMember],
    ) -> PublishOutcome {
        if let Some(key) = envelope.idempotency_key.as_ref()
            && self.dedup_set.contains(key)
        {
            let seq = self
                .sender_seqs
                .get(&envelope.from_session_id)
                .copied()
                .unwrap_or(0);
            return PublishOutcome {
                delivered_recipients: Vec::new(),
                deduplicated: true,
                seq,
            };
        }

        if let Some(key) = envelope.idempotency_key.clone() {
            if self.dedup_ring.len() >= MAX_DEDUP_KEYS
                && let Some(evicted) = self.dedup_ring.pop_front()
            {
                self.dedup_set.remove(&evicted);
            }
            self.dedup_set.insert(key.clone());
            self.dedup_ring.push_back(key);
        }

        let seq_entry = self
            .sender_seqs
            .entry(envelope.from_session_id.clone())
            .or_insert(0);
        *seq_entry += 1;
        envelope.seq = *seq_entry;
        let seq = envelope.seq;

        let recipients = resolve_recipients(&self.channels, &envelope, roster);

        match &envelope.payload {
            SwarmMessagePayload::KnowledgeShared(artifact) => {
                let mut stored = artifact.clone();
                let next_ver = self
                    .knowledge_artifacts
                    .get(&stored.key)
                    .map(|prev| prev.version + 1)
                    .unwrap_or(1);
                stored.version = next_ver.max(stored.version);
                if !self.knowledge_artifacts.contains_key(&stored.key)
                    && self.artifact_order.len() >= MAX_ARTIFACTS
                    && let Some(old_key) = self.artifact_order.pop_front()
                {
                    self.knowledge_artifacts.remove(&old_key);
                }
                if !self.knowledge_artifacts.contains_key(&stored.key) {
                    self.artifact_order.push_back(stored.key.clone());
                }
                self.knowledge_artifacts.insert(stored.key.clone(), stored);
            }
            SwarmMessagePayload::ConflictResolution(proposal) => {
                self.conflict_proposals
                    .insert(proposal.proposal_id.clone(), proposal.clone());
            }
            _ => {}
        }

        if self.feed.len() >= MAX_FEED_ENTRIES {
            self.feed.pop_front();
        }
        self.feed.push_back(envelope);

        PublishOutcome {
            delivered_recipients: recipients,
            deduplicated: false,
            seq,
        }
    }

    pub fn respond_conflict_proposal(
        &mut self,
        proposal_id: &str,
        responder_session_id: &str,
        accept: bool,
    ) -> Result<ConflictProposal, String> {
        let proposal = self
            .conflict_proposals
            .get_mut(proposal_id)
            .ok_or_else(|| format!("Unknown conflict proposal '{proposal_id}'."))?;
        if proposal.target_session_id != responder_session_id {
            return Err(format!(
                "Session '{responder_session_id}' is not the target of proposal '{proposal_id}'."
            ));
        }
        proposal.status = if accept {
            ConflictResolutionStatus::Accepted
        } else {
            ConflictResolutionStatus::Rejected
        };
        Ok(proposal.clone())
    }

    pub fn recent_feed(&self, limit: usize) -> Vec<SwarmEnvelope> {
        let count = limit.min(self.feed.len());
        self.feed
            .iter()
            .skip(self.feed.len() - count)
            .cloned()
            .collect()
    }

    pub fn get_artifact(&self, key: &str) -> Option<&KnowledgeArtifact> {
        self.knowledge_artifacts.get(key)
    }

    pub fn list_artifacts(&self) -> Vec<&KnowledgeArtifact> {
        let mut items: Vec<_> = self.knowledge_artifacts.values().collect();
        items.sort_by(|a, b| a.key.cmp(&b.key));
        items
    }

    pub fn open_conflict_proposals(&self) -> Vec<&ConflictProposal> {
        self.conflict_proposals
            .values()
            .filter(|p| p.status == ConflictResolutionStatus::Proposed)
            .collect()
    }
}

fn subtree_descendants(root: &str, roster: &[CommRosterMember]) -> HashSet<String> {
    let mut result = HashSet::new();
    let mut queue = VecDeque::new();
    queue.push_back(root.to_string());
    while let Some(current) = queue.pop_front() {
        for member in roster {
            if member.parent_session_id.as_deref() == Some(current.as_str())
                && result.insert(member.session_id.clone())
            {
                queue.push_back(member.session_id.clone());
            }
        }
    }
    result
}

fn resolve_recipients(
    channels: &ChannelIndex,
    envelope: &SwarmEnvelope,
    roster: &[CommRosterMember],
) -> Vec<String> {
    let from = envelope.from_session_id.as_str();
    let mut recipients: Vec<String> = match &envelope.payload {
        SwarmMessagePayload::Direct { to_session_id, .. } => vec![to_session_id.clone()],
        SwarmMessagePayload::Topic { topic, .. } => channels
            .members(&envelope.swarm_id, topic)
            .into_iter()
            .filter(|id| id != from)
            .collect(),
        SwarmMessagePayload::ScopedBroadcast { scope, .. } => match scope {
            BroadcastScope::Subtree => subtree_descendants(from, roster).into_iter().collect(),
            BroadcastScope::Worktree(wt) => roster
                .iter()
                .filter(|m| m.session_id != from && m.worktree_path.as_deref() == Some(wt.as_str()))
                .map(|m| m.session_id.clone())
                .collect(),
            BroadcastScope::Role(role) => roster
                .iter()
                .filter(|m| m.session_id != from && &m.role == role)
                .map(|m| m.session_id.clone())
                .collect(),
            BroadcastScope::Swarm => roster
                .iter()
                .filter(|m| m.session_id != from)
                .map(|m| m.session_id.clone())
                .collect(),
        },
        SwarmMessagePayload::ConflictResolution(proposal) => {
            vec![proposal.target_session_id.clone()]
        }
        SwarmMessagePayload::CompletionReport(_) => roster
            .iter()
            .find(|m| m.session_id == from)
            .and_then(|m| m.parent_session_id.clone())
            .into_iter()
            .collect(),
        SwarmMessagePayload::TaskEvent { .. }
        | SwarmMessagePayload::KnowledgeShared(_)
        | SwarmMessagePayload::DependencyReady { .. }
        | SwarmMessagePayload::FileChangeNotice { .. } => roster
            .iter()
            .filter(|m| m.session_id != from)
            .map(|m| m.session_id.clone())
            .collect(),
    };

    recipients.sort();
    recipients.dedup();
    recipients
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_roster() -> Vec<CommRosterMember> {
        vec![
            CommRosterMember {
                session_id: "coord".into(),
                parent_session_id: None,
                role: AgentRoleKind::Coordinator,
                worktree_path: None,
            },
            CommRosterMember {
                session_id: "w1".into(),
                parent_session_id: Some("coord".into()),
                role: AgentRoleKind::Worker,
                worktree_path: Some("/wt/a".into()),
            },
            CommRosterMember {
                session_id: "w2".into(),
                parent_session_id: Some("w1".into()),
                role: AgentRoleKind::Worker,
                worktree_path: Some("/wt/a".into()),
            },
            CommRosterMember {
                session_id: "qa".into(),
                parent_session_id: Some("coord".into()),
                role: AgentRoleKind::QaEngineer,
                worktree_path: Some("/wt/b".into()),
            },
        ]
    }

    fn env(id: &str, from: &str, dedup: Option<&str>, payload: SwarmMessagePayload) -> SwarmEnvelope {
        SwarmEnvelope {
            envelope_id: id.into(),
            idempotency_key: dedup.map(str::to_string),
            swarm_id: "swarm-1".into(),
            from_session_id: from.into(),
            seq: 0,
            timestamp_unix_ms: 1_000,
            urgent: false,
            payload,
        }
    }

    #[test]
    fn scoped_broadcasts_and_topics_route_accurately() {
        let mut hub = SwarmCommHub::new();
        let roster = sample_roster();
        hub.subscribe_topic("w1", "swarm-1", "build");
        hub.subscribe_topic("qa", "swarm-1", "build");

        let topic_out = hub.publish(
            env(
                "e1",
                "w1",
                None,
                SwarmMessagePayload::Topic {
                    topic: "build".into(),
                    body: "cargo ok".into(),
                    tldr: None,
                },
            ),
            &roster,
        );
        assert_eq!(topic_out.delivered_recipients, vec!["qa".to_string()]);
        assert_eq!(topic_out.seq, 1);

        let subtree_out = hub.publish(
            env(
                "e2",
                "w1",
                None,
                SwarmMessagePayload::ScopedBroadcast {
                    scope: BroadcastScope::Subtree,
                    body: "sub".into(),
                    tldr: None,
                },
            ),
            &roster,
        );
        assert_eq!(subtree_out.delivered_recipients, vec!["w2".to_string()]);
        assert_eq!(subtree_out.seq, 2);

        let wt_out = hub.publish(
            env(
                "e3",
                "w1",
                None,
                SwarmMessagePayload::ScopedBroadcast {
                    scope: BroadcastScope::Worktree("/wt/a".into()),
                    body: "wt".into(),
                    tldr: None,
                },
            ),
            &roster,
        );
        assert_eq!(wt_out.delivered_recipients, vec!["w2".to_string()]);

        let role_out = hub.publish(
            env(
                "e4",
                "coord",
                None,
                SwarmMessagePayload::ScopedBroadcast {
                    scope: BroadcastScope::Role(AgentRoleKind::QaEngineer),
                    body: "verify".into(),
                    tldr: None,
                },
            ),
            &roster,
        );
        assert_eq!(role_out.delivered_recipients, vec!["qa".to_string()]);
    }

    #[test]
    fn idempotency_artifacts_and_conflict_proposals_work() {
        let mut hub = SwarmCommHub::new();
        let roster = sample_roster();

        let first = hub.publish(
            env(
                "e1",
                "w1",
                Some("k1"),
                SwarmMessagePayload::KnowledgeShared(KnowledgeArtifact {
                    artifact_id: "a1".into(),
                    key: "api-schema".into(),
                    kind: "schema".into(),
                    version: 1,
                    author_session_id: "w1".into(),
                    summary: "v1".into(),
                    payload: "{}".into(),
                    created_at_unix_ms: 100,
                    tags: vec!["api".into()],
                }),
            ),
            &roster,
        );
        assert!(!first.deduplicated);
        assert_eq!(hub.get_artifact("api-schema").unwrap().version, 1);

        let dup = hub.publish(
            env(
                "e1-retry",
                "w1",
                Some("k1"),
                SwarmMessagePayload::Direct {
                    to_session_id: "coord".into(),
                    body: "dup".into(),
                    tldr: None,
                },
            ),
            &roster,
        );
        assert!(dup.deduplicated);

        hub.publish(
            env(
                "e2",
                "w1",
                None,
                SwarmMessagePayload::ConflictResolution(ConflictProposal {
                    proposal_id: "cp-1".into(),
                    path: "src/lib.rs".into(),
                    symbol: Some("run".into()),
                    proposer_session_id: "w1".into(),
                    target_session_id: "w2".into(),
                    strategy: "w1 keeps run(), w2 extracts helper".into(),
                    rationale: "avoid merge conflict".into(),
                    status: ConflictResolutionStatus::Proposed,
                    created_at_unix_ms: 200,
                }),
            ),
            &roster,
        );
        assert_eq!(hub.open_conflict_proposals().len(), 1);
        let accepted = hub.respond_conflict_proposal("cp-1", "w2", true).unwrap();
        assert_eq!(accepted.status, ConflictResolutionStatus::Accepted);
        assert!(hub.open_conflict_proposals().is_empty());
    }
}
