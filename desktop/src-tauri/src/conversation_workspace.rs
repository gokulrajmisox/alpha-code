//! Strictly Isolated Per-Conversation Workspace, Memory & Change Tracking.
//!
//! Layout under `<alpha_home>/Alpha Projects/` (never keyed solely by folder name):
//!   Alpha Projects/
//!     index.json                         # stable `conversation_id -> folder_name` index
//!     Chat 001 - <Sanitized Title>/
//!       conversation.json                # metadata, stable ID, linked repo, model config
//!       memory.json                      # isolated contextual memory for this chat only
//!       files/                           # isolated generated/edited files for this chat
//!       artifacts/                       # generated HTML/report/export artifacts
//!       history/
//!         changes.json                   # conversation-owned file changes (added/modified/deleted/renamed)
//!         messages.json                  # isolated message history snapshot
//!
//! Security (`#![forbid(unsafe_code)]`):
//! - Folder names are sanitized and never used as the primary identity key.
//! - Deleting a conversation NEVER deletes an externally linked user project folder.
//! - Path normalization rejects `..` traversal and baseline-protected targets.
#![forbid(unsafe_code)]

use crate::logger::redact_secrets;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkspaceIndex {
    #[serde(default = "default_next_seq")]
    pub next_seq: u32,
    #[serde(default)]
    pub entries: HashMap<String, String>,
}

fn default_next_seq() -> u32 {
    1
}

impl Default for WorkspaceIndex {
    fn default() -> Self {
        Self {
            next_seq: 1,
            entries: HashMap::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ConversationWorkspaceMeta {
    pub conversation_id: String,
    pub seq: u32,
    pub title: String,
    pub folder_name: String,
    pub folder_path: String,
    pub linked_workspace_path: Option<String>,
    pub provider_id: Option<String>,
    pub model_id: Option<String>,
    pub active_task_state: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ConversationMemory {
    #[serde(default)]
    pub architecture: String,
    #[serde(default)]
    pub decisions: Vec<String>,
    #[serde(default)]
    pub relevant_files: Vec<String>,
    #[serde(default)]
    pub progress: Vec<String>,
    #[serde(default)]
    pub instructions: Vec<String>,
    #[serde(default)]
    pub constraints: Vec<String>,
    #[serde(default)]
    pub tasks: Vec<String>,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub updated_at_ms: i64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ConversationMemoryPatch {
    pub architecture: Option<String>,
    pub add_decision: Option<String>,
    pub add_relevant_file: Option<String>,
    pub add_progress: Option<String>,
    pub add_instruction: Option<String>,
    pub add_constraint: Option<String>,
    pub add_task: Option<String>,
    pub summary: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConversationFileChange {
    pub path: String,
    /// `"added"` | `"modified"` | `"deleted"` | `"renamed"`
    pub status: String,
    pub timestamp_ms: i64,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub snapshot_before: Option<String>,
    #[serde(default)]
    pub from_path: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WorkspaceFileEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub size: u64,
}

pub fn sanitize_folder_title(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect();
    let collapsed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let trimmed = collapsed.trim_matches(['.', ' ']);
    if trimmed.is_empty() {
        "New Conversation".to_string()
    } else {
        trimmed.chars().take(48).collect::<String>().trim().to_string()
    }
}

fn format_folder_name(seq: u32, title: &str, suffix: Option<&str>) -> String {
    let clean = sanitize_folder_title(title);
    match suffix {
        Some(s) if !s.is_empty() => format!("Chat {seq:03} - {clean} ({s})"),
        _ => format!("Chat {seq:03} - {clean}"),
    }
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create dir failed: {e}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_vec_pretty(value).map_err(|e| format!("json encode failed: {e}"))?;
    fs::write(&tmp, data).map_err(|e| format!("write temp failed: {e}"))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path).map_err(|e| format!("atomic rename failed: {e}"))?;
    Ok(())
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn validate_rel_path(raw: &str) -> Result<PathBuf, String> {
    let clean = raw.trim().replace('\\', "/");
    if clean.is_empty() {
        return Err("Path cannot be empty.".to_string());
    }
    let lower = clean.to_ascii_lowercase();
    for blocked in [
        "protected-canary.txt",
        "/.git/",
        ".git/config",
        "/.aws/",
        ".aws/credentials",
        "/credentials/",
        "id_rsa",
        "id_ed25519",
    ] {
        if lower.contains(blocked) {
            return Err("Access blocked by baseline protection policy.".to_string());
        }
    }
    if lower.ends_with(".pem") || lower.ends_with(".key") || lower == ".env" || lower.ends_with("/.env") {
        return Err("Sensitive credential/key file blocked by baseline protection policy.".to_string());
    }
    let pb = PathBuf::from(&clean);
    if pb.is_absolute() {
        return Err("Expected relative path inside conversation workspace.".to_string());
    }
    let mut normalized = PathBuf::new();
    for comp in pb.components() {
        match comp {
            Component::Normal(p) => normalized.push(p),
            Component::CurDir => {}
            _ => return Err("Parent traversal is not permitted.".to_string()),
        }
    }
    if normalized.as_os_str().is_empty() {
        return Err("Invalid empty normalized path.".to_string());
    }
    Ok(normalized)
}

fn validate_conversation_id(id: &str) -> Result<String, String> {
    let clean = id.trim();
    if clean.is_empty() {
        return Err("Conversation ID cannot be empty.".to_string());
    }
    if clean
        .chars()
        .any(|c| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.')))
    {
        return Err("Conversation ID contains invalid characters.".to_string());
    }
    Ok(clean.to_string())
}

#[derive(Clone, Debug)]
pub struct ConversationWorkspaceStore {
    root: PathBuf,
}

impl ConversationWorkspaceStore {
    pub fn with_root(root: PathBuf) -> Self {
        Self { root }
    }

    pub fn default_root(alpha_home: &Path) -> PathBuf {
        alpha_home.join("Alpha Projects")
    }

    fn index_path(&self) -> PathBuf {
        self.root.join("index.json")
    }

    fn load_index(&self) -> WorkspaceIndex {
        read_json(&self.index_path()).unwrap_or_default()
    }

    fn save_index(&self, idx: &WorkspaceIndex) -> Result<(), String> {
        write_json_atomic(&self.index_path(), idx)
    }

    fn chat_dir_for(&self, folder_name: &str) -> PathBuf {
        self.root.join(folder_name)
    }

    fn ensure_subdirs(dir: &Path) -> Result<(), String> {
        for sub in ["files", "artifacts", "history"] {
            fs::create_dir_all(dir.join(sub))
                .map_err(|e| format!("Failed creating workspace subdir '{sub}': {e}"))?;
        }
        Ok(())
    }

    pub fn ensure_workspace(
        &self,
        conversation_id: &str,
        title: &str,
        linked_workspace_path: Option<&str>,
    ) -> Result<ConversationWorkspaceMeta, String> {
        let cid = validate_conversation_id(conversation_id)?;
        fs::create_dir_all(&self.root).map_err(|e| format!("Failed creating Alpha Projects root: {e}"))?;
        let mut idx = self.load_index();
        let now = Utc::now().timestamp_millis();

        if let Some(existing_folder) = idx.entries.get(&cid).cloned() {
            let dir = self.chat_dir_for(&existing_folder);
            if dir.is_dir() {
                Self::ensure_subdirs(&dir)?;
                let meta_path = dir.join("conversation.json");
                let mut meta: ConversationWorkspaceMeta = read_json(&meta_path).unwrap_or_else(|| {
                    ConversationWorkspaceMeta {
                        conversation_id: cid.clone(),
                        seq: 1,
                        title: sanitize_folder_title(title),
                        folder_name: existing_folder.clone(),
                        folder_path: dir.display().to_string(),
                        linked_workspace_path: linked_workspace_path.map(str::to_string),
                        provider_id: None,
                        model_id: None,
                        active_task_state: "idle".to_string(),
                        created_at_ms: now,
                        updated_at_ms: now,
                    }
                });
                if let Some(link) = linked_workspace_path {
                    if meta.linked_workspace_path.is_none() && !link.trim().is_empty() {
                        meta.linked_workspace_path = Some(link.trim().to_string());
                        meta.updated_at_ms = now;
                        let _ = write_json_atomic(&meta_path, &meta);
                    }
                }
                return Ok(meta);
            }
        }

        let seq = idx.next_seq;
        idx.next_seq = seq.saturating_add(1);
        let mut folder_name = format_folder_name(seq, title, None);
        if self.chat_dir_for(&folder_name).exists() {
            let short = &cid[..cid.len().min(6)];
            folder_name = format_folder_name(seq, title, Some(short));
        }
        let dir = self.chat_dir_for(&folder_name);
        Self::ensure_subdirs(&dir)?;

        let meta = ConversationWorkspaceMeta {
            conversation_id: cid.clone(),
            seq,
            title: sanitize_folder_title(title),
            folder_name: folder_name.clone(),
            folder_path: dir.display().to_string(),
            linked_workspace_path: linked_workspace_path
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            provider_id: None,
            model_id: None,
            active_task_state: "idle".to_string(),
            created_at_ms: now,
            updated_at_ms: now,
        };
        write_json_atomic(&dir.join("conversation.json"), &meta)?;
        let mem = ConversationMemory {
            updated_at_ms: now,
            ..Default::default()
        };
        write_json_atomic(&dir.join("memory.json"), &mem)?;
        write_json_atomic(&dir.join("history").join("changes.json"), &Vec::<ConversationFileChange>::new())?;
        idx.entries.insert(cid, folder_name);
        self.save_index(&idx)?;
        Ok(meta)
    }

    pub fn get_workspace(&self, conversation_id: &str) -> Result<Option<ConversationWorkspaceMeta>, String> {
        let cid = validate_conversation_id(conversation_id)?;
        let idx = self.load_index();
        let Some(folder) = idx.entries.get(&cid) else {
            return Ok(None);
        };
        let dir = self.chat_dir_for(folder);
        Ok(read_json(&dir.join("conversation.json")))
    }

    pub fn list_workspaces(&self) -> Vec<ConversationWorkspaceMeta> {
        let idx = self.load_index();
        let mut out: Vec<ConversationWorkspaceMeta> = idx
            .entries
            .values()
            .filter_map(|f| read_json(&self.chat_dir_for(f).join("conversation.json")))
            .collect();
        out.sort_by(|a, b| b.updated_at_ms.cmp(&a.updated_at_ms));
        out
    }

    pub fn rename_workspace(&self, conversation_id: &str, new_title: &str) -> Result<ConversationWorkspaceMeta, String> {
        let cid = validate_conversation_id(conversation_id)?;
        let mut idx = self.load_index();
        let Some(old_folder) = idx.entries.get(&cid).cloned() else {
            return self.ensure_workspace(&cid, new_title, None);
        };
        let old_dir = self.chat_dir_for(&old_folder);
        let mut meta: ConversationWorkspaceMeta = read_json(&old_dir.join("conversation.json"))
            .ok_or_else(|| "Conversation metadata missing.".to_string())?;
        let clean_title = sanitize_folder_title(new_title);
        let mut next_folder = format_folder_name(meta.seq, &clean_title, None);
        if next_folder != old_folder {
            if self.chat_dir_for(&next_folder).exists() {
                let short = &cid[..cid.len().min(6)];
                next_folder = format_folder_name(meta.seq, &clean_title, Some(short));
            }
            let new_dir = self.chat_dir_for(&next_folder);
            if old_dir.is_dir() && !new_dir.exists() {
                fs::rename(&old_dir, &new_dir)
                    .map_err(|e| format!("Failed renaming conversation folder: {e}"))?;
            }
            meta.folder_name = next_folder.clone();
            meta.folder_path = new_dir.display().to_string();
            idx.entries.insert(cid, next_folder);
            self.save_index(&idx)?;
        }
        meta.title = clean_title;
        meta.updated_at_ms = Utc::now().timestamp_millis();
        write_json_atomic(&PathBuf::from(&meta.folder_path).join("conversation.json"), &meta)?;
        Ok(meta)
    }

    pub fn link_project(
        &self,
        conversation_id: &str,
        project_path: Option<&str>,
    ) -> Result<ConversationWorkspaceMeta, String> {
        let mut meta = self.ensure_workspace(conversation_id, "New Conversation", None)?;
        meta.linked_workspace_path = project_path
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        meta.updated_at_ms = Utc::now().timestamp_millis();
        write_json_atomic(&PathBuf::from(&meta.folder_path).join("conversation.json"), &meta)?;
        Ok(meta)
    }

    /// Delete a conversation record from the index. Only deletes the isolated
    /// `Alpha Projects/Chat NNN - .../` directory when `delete_folder == true`.
    /// NEVER deletes an externally linked user project repository.
    pub fn delete_workspace(&self, conversation_id: &str, delete_folder: bool) -> Result<bool, String> {
        let cid = validate_conversation_id(conversation_id)?;
        let mut idx = self.load_index();
        let Some(folder) = idx.entries.remove(&cid) else {
            return Ok(false);
        };
        self.save_index(&idx)?;
        if delete_folder {
            let dir = self.chat_dir_for(&folder);
            // Strict boundary check: only remove folders strictly inside `self.root`.
            if dir.is_dir() && dir.starts_with(&self.root) && dir != self.root {
                fs::remove_dir_all(&dir)
                    .map_err(|e| format!("Failed deleting isolated conversation folder: {e}"))?;
            }
        }
        Ok(true)
    }

    pub fn get_memory(&self, conversation_id: &str) -> Result<ConversationMemory, String> {
        let meta = self.ensure_workspace(conversation_id, "New Conversation", None)?;
        Ok(read_json(&PathBuf::from(&meta.folder_path).join("memory.json")).unwrap_or_default())
    }

    pub fn update_memory(
        &self,
        conversation_id: &str,
        patch: ConversationMemoryPatch,
    ) -> Result<ConversationMemory, String> {
        let meta = self.ensure_workspace(conversation_id, "New Conversation", None)?;
        let path = PathBuf::from(&meta.folder_path).join("memory.json");
        let mut mem: ConversationMemory = read_json(&path).unwrap_or_default();
        if let Some(a) = patch.architecture {
            mem.architecture = redact_secrets(a.trim());
        }
        if let Some(s) = patch.summary {
            mem.summary = redact_secrets(s.trim());
        }
        let push_unique = |vec: &mut Vec<String>, item: Option<String>| {
            if let Some(raw) = item {
                let clean = redact_secrets(raw.trim());
                if !clean.is_empty() && !vec.iter().any(|x| x == &clean) {
                    vec.push(clean);
                    if vec.len() > 80 {
                        let excess = vec.len() - 80;
                        vec.drain(0..excess);
                    }
                }
            }
        };
        push_unique(&mut mem.decisions, patch.add_decision);
        push_unique(&mut mem.relevant_files, patch.add_relevant_file);
        push_unique(&mut mem.progress, patch.add_progress);
        push_unique(&mut mem.instructions, patch.add_instruction);
        push_unique(&mut mem.constraints, patch.add_constraint);
        push_unique(&mut mem.tasks, patch.add_task);
        mem.updated_at_ms = Utc::now().timestamp_millis();
        write_json_atomic(&path, &mem)?;
        Ok(mem)
    }

    pub fn clear_memory(&self, conversation_id: &str) -> Result<ConversationMemory, String> {
        let meta = self.ensure_workspace(conversation_id, "New Conversation", None)?;
        let mem = ConversationMemory {
            updated_at_ms: Utc::now().timestamp_millis(),
            ..Default::default()
        };
        write_json_atomic(&PathBuf::from(&meta.folder_path).join("memory.json"), &mem)?;
        Ok(mem)
    }

    fn changes_path(meta: &ConversationWorkspaceMeta) -> PathBuf {
        PathBuf::from(&meta.folder_path).join("history").join("changes.json")
    }

    pub fn get_file_changes(&self, conversation_id: &str) -> Result<Vec<ConversationFileChange>, String> {
        let meta = self.ensure_workspace(conversation_id, "New Conversation", None)?;
        Ok(read_json(&Self::changes_path(&meta)).unwrap_or_default())
    }

    pub fn record_file_change(
        &self,
        conversation_id: &str,
        rel_path: &str,
        status: &str,
        summary: Option<&str>,
        snapshot_before: Option<String>,
        from_path: Option<String>,
    ) -> Result<Vec<ConversationFileChange>, String> {
        let meta = self.ensure_workspace(conversation_id, "New Conversation", None)?;
        let norm = rel_path.trim().replace('\\', "/");
        if norm.is_empty() {
            return Err("File path cannot be empty.".to_string());
        }
        let st = match status.trim().to_ascii_lowercase().as_str() {
            "added" | "created" => "added",
            "deleted" | "removed" => "deleted",
            "renamed" => "renamed",
            _ => "modified",
        };
        let path = Self::changes_path(&meta);
        let mut list: Vec<ConversationFileChange> = read_json(&path).unwrap_or_default();
        let existing_before = list
            .iter()
            .find(|c| c.path == norm)
            .and_then(|c| c.snapshot_before.clone());
        list.retain(|c| c.path != norm);
        list.insert(
            0,
            ConversationFileChange {
                path: norm,
                status: st.to_string(),
                timestamp_ms: Utc::now().timestamp_millis(),
                summary: summary.map(|s| redact_secrets(s.trim())),
                snapshot_before: existing_before.or(snapshot_before),
                from_path,
            },
        );
        if list.len() > 200 {
            list.truncate(200);
        }
        write_json_atomic(&path, &list)?;
        Ok(list)
    }

    pub fn clear_file_changes(&self, conversation_id: &str) -> Result<(), String> {
        let meta = self.ensure_workspace(conversation_id, "New Conversation", None)?;
        write_json_atomic(&Self::changes_path(&meta), &Vec::<ConversationFileChange>::new())
    }

    pub fn files_root(&self, conversation_id: &str) -> Result<PathBuf, String> {
        let meta = self.ensure_workspace(conversation_id, "New Conversation", None)?;
        Ok(PathBuf::from(&meta.folder_path).join("files"))
    }

    pub fn list_files(
        &self,
        conversation_id: &str,
        subdir: Option<&str>,
    ) -> Result<Vec<WorkspaceFileEntry>, String> {
        let base = self.files_root(conversation_id)?;
        let target = match subdir.map(str::trim).filter(|s| !s.is_empty()) {
            Some(rel) => base.join(validate_rel_path(rel)?),
            None => base.clone(),
        };
        if !target.is_dir() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for entry in fs::read_dir(&target).map_err(|e| format!("read_dir failed: {e}"))?.flatten() {
            let path = entry.path();
            let meta = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            let rel = path
                .strip_prefix(&base)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push(WorkspaceFileEntry {
                name: entry.file_name().to_string_lossy().into_owned(),
                path: rel,
                is_dir: meta.is_dir(),
                size: if meta.is_file() { meta.len() } else { 0 },
            });
        }
        out.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        Ok(out)
    }

    pub fn read_file(&self, conversation_id: &str, rel_path: &str) -> Result<String, String> {
        let base = self.files_root(conversation_id)?;
        let full = base.join(validate_rel_path(rel_path)?);
        let bytes = fs::read(&full).map_err(|e| format!("Could not read '{rel_path}': {e}"))?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err("File exceeds 2 MB editor preview limit.".to_string());
        }
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    pub fn write_file(&self, conversation_id: &str, rel_path: &str, content: &str) -> Result<ConversationFileChange, String> {
        let base = self.files_root(conversation_id)?;
        let rel = validate_rel_path(rel_path)?;
        let full = base.join(&rel);
        let existed = full.is_file();
        let before = if existed {
            fs::read_to_string(&full).ok()
        } else {
            None
        };
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {e}"))?;
        }
        fs::write(&full, content.as_bytes()).map_err(|e| format!("write failed: {e}"))?;
        let norm = rel.to_string_lossy().replace('\\', "/");
        let list = self.record_file_change(
            conversation_id,
            &norm,
            if existed { "modified" } else { "added" },
            None,
            before,
            None,
        )?;
        Ok(list[0].clone())
    }

    pub fn delete_file(&self, conversation_id: &str, rel_path: &str) -> Result<(), String> {
        let base = self.files_root(conversation_id)?;
        let rel = validate_rel_path(rel_path)?;
        let full = base.join(&rel);
        if full.is_file() {
            let before = fs::read_to_string(&full).ok();
            fs::remove_file(&full).map_err(|e| format!("delete failed: {e}"))?;
            let norm = rel.to_string_lossy().replace('\\', "/");
            let _ = self.record_file_change(conversation_id, &norm, "deleted", None, before, None);
        }
        Ok(())
    }

    /// Generate a clean unified diff for a file inside this conversation's isolated workspace.
    pub fn diff_file(&self, conversation_id: &str, rel_path: &str) -> Result<String, String> {
        let norm = validate_rel_path(rel_path)?.to_string_lossy().replace('\\', "/");
        let changes = self.get_file_changes(conversation_id)?;
        let before = changes
            .iter()
            .find(|c| c.path == norm)
            .and_then(|c| c.snapshot_before.clone())
            .unwrap_or_default();
        let after = self.read_file(conversation_id, &norm).unwrap_or_default();
        let mut out = format!("--- a/{norm}\n+++ b/{norm}\n");
        for line in before.lines() {
            if !after.lines().any(|a| a == line) {
                out.push_str(&format!("-{line}\n"));
            }
        }
        for line in after.lines() {
            if !before.lines().any(|b| b == line) {
                out.push_str(&format!("+{line}\n"));
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolates_folders_memory_files_and_changes_across_chats() {
        let tmp = std::env::temp_dir().join(format!("alpha-cw-test-{}", uuid::Uuid::new_v4().simple()));
        let store = ConversationWorkspaceStore::with_root(tmp.clone());

        let c1 = store.ensure_workspace("conv-1", "GATEKEEP Security", None).unwrap();
        let c2 = store.ensure_workspace("conv-2", "Portfolio Redesign", None).unwrap();
        assert!(c1.folder_name.starts_with("Chat 001 - GATEKEEP Security"));
        assert!(c2.folder_name.starts_with("Chat 002 - Portfolio Redesign"));
        assert_ne!(c1.folder_path, c2.folder_path);

        store.write_file("conv-1", "src/main.rs", "fn main() {}").unwrap();
        store.write_file("conv-2", "app/page.tsx", "export default () => null").unwrap();
        assert_eq!(store.get_file_changes("conv-1").unwrap().len(), 1);
        assert_eq!(store.get_file_changes("conv-1").unwrap()[0].path, "src/main.rs");
        assert_eq!(store.get_file_changes("conv-2").unwrap()[0].path, "app/page.tsx");

        // Memory isolation + persistence across reload
        store.update_memory("conv-1", ConversationMemoryPatch {
            add_decision: Some("Use Rust keyring".into()),
            ..Default::default()
        }).unwrap();
        let reloaded = ConversationWorkspaceStore::with_root(tmp.clone());
        assert_eq!(reloaded.get_memory("conv-1").unwrap().decisions, vec!["Use Rust keyring"]);
        assert!(reloaded.get_memory("conv-2").unwrap().decisions.is_empty());

        // Safe rename updates folder name while preserving ID, files, and memory
        let renamed = reloaded.rename_workspace("conv-1", "GATEKEEP v2: Auth").unwrap();
        assert_eq!(renamed.conversation_id, "conv-1");
        assert!(renamed.folder_name.starts_with("Chat 001 - GATEKEEP v2 Auth"));
        assert_eq!(reloaded.read_file("conv-1", "src/main.rs").unwrap(), "fn main() {}");

        // Baseline security block
        assert!(reloaded.write_file("conv-1", ".env", "SECRET=1").is_err());
        assert!(reloaded.read_file("conv-1", "../Chat 002 - Portfolio Redesign/memory.json").is_err());

        // Delete isolated folder only; never touches external linked repo
        let ext_repo = std::env::temp_dir().join(format!("alpha-ext-repo-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir_all(&ext_repo).unwrap();
        fs::write(ext_repo.join("keep.txt"), "safe").unwrap();
        reloaded.link_project("conv-2", Some(&ext_repo.display().to_string())).unwrap();
        reloaded.delete_workspace("conv-2", true).unwrap();
        assert!(ext_repo.join("keep.txt").is_file(), "external repo must never be deleted");

        let _ = fs::remove_dir_all(&tmp);
        let _ = fs::remove_dir_all(&ext_repo);
    }
}
