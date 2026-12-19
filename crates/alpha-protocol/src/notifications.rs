use serde::{Deserialize, Serialize};

/// Type of notification from another agent
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum NotificationType {
    /// Another agent touched a file you've worked with
    #[serde(rename = "file_conflict")]
    FileConflict {
        path: String,
        /// What the other agent did: "read", "wrote", "edited"
        operation: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        intent: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        summary: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<String>,
        /// Lines added by the edit, when the server knows them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        added: Option<u64>,
        /// Lines removed by the edit, when the server knows them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        removed: Option<u64>,
    },
    /// Another agent shared context
    #[serde(rename = "shared_context")]
    SharedContext { key: String, value: String },
    /// Direct message from another agent
    #[serde(rename = "message")]
    Message {
        /// Message scope: "dm", "channel", or "broadcast"
        #[serde(skip_serializing_if = "Option::is_none")]
        scope: Option<String>,
        /// Channel name for channel messages (e.g. "parser")
        #[serde(skip_serializing_if = "Option::is_none")]
        channel: Option<String>,
        /// Sender-provided one-line summary of the message. Receiving UIs
        /// render this collapsed with an expand control instead of the full
        /// body. Populated from the `tldr` field of swarm sends/reports.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tldr: Option<String>,
    },
    /// Typed swarm task lifecycle event.
    #[serde(rename = "task_event")]
    TaskEvent {
        task_id: String,
        event_kind: String,
        detail: String,
    },
    /// Versioned knowledge artifact shared within the swarm.
    #[serde(rename = "knowledge_artifact")]
    KnowledgeArtifact {
        artifact_id: String,
        key: String,
        artifact_kind: String,
        version: u64,
        summary: String,
    },
    /// Explicit conflict-resolution proposal between peer agents.
    #[serde(rename = "conflict_proposal")]
    ConflictProposal {
        proposal_id: String,
        path: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        symbol: Option<String>,
        strategy: String,
        status: String,
    },
}

/// Runtime feature names that can be toggled per session
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum FeatureToggle {
    Memory,
    Swarm,
    Autoreview,
    Autojudge,
}
