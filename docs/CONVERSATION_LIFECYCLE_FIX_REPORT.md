# Conversation Lifecycle & Isolation Fix Report

**Status:** Repaired and verified via SQLite unit/migration tests, mid-stream race testing, sidebar DOM verification, and full process restart persistence tests against `alpha-code-desktop.exe`.

## 1. Root Causes Fixed (Bug B)

1. **No authoritative conversation tables:** SQLite schema v3 stored only `execution_runs` and lacked dedicated `conversations` and `conversation_messages` tables. Clicking **New conversation** only mutated `localStorage`, so empty chats disappeared on reload and chats were not first-class persisted entities.
2. **Duplicate/missing session summaries:** `list_execution_sessions` dropped 0-message conversations and could emit duplicate rows when timestamps tied.
3. **Missing Conversation Sidebar & hidden New Chat control:** `AppShell.tsx` had no persisted conversation list/search/rename/archive/delete UI, and `HomePage.tsx` hid the New Chat button when no sessions were present.
4. **Missing async race guards:** `app-store.tsx` lacked request-generation and active-conversation guards around `getConversationMessages` fetches and `alpha://execution-event` streaming updates, risking stale async responses or inactive streams polluting the active view.

## 2. Changes Implemented

### Database & Memory Crate (`crates/alpha-memory`)
- **`crates/alpha-memory/src/schema.rs`**: Bumped `SCHEMA_VERSION` from `3` to `4`, added `conversations` and `conversation_messages` tables (`ON DELETE CASCADE`, `UNIQUE(conversation_id, seq)`) plus indexes, and added idempotent non-destructive backfill of existing `execution_runs` using deterministic `msg-u-{run_id}` / `msg-a-{run_id}` IDs.
- **`crates/alpha-memory/src/store.rs`**: Automatically creates a verified `VACUUM INTO` backup (`alpha-memory.db.v{prev_ver}.bak`) before migrating an existing on-disk database.
- **`crates/alpha-memory/src/conversations.rs`**: Implemented full CRUD, `ensure_conversation`, `search_conversations`, ordered message insertion/updates, `update_assistant_message_for_execution`, `generate_title_from_prompt`, and unit tests.
- **`crates/alpha-memory/src/executions.rs`**: Fixed duplicate rows in `list_execution_sessions` via `GROUP BY r.session_id`.
- **`crates/alpha-memory/src/lib.rs`**: Exported `conversations` module and record types.

### Backend (Rust / Tauri)
- **`desktop/src-tauri/src/execution_harness.rs`**:
  - `register_execution` calls `ensure_conversation`, inserts the user message (`COMPLETED`) and assistant placeholder (`QUEUED`), and emits structured `conversation_op` logs.
  - `finalize_terminal` updates the assistant message row to its terminal content/status/error (`update_assistant_message_for_execution`) and logs `conversation_op`.
- **`desktop/src-tauri/src/lib.rs`**: Added and registered 11 conversation IPC commands:
  `create_conversation`, `list_conversations`, `get_conversation`, `rename_conversation`, `archive_conversation`, `delete_conversation`, `set_active_conversation`, `add_conversation_message`, `update_conversation_message`, `get_conversation_messages`, `search_conversations`.

### Frontend (React / TypeScript)
- **`desktop/src/lib/types.ts` & `desktop/src/lib/ipc.ts`**: Added `ConversationRecord`, `ConversationMessageRecord`, and typed IPC wrappers.
- **`desktop/src/lib/app-store.tsx`**:
  - Replaced `localStorage`-only session switching with DB-backed `conversations`, `activeConversationId`, `activeConversation`, `activeMessages`, `createNewChat`, `selectConversation`, `renameConversation`, `archiveConversation`, `deleteConversation`, `searchConversations`, and `setProviderModel`.
  - Added `convLoadGenRef` and `activeConversationIdRef` guards so stale `getConversationMessages` responses cannot overwrite a newly selected conversation.
  - Scoped `alpha://execution-event` updates for `activeMessages` strictly to `ev.session_id === activeConversationIdRef.current`, refreshing conversation list metadata on terminal events without touching inactive message arrays.
  - Hydrates `active_conversation_id` cleanly on startup from backend settings / existing DB records.
- **`desktop/src/components/shell/AppShell.tsx`**:
  - Added a monochrome **Chats** sidebar section inside the left rail (open by default, collapsible via `Ctrl+B` with persisted preference) supporting New Chat, live search, active state, inline rename, archive, and delete confirmation with honest empty/loading/error states.
- **`desktop/src/pages/HomePage.tsx`**:
  - Added an always-visible **New chat** button that immediately creates a SQLite conversation row, clears prompt/attachments/submitting state, preserves per-provider model selections, and focuses the composer.
  - Renders `ExecutionPanel` keyed by `activeConversationId` plus persisted `orphanMessages` from SQLite so older chats beyond the 150-run in-memory slice remain viewable.
  - Fixed redundant active-chat title display next to the identical chip in the top 3 quick-switcher pills.

## 3. Verification Summary

- **`alpha-memory` tests (`3/3 passed`):**
  - `conversation_crud_isolation_search_and_cascade_delete` — PASS
  - `v3_to_v4_migration_preserves_existing_runs_and_backs_up` — PASS
  - `schema_v3_persists_executions_events_and_reconciles_stale_runs` — PASS
- **Isolated E2E (`suite_provider_chat_e2e.mjs`):**
  - Created independent Chat A and Chat B with distinct `conv-*` UUIDs; confirmed Chat B started with 0 messages.
  - Mid-stream race test: started slow SSE stream in Chat A, switched active view to Chat B, waited for Chat A completion — confirmed Chat A streaming chunks never appeared in Chat B DOM or database.
  - Renamed Chat A, created 10 additional unique batch chats (12 total), deleted 1 (`Batch Chat 5`), searched `"Renamed"` (returned only Chat A).
  - Reloaded UI and confirmed sidebar DOM displayed persisted chats (`Chat A Renamed`, `Batch Chat 1..4, 6..10`, `Chat B Clean`) cleanly in dark monochrome theme (`shot_prov_chat_sidebar_dark.png`).
  - Fully terminated and relaunched `alpha-code-desktop.exe` against the same isolated `ALPHA_HOME`: confirmed `11` chats survived restart, rename persisted, deleted chat did not reappear, and independent per-provider models persisted.
