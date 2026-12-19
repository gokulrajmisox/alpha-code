//! Independent persisted conversations and messages (SQLite schema v4).
//!
//! Every conversation owns a unique UUID ID and its own ordered message rows
//! linked with `ON DELETE CASCADE`. Deleting or updating one conversation never
//! affects any other conversation. Secret redaction runs before persistence.

use crate::privacy::redact_secrets;
use crate::store::AlphaMemoryEngine;
use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConversationRecord {
    pub id: String,
    pub title: String,
    pub project_id: Option<String>,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    pub archived: bool,
    pub message_count: i64,
    pub created_at: String,
    pub updated_at: String,
    pub last_message_at: Option<String>,
    pub metadata_json: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConversationMessageRecord {
    pub id: String,
    pub conversation_id: String,
    pub execution_id: Option<String>,
    pub role: String, // "user" | "assistant" | "system" | "tool"
    pub content: String,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    pub status: String, // "QUEUED" | "RUNNING" | "COMPLETED" | "FAILED" | "CANCELLED" | "TIMED_OUT" | "BUDGET_EXCEEDED"
    pub error_message: Option<String>,
    pub seq: i64,
    pub created_at: String,
    pub updated_at: String,
    pub metadata_json: String,
}

pub fn generate_title_from_prompt(prompt: &str) -> String {
    let cleaned = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return "New chat".to_string();
    }
    let max_chars = 56;
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let mut s: String = trimmed.chars().take(max_chars).collect();
        s.push('…');
        s
    }
}

impl AlphaMemoryEngine {
    pub fn create_conversation(
        &self,
        id_override: Option<&str>,
        title: Option<&str>,
        project_id: Option<&str>,
        provider_id: Option<&str>,
        model_id: Option<&str>,
    ) -> Result<ConversationRecord> {
        let now = Utc::now().to_rfc3339();
        let id = id_override
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("conv-{}", Uuid::new_v4().simple()));
        let clean_title = title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| "New chat".to_string());

        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO conversations (
                    id, title, project_id, provider_id, model_id, archived,
                    created_at, updated_at, last_message_at, metadata_json
                ) VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?6, NULL, '{}')",
                params![id, clean_title, project_id, provider_id, model_id, now],
            )
            .context("failed to create conversation")?;
            Ok(ConversationRecord {
                id,
                title: clean_title,
                project_id: project_id.map(str::to_string),
                provider_id: provider_id.map(str::to_string),
                model_id: model_id.map(str::to_string),
                archived: false,
                message_count: 0,
                created_at: now.clone(),
                updated_at: now,
                last_message_at: None,
                metadata_json: "{}".to_string(),
            })
        })
    }

    /// Ensure a conversation row exists (used when dispatching into an existing ID or legacy session).
    pub fn ensure_conversation(
        &self,
        id: &str,
        title_hint: Option<&str>,
        project_id: Option<&str>,
        provider_id: Option<&str>,
        model_id: Option<&str>,
    ) -> Result<ConversationRecord> {
        if let Some(existing) = self.get_conversation(id)? {
            // Update auto-title only when the conversation still holds the placeholder title.
            if existing.title == "New chat" {
                if let Some(hint) = title_hint.filter(|s| !s.trim().is_empty()) {
                    let derived = generate_title_from_prompt(hint);
                    let _ = self.rename_conversation(id, &derived);
                }
            }
            return self
                .get_conversation(id)?
                .context("conversation disappeared after update");
        }
        let derived = title_hint.map(generate_title_from_prompt);
        self.create_conversation(
            Some(id),
            derived.as_deref(),
            project_id,
            provider_id,
            model_id,
        )
    }

    pub fn get_conversation(&self, id: &str) -> Result<Option<ConversationRecord>> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT c.id, c.title, c.project_id, c.provider_id, c.model_id,
                        c.archived,
                        (SELECT COUNT(*) FROM conversation_messages m WHERE m.conversation_id = c.id),
                        c.created_at, c.updated_at, c.last_message_at, c.metadata_json
                 FROM conversations c
                 WHERE c.id = ?1",
                params![id],
                row_to_conversation,
            )
            .optional()
            .context("failed to read conversation")
        })
    }

    pub fn list_conversations(
        &self,
        include_archived: bool,
        limit: usize,
    ) -> Result<Vec<ConversationRecord>> {
        let cap = limit.clamp(1, 500) as i64;
        self.with_conn(|conn| {
            let sql = if include_archived {
                "SELECT c.id, c.title, c.project_id, c.provider_id, c.model_id,
                        c.archived,
                        (SELECT COUNT(*) FROM conversation_messages m WHERE m.conversation_id = c.id),
                        c.created_at, c.updated_at, c.last_message_at, c.metadata_json
                 FROM conversations c
                 ORDER BY COALESCE(c.last_message_at, c.updated_at) DESC, c.created_at DESC
                 LIMIT ?1"
            } else {
                "SELECT c.id, c.title, c.project_id, c.provider_id, c.model_id,
                        c.archived,
                        (SELECT COUNT(*) FROM conversation_messages m WHERE m.conversation_id = c.id),
                        c.created_at, c.updated_at, c.last_message_at, c.metadata_json
                 FROM conversations c
                 WHERE c.archived = 0
                 ORDER BY COALESCE(c.last_message_at, c.updated_at) DESC, c.created_at DESC
                 LIMIT ?1"
            };
            let mut stmt = conn.prepare(sql)?;
            let rows = stmt.query_map(params![cap], row_to_conversation)?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }

    pub fn search_conversations(&self, query: &str, limit: usize) -> Result<Vec<ConversationRecord>> {
        let q = query.trim();
        if q.is_empty() {
            return self.list_conversations(false, limit);
        }
        let pattern = format!("%{q}%");
        let cap = limit.clamp(1, 200) as i64;
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT DISTINCT c.id, c.title, c.project_id, c.provider_id, c.model_id,
                        c.archived,
                        (SELECT COUNT(*) FROM conversation_messages m WHERE m.conversation_id = c.id),
                        c.created_at, c.updated_at, c.last_message_at, c.metadata_json
                 FROM conversations c
                 LEFT JOIN conversation_messages m ON m.conversation_id = c.id
                 WHERE c.title LIKE ?1 OR m.content LIKE ?1
                 ORDER BY COALESCE(c.last_message_at, c.updated_at) DESC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![pattern, cap], row_to_conversation)?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }

    pub fn rename_conversation(&self, id: &str, new_title: &str) -> Result<ConversationRecord> {
        let clean = new_title.trim();
        anyhow::ensure!(!clean.is_empty(), "Conversation title cannot be empty.");
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let changed = conn.execute(
                "UPDATE conversations SET title = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, clean, now],
            )?;
            anyhow::ensure!(changed > 0, "Conversation '{id}' not found.");
            Ok(())
        })?;
        self.get_conversation(id)?.context("conversation not found")
    }

    pub fn archive_conversation(&self, id: &str, archived: bool) -> Result<ConversationRecord> {
        let now = Utc::now().to_rfc3339();
        self.with_conn(|conn| {
            let changed = conn.execute(
                "UPDATE conversations SET archived = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, i32::from(archived), now],
            )?;
            anyhow::ensure!(changed > 0, "Conversation '{id}' not found.");
            Ok(())
        })?;
        self.get_conversation(id)?.context("conversation not found")
    }

    pub fn delete_conversation(&self, id: &str) -> Result<bool> {
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            tx.execute("DELETE FROM execution_runs WHERE session_id = ?1", params![id])?;
            let removed = tx.execute("DELETE FROM conversations WHERE id = ?1", params![id])?;
            tx.commit()?;
            Ok(removed > 0)
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn add_conversation_message(
        &self,
        conversation_id: &str,
        execution_id: Option<&str>,
        role: &str,
        content: &str,
        provider_id: Option<&str>,
        model_id: Option<&str>,
        status: &str,
        error_message: Option<&str>,
    ) -> Result<ConversationMessageRecord> {
        let now = Utc::now().to_rfc3339();
        let id = format!("msg-{}", Uuid::new_v4().simple());
        let safe_err = error_message.map(|e| redact_secrets(e).0);
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            let next_seq: i64 = tx.query_row(
                "SELECT COALESCE(MAX(seq), 0) + 1 FROM conversation_messages WHERE conversation_id = ?1",
                params![conversation_id],
                |r| r.get(0),
            )?;
            tx.execute(
                "INSERT INTO conversation_messages (
                    id, conversation_id, execution_id, role, content, provider_id,
                    model_id, status, error_message, seq, created_at, updated_at, metadata_json
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11, '{}')",
                params![
                    id,
                    conversation_id,
                    execution_id,
                    role,
                    content,
                    provider_id,
                    model_id,
                    status,
                    safe_err,
                    next_seq,
                    now,
                ],
            )?;
            tx.execute(
                "UPDATE conversations
                 SET updated_at = ?2,
                     last_message_at = ?2,
                     provider_id = COALESCE(?3, provider_id),
                     model_id = COALESCE(?4, model_id)
                 WHERE id = ?1",
                params![conversation_id, now, provider_id, model_id],
            )?;
            tx.commit()?;
            Ok(ConversationMessageRecord {
                id,
                conversation_id: conversation_id.to_string(),
                execution_id: execution_id.map(str::to_string),
                role: role.to_string(),
                content: content.to_string(),
                provider_id: provider_id.map(str::to_string),
                model_id: model_id.map(str::to_string),
                status: status.to_string(),
                error_message: safe_err,
                seq: next_seq,
                created_at: now.clone(),
                updated_at: now,
                metadata_json: "{}".to_string(),
            })
        })
    }

    pub fn update_conversation_message(
        &self,
        message_id: &str,
        content: &str,
        status: &str,
        error_message: Option<&str>,
    ) -> Result<bool> {
        let now = Utc::now().to_rfc3339();
        let safe_err = error_message.map(|e| redact_secrets(e).0);
        self.with_conn(|conn| {
            let changed = conn.execute(
                "UPDATE conversation_messages
                 SET content = ?2,
                     status = ?3,
                     error_message = COALESCE(?4, error_message),
                     updated_at = ?5
                 WHERE id = ?1",
                params![message_id, content, status, safe_err, now],
            )?;
            Ok(changed > 0)
        })
    }

    pub fn update_assistant_message_for_execution(
        &self,
        execution_id: &str,
        content: &str,
        status: &str,
        error_message: Option<&str>,
    ) -> Result<bool> {
        let now = Utc::now().to_rfc3339();
        let safe_err = error_message.map(|e| redact_secrets(e).0);
        self.with_conn(|conn| {
            let changed = conn.execute(
                "UPDATE conversation_messages
                 SET content = ?2,
                     status = ?3,
                     error_message = COALESCE(?4, error_message),
                     updated_at = ?5
                 WHERE execution_id = ?1 AND role = 'assistant'",
                params![execution_id, content, status, safe_err, now],
            )?;
            Ok(changed > 0)
        })
    }

    pub fn get_conversation_messages(
        &self,
        conversation_id: &str,
    ) -> Result<Vec<ConversationMessageRecord>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, conversation_id, execution_id, role, content, provider_id,
                        model_id, status, error_message, seq, created_at, updated_at, metadata_json
                 FROM conversation_messages
                 WHERE conversation_id = ?1
                 ORDER BY seq ASC",
            )?;
            let rows = stmt.query_map(params![conversation_id], row_to_message)?;
            let mut out = Vec::new();
            for r in rows {
                out.push(r?);
            }
            Ok(out)
        })
    }
}

fn row_to_conversation(row: &rusqlite::Row<'_>) -> rusqlite::Result<ConversationRecord> {
    Ok(ConversationRecord {
        id: row.get(0)?,
        title: row.get(1)?,
        project_id: row.get(2)?,
        provider_id: row.get(3)?,
        model_id: row.get(4)?,
        archived: row.get::<_, i32>(5)? != 0,
        message_count: row.get(6)?,
        created_at: row.get(7)?,
        updated_at: row.get(8)?,
        last_message_at: row.get(9)?,
        metadata_json: row.get(10)?,
    })
}

fn row_to_message(row: &rusqlite::Row<'_>) -> rusqlite::Result<ConversationMessageRecord> {
    Ok(ConversationMessageRecord {
        id: row.get(0)?,
        conversation_id: row.get(1)?,
        execution_id: row.get(2)?,
        role: row.get(3)?,
        content: row.get(4)?,
        provider_id: row.get(5)?,
        model_id: row.get(6)?,
        status: row.get(7)?,
        error_message: row.get(8)?,
        seq: row.get(9)?,
        created_at: row.get(10)?,
        updated_at: row.get(11)?,
        metadata_json: row.get(12)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::executions::PersistedExecutionRun;

    #[test]
    fn conversation_crud_isolation_search_and_cascade_delete() {
        let engine = AlphaMemoryEngine::open_in_memory().unwrap();
        let a = engine
            .create_conversation(None, Some("New chat"), None, Some("groq"), Some("openai/gpt-oss-120b"))
            .unwrap();
        let b = engine
            .create_conversation(None, Some("New chat"), None, Some("zai"), Some("glm-4.7"))
            .unwrap();
        assert_ne!(a.id, b.id);

        let m_a1 = engine
            .add_conversation_message(&a.id, Some("exec-a1"), "user", "Alpha message A1", Some("groq"), Some("openai/gpt-oss-120b"), "COMPLETED", None)
            .unwrap();
        let m_b1 = engine
            .add_conversation_message(&b.id, Some("exec-b1"), "user", "Beta message B1", Some("zai"), Some("glm-4.7"), "COMPLETED", None)
            .unwrap();
        assert_ne!(m_a1.id, m_b1.id);

        let msgs_a = engine.get_conversation_messages(&a.id).unwrap();
        let msgs_b = engine.get_conversation_messages(&b.id).unwrap();
        assert_eq!(msgs_a.len(), 1);
        assert_eq!(msgs_b.len(), 1);
        assert_eq!(msgs_a[0].content, "Alpha message A1");
        assert_eq!(msgs_b[0].content, "Beta message B1");

        let renamed = engine.rename_conversation(&a.id, "Renamed Alpha").unwrap();
        assert_eq!(renamed.title, "Renamed Alpha");

        let hits = engine.search_conversations("Beta", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, b.id);

        // Create 10 more unique conversations
        let mut ids = std::collections::HashSet::new();
        ids.insert(a.id.clone());
        ids.insert(b.id.clone());
        for i in 0..10 {
            let c = engine
                .create_conversation(None, Some(&format!("Chat {i}")), None, None, None)
                .unwrap();
            assert!(ids.insert(c.id));
        }
        assert_eq!(ids.len(), 12);

        // Deleting A must never touch B
        assert!(engine.delete_conversation(&a.id).unwrap());
        assert!(engine.get_conversation(&a.id).unwrap().is_none());
        assert_eq!(engine.get_conversation_messages(&b.id).unwrap().len(), 1);
    }

    #[test]
    fn v3_to_v4_migration_preserves_existing_runs_and_backs_up() {
        let dir = std::env::temp_dir().join(format!("alpha-mem-v4-mig-{}", Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("alpha-memory.db");

        // Build a real v3 database first.
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            crate::schema::configure_connection(&conn).unwrap();
            // Create schema up to v3 using execute_batch matching v3 tables.
            crate::schema::apply_migrations(&conn).unwrap();
            // Simulate older v3 state by dropping v4 tables and lowering schema_migrations.
            conn.execute_batch(
                "DROP TABLE IF EXISTS conversation_messages;
                 DROP TABLE IF EXISTS conversations;
                 DELETE FROM schema_migrations WHERE version >= 4;",
            )
            .unwrap();
            let now = Utc::now().to_rfc3339();
            let eng = AlphaMemoryEngine::open_in_memory().unwrap();
            drop(eng);
            conn.execute(
                "INSERT INTO execution_runs (
                    id, session_id, parent_execution_id, project_id, agent_id, agent_role,
                    provider_id, model_id, mode, prompt, status, created_at, started_at,
                    completed_at, updated_at, output_text, error_message, stop_reason,
                    budget_json, metrics_json, metadata_json
                ) VALUES (
                    'exec-old-1', 'sess-old-1', NULL, NULL, 'root', 'executor',
                    'groq', 'openai/gpt-oss-120b', 'assist', 'Legacy question', 'COMPLETED', ?1, ?1,
                    ?1, ?1, 'Legacy answer', NULL, 'stop', '{}', '{}', '{}'
                )",
                params![now],
            )
            .unwrap();
        }

        // Re-open via AlphaMemoryEngine::open -> triggers backup + v4 migration + backfill.
        let engine = AlphaMemoryEngine::open(&db_path).unwrap();
        let backup = dir.join("alpha-memory.db.v3.bak");
        assert!(backup.exists(), "expected pre-migration backup");

        let convs = engine.list_conversations(true, 50).unwrap();
        assert_eq!(convs.len(), 1);
        assert_eq!(convs[0].id, "sess-old-1");
        assert_eq!(convs[0].title, "Legacy question");
        let msgs = engine.get_conversation_messages("sess-old-1").unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].content, "Legacy question");
        assert_eq!(msgs[1].content, "Legacy answer");

        // Ensure original execution_runs row stayed intact.
        let run: Option<PersistedExecutionRun> = engine.get_execution_run("exec-old-1").unwrap();
        assert!(run.is_some());

        drop(engine);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
