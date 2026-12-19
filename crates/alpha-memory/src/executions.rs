//! Persistent storage for ALPHA CODE Agent Harness executions, structured events,
//! and multi-agent child records (SQLite schema v3).
//!
//! All event payloads and error messages are passed through `redact_secrets`
//! before being written to SQLite.

use crate::privacy::redact_secrets;
use crate::store::AlphaMemoryEngine;
use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const TERMINAL_STATUSES: [&str; 5] = [
    "COMPLETED",
    "FAILED",
    "CANCELLED",
    "TIMED_OUT",
    "BUDGET_EXCEEDED",
];

pub fn is_terminal_status(status: &str) -> bool {
    TERMINAL_STATUSES.contains(&status)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersistedExecutionRun {
    pub id: String,
    pub session_id: String,
    pub parent_execution_id: Option<String>,
    pub project_id: Option<String>,
    pub agent_id: Option<String>,
    pub agent_role: Option<String>,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    pub mode: String,
    pub prompt: String,
    pub status: String,
    pub created_at: String,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub updated_at: String,
    pub output_text: String,
    pub error_message: Option<String>,
    pub stop_reason: Option<String>,
    pub budget_json: String,
    pub metrics_json: String,
    pub metadata_json: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersistedExecutionEvent {
    pub execution_id: String,
    pub session_id: String,
    pub agent_id: Option<String>,
    pub event_type: String,
    pub sequence_number: i64,
    pub timestamp: String,
    pub payload_json: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersistedExecutionAgent {
    pub id: String,
    pub execution_id: String,
    pub parent_agent_id: Option<String>,
    pub role: String,
    pub provider_id: String,
    pub model_id: String,
    pub status: String,
    pub started_at: Option<String>,
    pub completed_at: Option<String>,
    pub output_text: String,
    pub error_message: Option<String>,
    pub metrics_json: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ExecutionSessionSummary {
    pub session_id: String,
    pub last_prompt: String,
    pub last_status: String,
    pub last_updated_at: String,
    pub execution_count: i64,
    pub active_count: i64,
}

impl AlphaMemoryEngine {
    pub fn insert_execution_run(&self, run: &PersistedExecutionRun) -> Result<()> {
        let redacted_error = run.error_message.as_deref().map(redact_str);
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO execution_runs (
                    id, session_id, parent_execution_id, project_id, agent_id, agent_role,
                    provider_id, model_id, mode, prompt, status, created_at, started_at,
                    completed_at, updated_at, output_text, error_message, stop_reason,
                    budget_json, metrics_json, metadata_json
                ) VALUES (
                    ?1, ?2, ?3, ?4, ?5, ?6,
                    ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                    ?14, ?15, ?16, ?17, ?18,
                    ?19, ?20, ?21
                )",
                params![
                    run.id,
                    run.session_id,
                    run.parent_execution_id,
                    run.project_id,
                    run.agent_id,
                    run.agent_role,
                    run.provider_id,
                    run.model_id,
                    run.mode,
                    run.prompt,
                    run.status,
                    run.created_at,
                    run.started_at,
                    run.completed_at,
                    run.updated_at,
                    run.output_text,
                    redacted_error,
                    run.stop_reason,
                    run.budget_json,
                    run.metrics_json,
                    run.metadata_json,
                ],
            )
            .context("failed to insert execution run")?;
            Ok(())
        })
    }

    /// Update an execution run only if its current status is NOT already terminal.
    /// Returns `true` if the row was updated, `false` if already terminal (immutable).
    #[allow(clippy::too_many_arguments)]
    pub fn update_execution_run(
        &self,
        id: &str,
        status: &str,
        started_at: Option<&str>,
        completed_at: Option<&str>,
        output_text: &str,
        error_message: Option<&str>,
        stop_reason: Option<&str>,
        metrics_json: &str,
    ) -> Result<bool> {
        let now = Utc::now().to_rfc3339();
        let redacted_error = error_message.map(redact_str);
        self.with_conn(|conn| {
            let changed = conn
                .execute(
                    "UPDATE execution_runs
                     SET status = ?2,
                         started_at = COALESCE(?3, started_at),
                         completed_at = COALESCE(?4, completed_at),
                         updated_at = ?5,
                         output_text = ?6,
                         error_message = COALESCE(?7, error_message),
                         stop_reason = COALESCE(?8, stop_reason),
                         metrics_json = ?9
                     WHERE id = ?1
                       AND status NOT IN ('COMPLETED','FAILED','CANCELLED','TIMED_OUT','BUDGET_EXCEEDED')",
                    params![
                        id,
                        status,
                        started_at,
                        completed_at,
                        now,
                        output_text,
                        redacted_error,
                        stop_reason,
                        metrics_json,
                    ],
                )
                .context("failed to update execution run")?;
            Ok(changed > 0)
        })
    }

    pub fn append_execution_event(&self, event: &PersistedExecutionEvent) -> Result<()> {
        let redacted_payload = redact_json_str(&event.payload_json);
        self.with_conn(|conn| {
            conn.execute(
                "INSERT OR IGNORE INTO execution_events (
                    execution_id, session_id, agent_id, event_type,
                    sequence_number, timestamp, payload_json
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    event.execution_id,
                    event.session_id,
                    event.agent_id,
                    event.event_type,
                    event.sequence_number,
                    event.timestamp,
                    redacted_payload,
                ],
            )
            .context("failed to append execution event")?;
            Ok(())
        })
    }

    pub fn upsert_execution_agent(&self, agent: &PersistedExecutionAgent) -> Result<()> {
        let redacted_error = agent.error_message.as_deref().map(redact_str);
        self.with_conn(|conn| {
            conn.execute(
                "INSERT INTO execution_agents (
                    id, execution_id, parent_agent_id, role, provider_id, model_id,
                    status, started_at, completed_at, output_text, error_message, metrics_json
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                ON CONFLICT(id) DO UPDATE SET
                    status = CASE
                        WHEN execution_agents.status IN ('COMPLETED','FAILED','CANCELLED','TIMED_OUT','BUDGET_EXCEEDED')
                        THEN execution_agents.status
                        ELSE excluded.status
                    END,
                    started_at = COALESCE(excluded.started_at, execution_agents.started_at),
                    completed_at = COALESCE(excluded.completed_at, execution_agents.completed_at),
                    output_text = excluded.output_text,
                    error_message = COALESCE(excluded.error_message, execution_agents.error_message),
                    metrics_json = excluded.metrics_json",
                params![
                    agent.id,
                    agent.execution_id,
                    agent.parent_agent_id,
                    agent.role,
                    agent.provider_id,
                    agent.model_id,
                    agent.status,
                    agent.started_at,
                    agent.completed_at,
                    agent.output_text,
                    redacted_error,
                    agent.metrics_json,
                ],
            )
            .context("failed to upsert execution agent")?;
            Ok(())
        })
    }

    pub fn get_execution_run(&self, id: &str) -> Result<Option<PersistedExecutionRun>> {
        self.with_conn(|conn| {
            conn.query_row(
                "SELECT id, session_id, parent_execution_id, project_id, agent_id, agent_role,
                        provider_id, model_id, mode, prompt, status, created_at, started_at,
                        completed_at, updated_at, output_text, error_message, stop_reason,
                        budget_json, metrics_json, metadata_json
                 FROM execution_runs WHERE id = ?1",
                params![id],
                row_to_run,
            )
            .optional()
            .context("failed to read execution run")
        })
    }

    pub fn list_execution_runs(
        &self,
        session_id: Option<&str>,
        limit: usize,
    ) -> Result<Vec<PersistedExecutionRun>> {
        let cap = limit.clamp(1, 500) as i64;
        self.with_conn(|conn| {
            let mut out = Vec::new();
            if let Some(sid) = session_id {
                let mut stmt = conn.prepare(
                    "SELECT id, session_id, parent_execution_id, project_id, agent_id, agent_role,
                            provider_id, model_id, mode, prompt, status, created_at, started_at,
                            completed_at, updated_at, output_text, error_message, stop_reason,
                            budget_json, metrics_json, metadata_json
                     FROM execution_runs
                     WHERE session_id = ?1
                     ORDER BY created_at DESC
                     LIMIT ?2",
                )?;
                let rows = stmt.query_map(params![sid, cap], row_to_run)?;
                for row in rows {
                    out.push(row?);
                }
            } else {
                let mut stmt = conn.prepare(
                    "SELECT id, session_id, parent_execution_id, project_id, agent_id, agent_role,
                            provider_id, model_id, mode, prompt, status, created_at, started_at,
                            completed_at, updated_at, output_text, error_message, stop_reason,
                            budget_json, metrics_json, metadata_json
                     FROM execution_runs
                     ORDER BY created_at DESC
                     LIMIT ?1",
                )?;
                let rows = stmt.query_map(params![cap], row_to_run)?;
                for row in rows {
                    out.push(row?);
                }
            }
            Ok(out)
        })
    }

    pub fn list_execution_events(
        &self,
        execution_id: &str,
        limit: usize,
    ) -> Result<Vec<PersistedExecutionEvent>> {
        let cap = limit.clamp(1, 1000) as i64;
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT execution_id, session_id, agent_id, event_type,
                        sequence_number, timestamp, payload_json
                 FROM execution_events
                 WHERE execution_id = ?1
                 ORDER BY sequence_number ASC
                 LIMIT ?2",
            )?;
            let rows = stmt.query_map(params![execution_id, cap], |row| {
                Ok(PersistedExecutionEvent {
                    execution_id: row.get(0)?,
                    session_id: row.get(1)?,
                    agent_id: row.get(2)?,
                    event_type: row.get(3)?,
                    sequence_number: row.get(4)?,
                    timestamp: row.get(5)?,
                    payload_json: row.get(6)?,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn list_execution_agents(&self, execution_id: &str) -> Result<Vec<PersistedExecutionAgent>> {
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, execution_id, parent_agent_id, role, provider_id, model_id,
                        status, started_at, completed_at, output_text, error_message, metrics_json
                 FROM execution_agents
                 WHERE execution_id = ?1
                 ORDER BY id ASC",
            )?;
            let rows = stmt.query_map(params![execution_id], |row| {
                Ok(PersistedExecutionAgent {
                    id: row.get(0)?,
                    execution_id: row.get(1)?,
                    parent_agent_id: row.get(2)?,
                    role: row.get(3)?,
                    provider_id: row.get(4)?,
                    model_id: row.get(5)?,
                    status: row.get(6)?,
                    started_at: row.get(7)?,
                    completed_at: row.get(8)?,
                    output_text: row.get(9)?,
                    error_message: row.get(10)?,
                    metrics_json: row.get(11)?,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    pub fn list_execution_sessions(&self, limit: usize) -> Result<Vec<ExecutionSessionSummary>> {
        let cap = limit.clamp(1, 200) as i64;
        self.with_conn(|conn| {
            let mut stmt = conn.prepare(
                "SELECT r.session_id,
                        r.prompt,
                        r.status,
                        r.updated_at,
                        agg.total_count,
                        agg.active_count
                 FROM execution_runs r
                 INNER JOIN (
                     SELECT session_id,
                            MAX(created_at) AS max_created,
                            COUNT(*) AS total_count,
                            SUM(CASE WHEN status NOT IN ('COMPLETED','FAILED','CANCELLED','TIMED_OUT','BUDGET_EXCEEDED') THEN 1 ELSE 0 END) AS active_count
                     FROM execution_runs
                     GROUP BY session_id
                 ) agg ON r.session_id = agg.session_id AND r.created_at = agg.max_created
                 GROUP BY r.session_id
                 ORDER BY r.updated_at DESC
                 LIMIT ?1",
            )?;
            let rows = stmt.query_map(params![cap], |row| {
                Ok(ExecutionSessionSummary {
                    session_id: row.get(0)?,
                    last_prompt: row.get(1)?,
                    last_status: row.get(2)?,
                    last_updated_at: row.get(3)?,
                    execution_count: row.get(4)?,
                    active_count: row.get(5)?,
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        })
    }

    /// Startup reconciliation: transition any non-terminal execution left behind
    /// by a crash, forced close, or restart to terminal `FAILED`, preserving
    /// partial output and refusing to blindly resume destructive tool calls.
    /// Returns the number of reconciled executions.
    pub fn reconcile_stale_executions(&self, reason: &str) -> Result<Vec<String>> {
        let now = Utc::now().to_rfc3339();
        let safe_reason = redact_str(reason);
        self.with_conn(|conn| {
            let tx = conn.unchecked_transaction()?;
            let stale: Vec<(String, String, i64)> = {
                let mut stmt = tx.prepare(
                    "SELECT r.id, r.session_id, COALESCE(MAX(e.sequence_number), 0)
                     FROM execution_runs r
                     LEFT JOIN execution_events e ON e.execution_id = r.id
                     WHERE r.status NOT IN ('COMPLETED','FAILED','CANCELLED','TIMED_OUT','BUDGET_EXCEEDED')
                     GROUP BY r.id, r.session_id",
                )?;
                let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
                let mut list = Vec::new();
                for row in rows {
                    list.push(row?);
                }
                list
            };

            let mut recovered_ids = Vec::with_capacity(stale.len());
            for (exec_id, session_id, last_seq) in stale {
                tx.execute(
                    "UPDATE execution_runs
                     SET status = 'FAILED',
                         completed_at = COALESCE(completed_at, ?2),
                         updated_at = ?2,
                         error_message = COALESCE(error_message, ?3),
                         stop_reason = COALESCE(stop_reason, 'interrupted_restart')
                     WHERE id = ?1",
                    params![exec_id, now, safe_reason],
                )?;
                tx.execute(
                    "UPDATE execution_agents
                     SET status = 'FAILED',
                         completed_at = COALESCE(completed_at, ?2),
                         error_message = COALESCE(error_message, ?3)
                     WHERE execution_id = ?1
                       AND status NOT IN ('COMPLETED','FAILED','CANCELLED','TIMED_OUT','BUDGET_EXCEEDED')",
                    params![exec_id, now, safe_reason],
                )?;
                let payload = serde_json::json!({
                    "reason": safe_reason,
                    "reconciled_on_startup": true,
                    "status": "FAILED"
                })
                .to_string();
                tx.execute(
                    "INSERT OR IGNORE INTO execution_events (
                        execution_id, session_id, agent_id, event_type,
                        sequence_number, timestamp, payload_json
                    ) VALUES (?1, ?2, NULL, 'execution.failed', ?3, ?4, ?5)",
                    params![exec_id, session_id, last_seq + 1, now, payload],
                )?;
                recovered_ids.push(exec_id);
            }
            tx.commit()?;
            Ok(recovered_ids)
        })
    }
}

fn row_to_run(row: &rusqlite::Row<'_>) -> rusqlite::Result<PersistedExecutionRun> {
    Ok(PersistedExecutionRun {
        id: row.get(0)?,
        session_id: row.get(1)?,
        parent_execution_id: row.get(2)?,
        project_id: row.get(3)?,
        agent_id: row.get(4)?,
        agent_role: row.get(5)?,
        provider_id: row.get(6)?,
        model_id: row.get(7)?,
        mode: row.get(8)?,
        prompt: row.get(9)?,
        status: row.get(10)?,
        created_at: row.get(11)?,
        started_at: row.get(12)?,
        completed_at: row.get(13)?,
        updated_at: row.get(14)?,
        output_text: row.get(15)?,
        error_message: row.get(16)?,
        stop_reason: row.get(17)?,
        budget_json: row.get(18)?,
        metrics_json: row.get(19)?,
        metadata_json: row.get(20)?,
    })
}

fn redact_str(input: &str) -> String {
    redact_secrets(input).0
}

fn redact_json_str(raw: &str) -> String {
    if let Ok(mut value) = serde_json::from_str::<Value>(raw) {
        redact_json_value(&mut value);
        serde_json::to_string(&value).unwrap_or_else(|_| "{}".to_string())
    } else {
        redact_str(raw)
    }
}

fn redact_json_value(val: &mut Value) {
    match val {
        Value::String(s) => {
            let (clean, changed) = redact_secrets(s);
            if changed {
                *s = clean;
            }
        }
        Value::Array(items) => {
            for item in items {
                redact_json_value(item);
            }
        }
        Value::Object(map) => {
            for (k, v) in map.iter_mut() {
                let lower = k.to_ascii_lowercase();
                if lower.contains("authorization")
                    || lower.contains("api_key")
                    || lower.contains("apikey")
                    || lower.contains("secret")
                    || lower.contains("password")
                {
                    *v = Value::String("[REDACTED]".to_string());
                } else {
                    redact_json_value(v);
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schema_v3_persists_executions_events_and_reconciles_stale_runs() {
        let engine = AlphaMemoryEngine::open_in_memory().unwrap();
        let now = Utc::now().to_rfc3339();
        let run = PersistedExecutionRun {
            id: "exec-1".to_string(),
            session_id: "sess-1".to_string(),
            parent_execution_id: None,
            project_id: None,
            agent_id: Some("root".to_string()),
            agent_role: Some("planner".to_string()),
            provider_id: Some("openai".to_string()),
            model_id: Some("gpt-5".to_string()),
            mode: "assist".to_string(),
            prompt: "hello".to_string(),
            status: "RUNNING".to_string(),
            created_at: now.clone(),
            started_at: Some(now.clone()),
            completed_at: None,
            updated_at: now.clone(),
            output_text: "partial answer".to_string(),
            error_message: None,
            stop_reason: None,
            budget_json: "{}".to_string(),
            metrics_json: "{}".to_string(),
            metadata_json: "{}".to_string(),
        };
        engine.insert_execution_run(&run).unwrap();
        engine
            .append_execution_event(&PersistedExecutionEvent {
                execution_id: "exec-1".to_string(),
                session_id: "sess-1".to_string(),
                agent_id: Some("root".to_string()),
                event_type: "execution.model.requested".to_string(),
                sequence_number: 1,
                timestamp: now.clone(),
                payload_json: r#"{"authorization":"Bearer sk-should-redact","ok":true}"#.to_string(),
            })
            .unwrap();

        let events = engine.list_execution_events("exec-1", 50).unwrap();
        assert_eq!(events.len(), 1);
        assert!(!events[0].payload_json.contains("sk-should-redact"));
        assert!(events[0].payload_json.contains("[REDACTED]"));

        // Reconcile converts stale RUNNING -> terminal FAILED preserving partial output.
        let recovered = engine
            .reconcile_stale_executions("app restarted")
            .unwrap();
        assert_eq!(recovered, vec!["exec-1".to_string()]);
        let after = engine.get_execution_run("exec-1").unwrap().unwrap();
        assert_eq!(after.status, "FAILED");
        assert_eq!(after.output_text, "partial answer");
        assert!(after.completed_at.is_some());

        // Terminal state must be immutable.
        let updated = engine
            .update_execution_run(
                "exec-1",
                "COMPLETED",
                None,
                Some(&now),
                "overwrite",
                None,
                None,
                "{}",
            )
            .unwrap();
        assert!(!updated);
        let unchanged = engine.get_execution_run("exec-1").unwrap().unwrap();
        assert_eq!(unchanged.status, "FAILED");
        assert_eq!(unchanged.output_text, "partial answer");
    }
}
