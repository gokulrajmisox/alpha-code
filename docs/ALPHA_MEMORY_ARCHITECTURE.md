# ALPHA MEMORY — Local-First Vector Intelligence Architecture

**Crate:** `crates/alpha-memory` (`#![forbid(unsafe_code)]`)  
**Storage path:** `<ALPHA_HOME>/memory/alpha-memory.db`  
**Schema version:** `v2` (WAL + `foreign_keys=ON` + FTS5 + `schema_migrations`)

---

## 1. Storage Engine Selection

| Option Evaluated | Windows `gnullvm` Compatibility | Rust Integration | Hybrid Search | Operational Complexity | Decision |
|---|---|---|---|---|---|
| **SQLite (`rusqlite` bundled + FTS5 + exact normalized `f32` BLOB vectors)** | Excellent (zero external DLLs, pure bundled C) | Already used in `alpha-base` | Native FTS5 BM25 + exact cosine similarity + RRF fusion | Minimal single-file DB, `VACUUM INTO` backup | **Selected** |
| LanceDB | Heavy Arrow/DataFusion stack; PE/COFF export risk | High compile-time footprint | Vector + FTS | High disk/build complexity on ordinary laptops | Deferred behind `VectorIndex` trait |
| Qdrant embedded/local | External service or heavy RocksDB/Tonic stack | Complex lifecycle | Strong | High RAM/deployment overhead | Not selected |
| `sqlite-vec` C extension | Dynamic/static C extension linking complexity on Windows `gnullvm` | Extra build wiring | Strong | Medium-High | Future optional `VectorIndex` adapter |

> **Compatibility note:** Existing `alpha-base` Jev recall (`docs/MEMORY_ARCHITECTURE.md`) and `~/.alpha/memory/*.json` stores remain untouched. `AlphaMemoryEngine::import_legacy_json` provides read-only import into SQLite without deleting legacy files.

---

## 2. Logical Architecture

```mermaid
flowchart TB
  REPO["Local Repository"] --> DISC["Discovery & GitignoreMatcher"]
  DISC --> PRIV["Privacy & Secret Redactor"]
  PRIV --> CHUNK["Language-Aware Chunker"]
  CHUNK --> GRAPH["Lightweight Knowledge Graph Extractor"]
  CHUNK --> EMB["EmbeddingProvider (Ollama / OpenAI-compatible / LexicalOnly)"]
  CHUNK --> SQLITE[("alpha-memory.db (SQLite WAL)")]
  GRAPH --> SQLITE
  EMB --> VEC[("memory_vectors (strict model_id + dims)")]
  VEC --> SQLITE
  SQLITE --> FTS["SQLite FTS5 BM25"]
  SQLITE --> EXV["ExactSqliteVectorIndex"]
  FTS --> RRF["Hybrid Retrieval (RRF k=60 + filters)"]
  EXV --> RRF
  GRAPH --> RRF
  RRF --> CTX["Budget-Aware Context Assembler"]
```

---

## 3. SQLite Schema (`v2`)

- `schema_migrations(version, applied_at, description)` — forward-only migration guard; rejects newer DB schemas safely.
- `projects(id, name, root_path, repo_revision, languages_json, frameworks_json, last_indexed_at, settings_json)`
- `collections(id, project_id, name, category, embedding_provider, embedding_model, embedding_dims, status, created_at, updated_at)`
- `memory_items(...)` — all 5 categories (`project`, `semantic`, `episodic`, `agent`, `preference`), `scope` (`project`, `global`, `agent`), `agent_id`, `source_path`, `symbol_name`, `language`, `line_start`, `line_end`, `repo_revision`, `content_hash`, `chunk_type`, `trust`, `user_approved`, `active`, `redacted`.
- `memory_fts` — SQLite **FTS5** virtual table (`porter unicode61`).
- `memory_vectors(memory_id, collection_id, model_id, dimensions, vector_blob, l2_norm, created_at)` — L2-normalized little-endian `f32` BLOBs. Mixing incompatible dimensions inside a collection is rejected at write time and skipped safely at query time.
- `indexed_files(project_id, rel_path, content_hash, size_bytes, language, last_modified_ms, chunk_count, indexed_at)` — drives incremental sync and deletion cleanup.
- `knowledge_nodes` & `knowledge_edges` — lightweight code/task/agent/decision graph (`contains_module`, `contains_symbol`, `imports`, `exposes_api`, `owns_task`, `modifies_file`).
- `indexing_jobs` — persisted progress (`total_files`, `processed_files`, `chunks_written`, `chunks_skipped`, `failed_files`, `last_file`, `status`, `cancel_requested`).
- `exclusion_rules` & `privacy_settings`.

---

## 4. Security Boundaries & Failure Modes

- **Zero fabricated embeddings:** `LexicalOnlyProvider` returns `EmbeddingError::Disabled` and never synthesizes fake vectors; search degrades honestly to FTS5 + graph mode with explicit warnings.
- **Dimension isolation:** `store_vector` rejects mismatched dimensions in a collection; `plan_collection_reembed` produces an explicit migration plan when models or dimensions change.
- **Secret exclusion & redaction:** `.env*`, `*.pem`, `*.key`, `*.p12`, `*.pfx`, `id_rsa*`, `id_ed25519*`, `credentials.json`, `desktop-secrets.env`, `.git`, `node_modules`, `target`, `dist`, binaries, and `.gitignore` rules are excluded. Secret patterns (`sk-`, `ghp_`, `AIza`, `AKIA`, `Bearer`, `PRIVATE KEY`, `*_API_KEY=...`) are redacted before storage/embedding.
- **Agent isolation:** Private `MemoryScope::Agent` records are readable/deletable only when `requesting_agent_id == owner`.
- **Preference consent:** `MemoryCategory::Preference` requires `user_approved == true` when `store_preferences_explicit_only` is enabled (default `true`).
- **Backup & recovery:** `backup_database` uses SQLite `VACUUM INTO` and runs `PRAGMA integrity_check` on the backup; `restore_from_backup` validates schema version and integrity before atomic replacement.

---

## 5. Module Map

| File | Responsibility |
|---|---|
| `crates/alpha-memory/src/types.rs` | Data contracts & DTOs |
| `crates/alpha-memory/src/schema.rs` | WAL config, v1/v2 migrations, FTS5 check, integrity check, `VACUUM INTO` backup/restore |
| `crates/alpha-memory/src/privacy.rs` | Exclusions, `.gitignore` matcher, secret detection/redaction, remote-embedding guard |
| `crates/alpha-memory/src/chunker.rs` | Language-aware semantic chunker (Rust, TS/JS, Python, Go, Java, C/C++, MD, TOML, SQL, etc.) |
| `crates/alpha-memory/src/embeddings.rs` | `EmbeddingProvider`, Ollama, OpenAI-compatible, `LexicalOnlyProvider`, validation, re-embed planner |
| `crates/alpha-memory/src/graph.rs` | Lightweight AST/regex knowledge graph extraction |
| `crates/alpha-memory/src/ingest.rs` | Incremental discovery, indexing jobs, cancellation, deletion cleanup |
| `crates/alpha-memory/src/retrieval.rs` | `VectorIndex` trait, `ExactSqliteVectorIndex`, FTS5 sanitizer, RRF hybrid fusion, grounded citations |
| `crates/alpha-memory/src/context.rs` | Token-budgeted, deduplicated context assembly for agents |
| `crates/alpha-memory/src/store.rs` | `AlphaMemoryEngine` thread-safe façade & legacy JSON import |
| `desktop/src-tauri/src/memory_commands.rs` | Tauri IPC bridge |
| `desktop/src/pages/MemoryPage.tsx` | Memory management UI |
