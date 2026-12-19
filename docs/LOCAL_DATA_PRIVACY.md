# Local Data, Privacy & Security Controls

ALPHA CODE follows a **local-first, fail-closed** privacy posture across ALPHA MEMORY, ALPHA VISION 2.0, and the Project → Product engine.

---

## 1. Where Data Lives (`ALPHA_HOME`)

| Path | Contents | Engine |
|---|---|---|
| `<ALPHA_HOME>/memory/alpha-memory.db` | Indexed chunks, FTS5 index, normalized vectors, knowledge graph, jobs, exclusions, privacy settings | `alpha-memory` (SQLite WAL) |
| `<ALPHA_HOME>/product/<project_id>.json` | Discovery reports, provenance-tagged definition/architecture, roadmap, 10-gate evidence, generated doc drafts | `alpha-product` (atomic JSON) |
| `<ALPHA_HOME>/desktop-providers.json` | Provider descriptors & custom OpenAI-compatible URLs (**no API keys**) | `desktop/src-tauri` |
| `<ALPHA_HOME>/desktop-agent-profiles.json` | Agent role profiles (`api_key_ref` env names only, rejects `sk-` / `>64` chars) | `desktop/src-tauri` |
| `<ALPHA_HOME>/desktop-comm-log.json` | Secret-redacted inter-agent delivery metadata | `desktop/src-tauri` |
| OS Credential Vault (Windows CredMan / macOS Keychain / Linux Secret Service) | Provider API keys (`keyring` crate, write-only from UI) | `desktop/src-tauri/src/secret_store.rs` |
| In-memory bounded buffers only | ALPHA VISION captured frames & 24-entry frame metadata ring (no silent disk retention) | `alpha-vision` |

---

## 2. Hard Privacy & Security Guarantees

1. **Remote embeddings blocked by default:** `PrivacySettings::default()` sets `local_only = true` and `allow_remote_embeddings = false`. Non-loopback endpoints are rejected with `EmbeddingError::PrivacyBlocked` unless the user explicitly opts out.
2. **Secret exclusion before chunking/embedding:** `.env`, `.env.*`, `*.pem`, `*.key`, `*.p12`, `*.pfx`, `id_rsa*`, `id_ed25519*`, `*.kdbx`, `credentials.json`, `desktop-secrets.env`, `.git`, `node_modules`, `target`, `dist`, binaries, archives, and `.gitignore` matches are skipped.
3. **Secret redaction inside source text:** Regex redaction replaces private key blocks, `Bearer` tokens, key/value secrets (`API_KEY`, `SECRET_KEY`, `ACCESS_TOKEN`, `PASSWORD`, etc.), and known prefixes (`sk-`, `ghp_`, `gho_`, `github_pat_`, `AIza`, `AKIA`, `xox*`, `fgd_`, `fga_`) before SQLite storage or embedding.
4. **Explicit preference memory consent:** `store_preferences_explicit_only` defaults to `true`; storing a preference without `user_approved = true` is rejected.
5. **Project & agent isolation:** `MemoryScope::Agent` items enforce `requesting_agent_id == owner` for read, search, and delete operations. Searches scoped to a `project_id` never leak other projects' items or vectors.
6. **Non-bypassable desktop safety:** `SafetyController` requires unforgeable `PhysicalApprovalToken` confirmation for `Critical` actions (including credential managers, destructive shell commands, and release-publishing commands) regardless of `PermissionProfile`.
7. **Human-gated releases:** `ReleaseReadinessReport::requires_human_approval` is unconditionally `true`.
8. **Zero plaintext secrets in logs or UI:** `logger::redact_secrets` scrubs logs, activity events, and task tails.

---

## 3. Data Deletion, Backup & Integrity

- Deleting an indexed project in `MemoryPage` cascades across `memory_items`, `memory_fts`, `memory_vectors`, `indexed_files`, `knowledge_nodes`, and `knowledge_edges` without modifying repository files on disk.
- Backups use SQLite `VACUUM INTO` followed by `PRAGMA integrity_check`. Restores verify SQLite integrity and schema version compatibility before atomic swap and stale WAL/SHM cleanup.
