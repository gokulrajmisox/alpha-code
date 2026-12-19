use anyhow::{Context, Result, bail};
use chrono::Utc;
use rusqlite::{Connection, params};
use std::fs;
use std::path::Path;

pub const SCHEMA_VERSION: u32 = 4;

pub fn configure_connection(conn: &Connection) -> Result<()> {
    conn.busy_timeout(std::time::Duration::from_secs(10))?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA foreign_keys = ON;
         PRAGMA temp_store = MEMORY;",
    )
    .context("failed to configure SQLite pragmas")?;
    Ok(())
}

pub fn apply_migrations(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_at TEXT NOT NULL,
            description TEXT NOT NULL
        );",
    )?;

    let current: u32 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )
        .unwrap_or(0);

    if current > SCHEMA_VERSION {
        bail!(
            "ALPHA MEMORY database schema version ({current}) is newer than supported version ({SCHEMA_VERSION})"
        );
    }

    if current < 1 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS projects (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                root_path TEXT NOT NULL UNIQUE,
                repo_revision TEXT,
                languages_json TEXT NOT NULL DEFAULT '[]',
                frameworks_json TEXT NOT NULL DEFAULT '[]',
                last_indexed_at TEXT,
                settings_json TEXT NOT NULL DEFAULT '{}'
            );

            CREATE TABLE IF NOT EXISTS collections (
                id TEXT PRIMARY KEY,
                project_id TEXT REFERENCES projects(id) ON DELETE CASCADE,
                name TEXT NOT NULL,
                category TEXT NOT NULL,
                embedding_provider TEXT NOT NULL DEFAULT 'lexical_only',
                embedding_model TEXT NOT NULL DEFAULT 'none',
                embedding_dims INTEGER,
                status TEXT NOT NULL DEFAULT 'ready',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS memory_items (
                id TEXT PRIMARY KEY,
                project_id TEXT REFERENCES projects(id) ON DELETE CASCADE,
                collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
                category TEXT NOT NULL,
                scope TEXT NOT NULL,
                agent_id TEXT,
                agent_role TEXT,
                title TEXT NOT NULL,
                content TEXT NOT NULL,
                source_path TEXT,
                symbol_name TEXT,
                language TEXT,
                line_start INTEGER,
                line_end INTEGER,
                repo_revision TEXT,
                content_hash TEXT NOT NULL,
                chunk_type TEXT NOT NULL DEFAULT 'note',
                metadata_json TEXT NOT NULL DEFAULT '{}',
                trust TEXT NOT NULL DEFAULT 'medium',
                user_approved INTEGER NOT NULL DEFAULT 0,
                active INTEGER NOT NULL DEFAULT 1,
                superseded_by TEXT,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                access_count INTEGER NOT NULL DEFAULT 0,
                redacted INTEGER NOT NULL DEFAULT 0
            );

            CREATE INDEX IF NOT EXISTS idx_memory_items_project ON memory_items(project_id, active);
            CREATE INDEX IF NOT EXISTS idx_memory_items_category ON memory_items(category, scope, active);
            CREATE INDEX IF NOT EXISTS idx_memory_items_path ON memory_items(project_id, source_path);
            CREATE INDEX IF NOT EXISTS idx_memory_items_hash ON memory_items(project_id, content_hash);
            CREATE INDEX IF NOT EXISTS idx_memory_items_agent ON memory_items(agent_id, active);

            CREATE VIRTUAL TABLE IF NOT EXISTS memory_fts USING fts5(
                memory_id UNINDEXED,
                title,
                content,
                source_path,
                symbol_name,
                category UNINDEXED,
                tokenize = 'porter unicode61'
            );

            CREATE TABLE IF NOT EXISTS memory_vectors (
                memory_id TEXT PRIMARY KEY REFERENCES memory_items(id) ON DELETE CASCADE,
                collection_id TEXT NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
                model_id TEXT NOT NULL,
                dimensions INTEGER NOT NULL,
                vector_blob BLOB NOT NULL,
                l2_norm REAL NOT NULL,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_memory_vectors_space ON memory_vectors(collection_id, model_id, dimensions);

            CREATE TABLE IF NOT EXISTS indexed_files (
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                rel_path TEXT NOT NULL,
                content_hash TEXT NOT NULL,
                size_bytes INTEGER NOT NULL,
                language TEXT,
                last_modified_ms INTEGER NOT NULL,
                chunk_count INTEGER NOT NULL,
                indexed_at TEXT NOT NULL,
                PRIMARY KEY (project_id, rel_path)
            );

            CREATE TABLE IF NOT EXISTS exclusion_rules (
                id TEXT PRIMARY KEY,
                project_id TEXT REFERENCES projects(id) ON DELETE CASCADE,
                pattern TEXT NOT NULL,
                reason TEXT NOT NULL,
                built_in INTEGER NOT NULL DEFAULT 0
            );

            CREATE TABLE IF NOT EXISTS privacy_settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                local_only INTEGER NOT NULL DEFAULT 1,
                allow_remote_embeddings INTEGER NOT NULL DEFAULT 0,
                store_episodic INTEGER NOT NULL DEFAULT 1,
                store_preferences_explicit_only INTEGER NOT NULL DEFAULT 1,
                max_storage_mb INTEGER NOT NULL DEFAULT 1024,
                retention_days INTEGER NOT NULL DEFAULT 90,
                redact_secrets INTEGER NOT NULL DEFAULT 1,
                max_concurrent_workers INTEGER NOT NULL DEFAULT 2
            );

            INSERT OR IGNORE INTO privacy_settings (id) VALUES (1);",
        )
        .context("failed applying ALPHA MEMORY schema v1")?;
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at, description) VALUES (?1, ?2, ?3)",
            params![1, Utc::now().to_rfc3339(), "Initial SQLite WAL + FTS5 + vector tables"],
        )?;
        tx.commit()?;
    }

    if current < 2 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS knowledge_nodes (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                kind TEXT NOT NULL,
                name TEXT NOT NULL,
                path TEXT,
                symbol TEXT,
                metadata_json TEXT NOT NULL DEFAULT '{}',
                updated_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_knowledge_nodes_project ON knowledge_nodes(project_id, kind);
            CREATE INDEX IF NOT EXISTS idx_knowledge_nodes_name ON knowledge_nodes(project_id, name);

            CREATE TABLE IF NOT EXISTS knowledge_edges (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                from_node TEXT NOT NULL REFERENCES knowledge_nodes(id) ON DELETE CASCADE,
                to_node TEXT NOT NULL REFERENCES knowledge_nodes(id) ON DELETE CASCADE,
                relation TEXT NOT NULL,
                weight REAL NOT NULL DEFAULT 1.0,
                evidence_path TEXT,
                evidence_line INTEGER,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_knowledge_edges_project ON knowledge_edges(project_id, relation);
            CREATE INDEX IF NOT EXISTS idx_knowledge_edges_from ON knowledge_edges(from_node);
            CREATE INDEX IF NOT EXISTS idx_knowledge_edges_to ON knowledge_edges(to_node);

            CREATE TABLE IF NOT EXISTS indexing_jobs (
                id TEXT PRIMARY KEY,
                project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
                status TEXT NOT NULL,
                total_files INTEGER NOT NULL DEFAULT 0,
                processed_files INTEGER NOT NULL DEFAULT 0,
                chunks_written INTEGER NOT NULL DEFAULT 0,
                chunks_skipped INTEGER NOT NULL DEFAULT 0,
                failed_files INTEGER NOT NULL DEFAULT 0,
                last_file TEXT,
                started_at TEXT NOT NULL,
                finished_at TEXT,
                error TEXT,
                cancel_requested INTEGER NOT NULL DEFAULT 0
            );

            CREATE INDEX IF NOT EXISTS idx_indexing_jobs_project ON indexing_jobs(project_id, started_at);",
        )
        .context("failed applying ALPHA MEMORY schema v2")?;
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at, description) VALUES (?1, ?2, ?3)",
            params![2, Utc::now().to_rfc3339(), "Knowledge graph nodes/edges and recoverable indexing jobs"],
        )?;
        tx.commit()?;
    }

    if current < 3 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS execution_runs (
                id TEXT PRIMARY KEY,
                session_id TEXT NOT NULL,
                parent_execution_id TEXT,
                project_id TEXT,
                agent_id TEXT,
                agent_role TEXT,
                provider_id TEXT,
                model_id TEXT,
                mode TEXT NOT NULL,
                prompt TEXT NOT NULL,
                status TEXT NOT NULL,
                created_at TEXT NOT NULL,
                started_at TEXT,
                completed_at TEXT,
                updated_at TEXT NOT NULL,
                output_text TEXT NOT NULL DEFAULT '',
                error_message TEXT,
                stop_reason TEXT,
                budget_json TEXT NOT NULL,
                metrics_json TEXT NOT NULL,
                metadata_json TEXT NOT NULL DEFAULT '{}'
            );

            CREATE INDEX IF NOT EXISTS idx_execution_runs_session ON execution_runs(session_id, created_at DESC);
            CREATE INDEX IF NOT EXISTS idx_execution_runs_status ON execution_runs(status, updated_at DESC);

            CREATE TABLE IF NOT EXISTS execution_events (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                execution_id TEXT NOT NULL REFERENCES execution_runs(id) ON DELETE CASCADE,
                session_id TEXT NOT NULL,
                agent_id TEXT,
                event_type TEXT NOT NULL,
                sequence_number INTEGER NOT NULL,
                timestamp TEXT NOT NULL,
                payload_json TEXT NOT NULL,
                UNIQUE(execution_id, sequence_number)
            );

            CREATE INDEX IF NOT EXISTS idx_execution_events_exec ON execution_events(execution_id, sequence_number ASC);
            CREATE INDEX IF NOT EXISTS idx_execution_events_session ON execution_events(session_id, id DESC);

            CREATE TABLE IF NOT EXISTS execution_agents (
                id TEXT PRIMARY KEY,
                execution_id TEXT NOT NULL REFERENCES execution_runs(id) ON DELETE CASCADE,
                parent_agent_id TEXT,
                role TEXT NOT NULL,
                provider_id TEXT NOT NULL,
                model_id TEXT NOT NULL,
                status TEXT NOT NULL,
                started_at TEXT,
                completed_at TEXT,
                output_text TEXT NOT NULL DEFAULT '',
                error_message TEXT,
                metrics_json TEXT NOT NULL DEFAULT '{}'
            );

            CREATE INDEX IF NOT EXISTS idx_execution_agents_exec ON execution_agents(execution_id, id ASC);",
        )
        .context("failed applying ALPHA MEMORY schema v3 (agent harness executions)")?;
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at, description) VALUES (?1, ?2, ?3)",
            params![3, Utc::now().to_rfc3339(), "Deterministic agent harness execution runs, events, and child agents"],
        )?;
        tx.commit()?;
    }

    if current < 4 {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS conversations (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                project_id TEXT,
                provider_id TEXT,
                model_id TEXT,
                archived INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                last_message_at TEXT,
                metadata_json TEXT NOT NULL DEFAULT '{}'
            );

            CREATE INDEX IF NOT EXISTS idx_conversations_updated ON conversations(updated_at DESC);
            CREATE INDEX IF NOT EXISTS idx_conversations_archived ON conversations(archived, updated_at DESC);

            CREATE TABLE IF NOT EXISTS conversation_messages (
                id TEXT PRIMARY KEY,
                conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
                execution_id TEXT,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                provider_id TEXT,
                model_id TEXT,
                status TEXT NOT NULL DEFAULT 'COMPLETED',
                error_message TEXT,
                seq INTEGER NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                metadata_json TEXT NOT NULL DEFAULT '{}',
                UNIQUE(conversation_id, seq)
            );

            CREATE INDEX IF NOT EXISTS idx_conv_messages_conv_seq ON conversation_messages(conversation_id, seq ASC);
            CREATE INDEX IF NOT EXISTS idx_conv_messages_exec ON conversation_messages(execution_id);

            -- Non-destructive backfill of existing execution_runs into independent conversations.
            INSERT OR IGNORE INTO conversations (
                id, title, project_id, provider_id, model_id, archived,
                created_at, updated_at, last_message_at, metadata_json
            )
            SELECT
                r.session_id,
                CASE
                    WHEN LENGTH(TRIM(r.prompt)) > 56 THEN SUBSTR(TRIM(r.prompt), 1, 56) || 'â€¦'
                    WHEN LENGTH(TRIM(r.prompt)) > 0 THEN TRIM(r.prompt)
                    ELSE 'New chat'
                END,
                r.project_id,
                r.provider_id,
                r.model_id,
                0,
                agg.min_created,
                agg.max_updated,
                agg.max_updated,
                '{}'
            FROM execution_runs r
            INNER JOIN (
                SELECT session_id, MIN(created_at) AS min_created, MAX(updated_at) AS max_updated
                FROM execution_runs
                GROUP BY session_id
            ) agg ON r.session_id = agg.session_id AND r.created_at = agg.min_created
            GROUP BY r.session_id;",
        )
        .context("failed applying ALPHA MEMORY schema v4 (conversations)")?;

        // Backfill user + assistant messages deterministically with unique sequence numbers.
        {
            let mut stmt = tx.prepare(
                "SELECT id, session_id, prompt, output_text, provider_id, model_id,
                        status, error_message, created_at, updated_at
                 FROM execution_runs
                 ORDER BY session_id ASC, created_at ASC, id ASC",
            )?;
            let rows = stmt
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, Option<String>>(4)?,
                        row.get::<_, Option<String>>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, Option<String>>(7)?,
                        row.get::<_, String>(8)?,
                        row.get::<_, String>(9)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;

            let mut seq_by_conv: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
            for (run_id, sid, prompt, output, pid, mid, status, err, created_at, updated_at) in rows {
                let entry = seq_by_conv.entry(sid.clone()).or_insert(0);
                *entry += 1;
                let u_seq = *entry;
                tx.execute(
                    "INSERT OR IGNORE INTO conversation_messages (
                        id, conversation_id, execution_id, role, content, provider_id,
                        model_id, status, error_message, seq, created_at, updated_at, metadata_json
                    ) VALUES (?1, ?2, ?3, 'user', ?4, ?5, ?6, 'COMPLETED', NULL, ?7, ?8, ?8, '{}')",
                    params![format!("msg-u-{run_id}"), sid, run_id, prompt, pid, mid, u_seq, created_at],
                )?;
                *entry += 1;
                let a_seq = *entry;
                tx.execute(
                    "INSERT OR IGNORE INTO conversation_messages (
                        id, conversation_id, execution_id, role, content, provider_id,
                        model_id, status, error_message, seq, created_at, updated_at, metadata_json
                    ) VALUES (?1, ?2, ?3, 'assistant', ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, '{}')",
                    params![
                        format!("msg-a-{run_id}"),
                        sid,
                        run_id,
                        output,
                        pid,
                        mid,
                        status,
                        err,
                        a_seq,
                        created_at,
                        updated_at
                    ],
                )?;
            }
        }

        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at, description) VALUES (?1, ?2, ?3)",
            params![4, Utc::now().to_rfc3339(), "Independent conversations and ordered conversation messages"],
        )?;
        tx.commit()?;
    }

    Ok(())
}

pub fn current_schema_version(conn: &Connection) -> u32 {
    conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )
    .unwrap_or(0)
}

pub fn run_integrity_check(conn: &Connection) -> bool {
    conn.query_row("PRAGMA integrity_check", [], |row| {
        let s: String = row.get(0)?;
        Ok(s)
    })
    .map(|s| s.eq_ignore_ascii_case("ok"))
    .unwrap_or(false)
}

pub fn check_fts5_available(conn: &Connection) -> bool {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'memory_fts'",
        [],
        |row| row.get::<_, i64>(0),
    )
    .map(|c| c > 0)
    .unwrap_or(false)
}

/// Create a consistent SQLite backup using `VACUUM INTO` (safe while WAL is active).
pub fn backup_database(conn: &Connection, dest_path: &Path) -> Result<u64> {
    if let Some(parent) = dest_path.parent() {
        fs::create_dir_all(parent)?;
    }
    if dest_path.exists() {
        fs::remove_file(dest_path)?;
    }
    let escaped = dest_path.to_string_lossy().replace('\'', "''");
    conn.execute_batch(&format!("VACUUM INTO '{escaped}';"))
        .with_context(|| format!("VACUUM INTO failed for {}", dest_path.display()))?;
    let verify_conn = Connection::open(dest_path)?;
    if !run_integrity_check(&verify_conn) {
        bail!("backup integrity verification failed for {}", dest_path.display());
    }
    Ok(fs::metadata(dest_path)?.len())
}

/// Validate a backup file before restoring over the active DB path.
pub fn validate_backup_file(backup_path: &Path) -> Result<u32> {
    if !backup_path.is_file() {
        bail!("backup file does not exist: {}", backup_path.display());
    }
    let conn = Connection::open(backup_path)
        .with_context(|| format!("failed to open backup {}", backup_path.display()))?;
    if !run_integrity_check(&conn) {
        bail!("backup failed SQLite integrity check");
    }
    let version = current_schema_version(&conn);
    if version == 0 || version > SCHEMA_VERSION {
        bail!("incompatible backup schema version: {version}");
    }
    Ok(version)
}
