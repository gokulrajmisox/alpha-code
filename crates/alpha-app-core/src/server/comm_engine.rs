//! Server-side communication engine wrapping [`SwarmCommHub`] and delivering
//! non-blocking, turn-safe notifications via [`ServerEvent::Notification`] and
//! [`SoftInterruptSource`].

use super::state::fanout_session_event;
use super::{SessionAgents, SessionInterruptQueues, SwarmMember, queue_soft_interrupt_for_session};
use crate::protocol::{NotificationType, ServerEvent};
use alpha_agent_runtime::SoftInterruptSource;
use alpha_swarm_core::{
    AgentRoleKind, CommRosterMember, ConflictProposal, KnowledgeArtifact, PublishOutcome,
    SwarmCommHub, SwarmEnvelope, SwarmMessagePayload,
};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Clone, Default)]
pub(crate) struct ServerCommEngine {
    hubs: Arc<RwLock<HashMap<String, SwarmCommHub>>>,
}

impl ServerCommEngine {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) async fn subscribe_topic(&self, swarm_id: &str, session_id: &str, topic: &str) {
        let mut hubs = self.hubs.write().await;
        hubs.entry(swarm_id.to_string())
            .or_default()
            .subscribe_topic(session_id, swarm_id, topic);
    }

    pub(crate) async fn unsubscribe_topic(&self, swarm_id: &str, session_id: &str, topic: &str) {
        let mut hubs = self.hubs.write().await;
        if let Some(hub) = hubs.get_mut(swarm_id) {
            hub.unsubscribe_topic(session_id, swarm_id, topic);
        }
    }

    pub(crate) async fn remove_session(&self, swarm_id: &str, session_id: &str) {
        let mut hubs = self.hubs.write().await;
        if let Some(hub) = hubs.get_mut(swarm_id) {
            hub.remove_session(session_id);
        }
    }

    pub(crate) async fn publish_and_deliver(
        &self,
        envelope: SwarmEnvelope,
        swarm_members: &Arc<RwLock<HashMap<String, SwarmMember>>>,
        sessions: &SessionAgents,
        soft_interrupt_queues: &SessionInterruptQueues,
    ) -> PublishOutcome {
        let (roster, from_name) = {
            let members = swarm_members.read().await;
            let from_name = members
                .get(&envelope.from_session_id)
                .and_then(|m| m.friendly_name.clone());
            let roster = members
                .values()
                .filter(|m| m.swarm_id.as_deref() == Some(envelope.swarm_id.as_str()))
                .map(|m| CommRosterMember {
                    session_id: m.session_id.clone(),
                    parent_session_id: m.report_back_to_session_id.clone(),
                    role: match m.role.as_str() {
                        "coordinator" => AgentRoleKind::Coordinator,
                        "worktree_manager" => AgentRoleKind::WorktreeManager,
                        "code_reviewer" => AgentRoleKind::CodeReviewer,
                        "qa_engineer" => AgentRoleKind::QaEngineer,
                        "security_auditor" => AgentRoleKind::SecurityAuditor,
                        "performance_analyst" => AgentRoleKind::PerformanceAnalyst,
                        "integration_verifier" => AgentRoleKind::IntegrationVerifier,
                        _ => AgentRoleKind::Worker,
                    },
                    worktree_path: m.working_dir.as_ref().map(|p| p.display().to_string()),
                })
                .collect::<Vec<_>>();
            (roster, from_name)
        };

        let outcome = {
            let mut hubs = self.hubs.write().await;
            hubs.entry(envelope.swarm_id.clone())
                .or_default()
                .publish(envelope.clone(), &roster)
        };

        if outcome.deduplicated {
            return outcome;
        }

        let (notification_type, body, source) = envelope_to_notification(&envelope);
        for recipient in &outcome.delivered_recipients {
            let _ = fanout_session_event(
                swarm_members,
                recipient,
                ServerEvent::Notification {
                    from_session: envelope.from_session_id.clone(),
                    from_name: from_name.clone(),
                    notification_type: notification_type.clone(),
                    message: body.clone(),
                },
            )
            .await;

            // Deliver asynchronously as a non-interrupting soft interrupt unless
            // explicitly marked urgent.
            let _ = queue_soft_interrupt_for_session(
                recipient,
                body.clone(),
                envelope.urgent,
                source,
                soft_interrupt_queues,
                sessions,
            )
            .await;
        }

        outcome
    }

    pub(crate) async fn recent_feed(&self, swarm_id: &str, limit: usize) -> Vec<SwarmEnvelope> {
        let hubs = self.hubs.read().await;
        hubs.get(swarm_id)
            .map(|h| h.recent_feed(limit))
            .unwrap_or_default()
    }

    pub(crate) async fn list_artifacts(&self, swarm_id: &str) -> Vec<KnowledgeArtifact> {
        let hubs = self.hubs.read().await;
        hubs.get(swarm_id)
            .map(|h| h.list_artifacts().into_iter().cloned().collect())
            .unwrap_or_default()
    }

    pub(crate) async fn open_conflict_proposals(&self, swarm_id: &str) -> Vec<ConflictProposal> {
        let hubs = self.hubs.read().await;
        hubs.get(swarm_id)
            .map(|h| h.open_conflict_proposals().into_iter().cloned().collect())
            .unwrap_or_default()
    }
}

fn envelope_to_notification(
    envelope: &SwarmEnvelope,
) -> (NotificationType, String, SoftInterruptSource) {
    match &envelope.payload {
        SwarmMessagePayload::Direct { body, tldr, .. } => (
            NotificationType::Message {
                scope: Some("dm".to_string()),
                channel: None,
                tldr: tldr.clone(),
            },
            body.clone(),
            SoftInterruptSource::System,
        ),
        SwarmMessagePayload::Topic { topic, body, tldr } => (
            NotificationType::Message {
                scope: Some("channel".to_string()),
                channel: Some(topic.clone()),
                tldr: tldr.clone(),
            },
            body.clone(),
            SoftInterruptSource::System,
        ),
        SwarmMessagePayload::ScopedBroadcast { body, tldr, .. } => (
            NotificationType::Message {
                scope: Some("broadcast".to_string()),
                channel: None,
                tldr: tldr.clone(),
            },
            body.clone(),
            SoftInterruptSource::System,
        ),
        SwarmMessagePayload::TaskEvent {
            task_id,
            kind,
            detail,
        } => (
            NotificationType::TaskEvent {
                task_id: task_id.clone(),
                event_kind: kind.as_str().to_string(),
                detail: detail.clone(),
            },
            format!("[task:{task_id} {}] {detail}", kind.as_str()),
            SoftInterruptSource::System,
        ),
        SwarmMessagePayload::CompletionReport(report) => (
            NotificationType::Message {
                scope: Some("report".to_string()),
                channel: None,
                tldr: Some(report.summary.clone()),
            },
            report.to_markdown(),
            SoftInterruptSource::System,
        ),
        SwarmMessagePayload::KnowledgeShared(artifact) => (
            NotificationType::KnowledgeArtifact {
                artifact_id: artifact.artifact_id.clone(),
                key: artifact.key.clone(),
                artifact_kind: artifact.kind.clone(),
                version: artifact.version,
                summary: artifact.summary.clone(),
            },
            format!(
                "Shared artifact '{}' v{}: {}",
                artifact.key, artifact.version, artifact.summary
            ),
            SoftInterruptSource::System,
        ),
        SwarmMessagePayload::DependencyReady {
            task_id,
            unblocked_by,
        } => (
            NotificationType::TaskEvent {
                task_id: task_id.clone(),
                event_kind: "dependency_unblocked".to_string(),
                detail: format!("unblocked by {}", unblocked_by.join(", ")),
            },
            format!("Task '{task_id}' unblocked by {}", unblocked_by.join(", ")),
            SoftInterruptSource::System,
        ),
        SwarmMessagePayload::FileChangeNotice {
            path,
            operation,
            line_range,
            intent,
            ..
        } => (
            NotificationType::FileConflict {
                path: path.clone(),
                operation: operation.clone(),
                intent: intent.clone(),
                summary: line_range.map(|(s, e)| format!("lines {s}-{e}")),
                detail: None,
                added: None,
                removed: None,
            },
            format!("{operation} {path}"),
            SoftInterruptSource::FileActivity,
        ),
        SwarmMessagePayload::ConflictResolution(proposal) => (
            NotificationType::ConflictProposal {
                proposal_id: proposal.proposal_id.clone(),
                path: proposal.path.clone(),
                symbol: proposal.symbol.clone(),
                strategy: proposal.strategy.clone(),
                status: proposal.status.as_str().to_string(),
            },
            format!(
                "Conflict proposal '{}' on {}: {} ({})",
                proposal.proposal_id, proposal.path, proposal.strategy, proposal.rationale
            ),
            SoftInterruptSource::FileActivity,
        ),
    }
}
