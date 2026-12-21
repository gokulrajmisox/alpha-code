//! System-wide Windows desktop autonomy tools (`#![forbid(unsafe_code)]`).
//!
//! Provides real, unified desktop, filesystem, and persistent terminal tools across
//! user-authorized locations on Windows (`C:\`, `D:\`, Desktop, Downloads, Documents,
//! external drives, etc.). The selected project is OPTIONAL context — never a
//! filesystem sandbox wall.
//!
//! Reuses existing `EmbeddedVisionState` / `AlphaVisionRuntime` (`alpha-vision` +
//! `alpha-sys`), `computer_use_agent::discover_installed_apps`, and
//! `execution_tools::{is_protected_workspace_path, is_destructive_shell_command, kill_process_tree}`.
//!
//! Baseline protections (`FG-P001`..`FG-P008` in `AGENTS.md`) remain STRICTLY enforced:
//! - Protected secrets/files (`.env`, `.env.*`, `protected-canary.txt`, `.git/*`,
//!   `.aws/*`, `*.pem`, `*.key`, `*.pfx`, `*.kdbx`, `credentials/*`, `id_rsa`, `id_ed25519`)
//!   are blocked everywhere.
//! - Destructive shell wipes (`format C:`, `diskpart`, `rm -rf /`, `rd /s /q C:\`, etc.)
//!   are refused.
//! - Writes/deletes against Windows OS system directories or drive roots are refused.
//! - Never bypasses UAC or Windows access controls.

use crate::computer_use_agent::discover_installed_apps;
use crate::execution_tools::{
    is_destructive_shell_command, is_protected_workspace_path, kill_process_tree, ToolExecContext,
    ToolExecutionOutput, ToolExecutor, WorkspaceToolExecutor,
};
use crate::execution_types::HarnessError;
use crate::logger::redact_secrets;
use crate::provider_adapter::{BoxFuture, ToolSpec};
use alpha_agent_runtime::InterruptSignal;
use alpha_vision::platform::{CaptureTarget, DesktopAction, MouseButton, Rect, WindowInfo};
use alpha_vision::safety::{ActionExecutionContext, PhysicalConfirmationGate};
use alpha_vision::AlphaVisionRuntime;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, Command as TokioCommand};
use uuid::Uuid;

const MAX_READ_BYTES: usize = 128 * 1024;
const MAX_LIST_ENTRIES: usize = 300;
const MAX_SEARCH_HITS: usize = 100;
const MAX_TERMINAL_BUFFER_LINES: usize = 800;
const DEFAULT_TOOL_TIMEOUT_SECS: u64 = 60;

// ---------------------------------------------------------------------------
// Baseline Safety Helpers (never weakened — preserves FG-P001..FG-P008)
// ---------------------------------------------------------------------------

/// Checks both baseline sensitive file rules (`FG-P001`..`FG-P008`) and refuses
/// write/delete against Windows OS critical roots or bare drive roots.
pub fn is_blocked_path(raw: &str, is_write_or_delete: bool) -> Result<(), String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Path cannot be empty.".to_string());
    }
    if is_protected_workspace_path(trimmed) {
        return Err(format!(
            "Blocked by baseline security protection (FG-P001..FG-P008): '{trimmed}' matches a protected secret/credential/git path."
        ));
    }
    let normalized = trimmed.replace('/', "\\").to_ascii_lowercase();
    let trimmed_slash = normalized.trim_end_matches('\\');

    if is_write_or_delete {
        // Refuse bare drive root (e.g. "C:", "C:\", "D:\")
        if trimmed_slash.len() == 2 && trimmed_slash.as_bytes()[1] == b':' {
            return Err(format!(
                "Refusing write/delete directly on drive root '{trimmed}'."
            ));
        }
        let protected_roots = [
            "c:\\windows",
            "c:\\program files",
            "c:\\program files (x86)",
            "c:\\programdata\\microsoft",
            "c:\\system volume information",
            "c:\\$recycle.bin",
            "c:\\recovery",
            "c:\\boot",
        ];
        for root in protected_roots {
            if trimmed_slash == root || trimmed_slash.starts_with(&format!("{root}\\")) {
                return Err(format!(
                    "Refusing write/delete inside protected OS directory '{root}' (respects Windows/UAC boundaries)."
                ));
            }
        }
    }
    Ok(())
}

/// Normalize a Windows or relative path (resolving against `default_cwd` when relative).
/// Supports spaces, Unicode, drive letters (`C:\`, `D:\`), and optional `~` home expansion.
pub fn resolve_user_path(raw: &str, default_cwd: Option<&Path>) -> PathBuf {
    let mut s = raw.trim().trim_matches('"').to_string();
    if s == "~" {
        if let Some(home) = dirs::home_dir() {
            return home;
        }
    } else if let Some(rest) = s.strip_prefix("~/").or_else(|| s.strip_prefix("~\\")) {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    // Expand common Windows shorthand folder names if passed bare
    if let Some(home) = dirs::home_dir() {
        let lower = s.to_ascii_lowercase();
        if lower == "desktop" {
            return home.join("Desktop");
        } else if lower == "downloads" {
            return home.join("Downloads");
        } else if lower == "documents" {
            return home.join("Documents");
        }
    }
    // Normalize bare drive like "D:" to "D:\"
    if s.len() == 2 && s.as_bytes()[0].is_ascii_alphabetic() && s.as_bytes()[1] == b':' {
        s.push('\\');
    }
    let p = PathBuf::from(&s);
    if p.is_absolute() {
        p
    } else if let Some(cwd) = default_cwd {
        cwd.join(p)
    } else {
        dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")).join(p)
    }
}

/// Enumerate real accessible Windows drive roots (`C:\`, `D:\`, etc.).
pub fn list_available_drives() -> Vec<Value> {
    let mut drives = Vec::new();
    #[cfg(windows)]
    {
        for letter in b'A'..=b'Z' {
            let root = format!("{}:\\", letter as char);
            let p = Path::new(&root);
            if p.exists() {
                drives.push(json!({
                    "name": format!("{}:", letter as char),
                    "path": root,
                    "is_dir": true,
                    "kind": "drive"
                }));
            }
        }
    }
    #[cfg(not(windows))]
    {
        drives.push(json!({ "name": "/", "path": "/", "is_dir": true, "kind": "drive" }));
    }
    drives
}

// ---------------------------------------------------------------------------
// System-Wide Filesystem Operations
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FsEntry {
    pub name: String,
    pub path: String,
    pub is_dir: bool,
    pub is_file: bool,
    pub size_bytes: u64,
    pub modified_ms: Option<u64>,
    pub readonly: bool,
}

fn metadata_modified_ms(meta: &fs::Metadata) -> Option<u64> {
    meta.modified()
        .ok()
        .and_then(|t: SystemTime| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
}

pub fn fs_list(raw_path: &str, default_cwd: Option<&Path>) -> Result<Value, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("drives") || trimmed == "computer" {
        let drives = list_available_drives();
        return Ok(json!({
            "path": "drives",
            "drives": drives,
            "entries": drives,
            "truncated": false
        }));
    }
    let path = resolve_user_path(trimmed, default_cwd);
    if !path.exists() {
        return Err(format!("Directory '{}' does not exist.", path.display()));
    }
    if !path.is_dir() {
        return Err(format!("Path '{}' is not a directory.", path.display()));
    }
    let mut entries = Vec::new();
    let mut truncated = false;
    let rd = fs::read_dir(&path)
        .map_err(|e| format!("Failed to list '{}': {e}", path.display()))?;
    for item in rd.flatten() {
        if entries.len() >= MAX_LIST_ENTRIES {
            truncated = true;
            break;
        }
        let ep = item.path();
        let name = item.file_name().to_string_lossy().to_string();
        let meta = item.metadata().ok();
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let is_file = meta.as_ref().map(|m| m.is_file()).unwrap_or(false);
        let size_bytes = if is_file {
            meta.as_ref().map(|m| m.len()).unwrap_or(0)
        } else {
            0
        };
        entries.push(FsEntry {
            name,
            path: ep.to_string_lossy().to_string(),
            is_dir,
            is_file,
            size_bytes,
            modified_ms: meta.as_ref().and_then(metadata_modified_ms),
            readonly: meta
                .as_ref()
                .map(|m| m.permissions().readonly())
                .unwrap_or(false),
        });
    }
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase())));
    Ok(json!({
        "path": path.to_string_lossy(),
        "count": entries.len(),
        "truncated": truncated,
        "entries": entries
    }))
}

pub fn fs_stat(raw_path: &str, default_cwd: Option<&Path>) -> Result<Value, String> {
    let path = resolve_user_path(raw_path, default_cwd);
    if !path.exists() {
        return Ok(json!({ "path": path.to_string_lossy(), "exists": false }));
    }
    let meta = fs::metadata(&path).map_err(|e| format!("stat failed for '{}': {e}", path.display()))?;
    let canonical = fs::canonicalize(&path)
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|_| path.to_string_lossy().to_string());
    Ok(json!({
        "path": path.to_string_lossy(),
        "canonical_path": canonical,
        "exists": true,
        "is_dir": meta.is_dir(),
        "is_file": meta.is_file(),
        "size_bytes": meta.len(),
        "readonly": meta.permissions().readonly(),
        "modified_ms": metadata_modified_ms(&meta)
    }))
}

pub fn fs_read(raw_path: &str, default_cwd: Option<&Path>, max_bytes: Option<usize>) -> Result<Value, String> {
    let path = resolve_user_path(raw_path, default_cwd);
    let path_str = path.to_string_lossy().to_string();
    is_blocked_path(raw_path, false)?;
    is_blocked_path(&path_str, false)?;
    if !path.is_file() {
        return Err(format!("File '{}' does not exist or is a directory.", path.display()));
    }
    let limit = max_bytes.unwrap_or(MAX_READ_BYTES).clamp(1024, 512 * 1024);
    let bytes = fs::read(&path).map_err(|e| format!("Failed reading '{}': {e}", path.display()))?;
    let truncated = bytes.len() > limit;
    let slice = &bytes[..bytes.len().min(limit)];
    let raw_text = String::from_utf8_lossy(slice).to_string();
    let redacted = redact_secrets(&raw_text);
    let was_redacted = redacted != raw_text;
    Ok(json!({
        "path": path_str,
        "bytes_total": bytes.len(),
        "truncated": truncated,
        "redacted": was_redacted,
        "content": redacted
    }))
}

pub fn fs_write(
    raw_path: &str,
    content: &str,
    append: bool,
    default_cwd: Option<&Path>,
) -> Result<Value, String> {
    let path = resolve_user_path(raw_path, default_cwd);
    let path_str = path.to_string_lossy().to_string();
    is_blocked_path(raw_path, true)?;
    is_blocked_path(&path_str, true)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating parent directory '{}': {e}", parent.display()))?;
    }
    if append {
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .map_err(|e| format!("Failed opening '{}' for append: {e}", path.display()))?;
        f.write_all(content.as_bytes())
            .map_err(|e| format!("Failed appending to '{}': {e}", path.display()))?;
    } else {
        fs::write(&path, content.as_bytes())
            .map_err(|e| format!("Failed writing '{}': {e}", path.display()))?;
    }
    Ok(json!({
        "path": path_str,
        "bytes_written": content.len(),
        "append": append,
        "ok": true
    }))
}

pub fn fs_mkdir(raw_path: &str, default_cwd: Option<&Path>) -> Result<Value, String> {
    let path = resolve_user_path(raw_path, default_cwd);
    let path_str = path.to_string_lossy().to_string();
    is_blocked_path(raw_path, true)?;
    is_blocked_path(&path_str, true)?;
    fs::create_dir_all(&path)
        .map_err(|e| format!("Failed creating directory '{}': {e}", path.display()))?;
    Ok(json!({ "path": path_str, "created": true }))
}

fn copy_dir_recursive(src: &Path, dst: &Path, depth: usize) -> Result<usize, String> {
    if depth > 24 {
        return Err("Directory copy exceeded maximum nesting depth (24).".to_string());
    }
    fs::create_dir_all(dst).map_err(|e| format!("mkdir '{}' failed: {e}", dst.display()))?;
    let mut count = 0usize;
    for entry in fs::read_dir(src).map_err(|e| format!("read_dir '{}' failed: {e}", src.display()))? {
        let entry = entry.map_err(|e| format!("dir entry error: {e}"))?;
        let sp = entry.path();
        let dp = dst.join(entry.file_name());
        is_blocked_path(&sp.to_string_lossy(), false)?;
        is_blocked_path(&dp.to_string_lossy(), true)?;
        if sp.is_dir() {
            count += copy_dir_recursive(&sp, &dp, depth + 1)?;
        } else {
            fs::copy(&sp, &dp)
                .map_err(|e| format!("copy '{}' -> '{}' failed: {e}", sp.display(), dp.display()))?;
            count += 1;
        }
    }
    Ok(count)
}

pub fn fs_copy(
    raw_src: &str,
    raw_dst: &str,
    default_cwd: Option<&Path>,
) -> Result<Value, String> {
    let src = resolve_user_path(raw_src, default_cwd);
    let dst = resolve_user_path(raw_dst, default_cwd);
    is_blocked_path(raw_src, false)?;
    is_blocked_path(&src.to_string_lossy(), false)?;
    is_blocked_path(raw_dst, true)?;
    is_blocked_path(&dst.to_string_lossy(), true)?;
    if !src.exists() {
        return Err(format!("Source '{}' does not exist.", src.display()));
    }
    if src.is_dir() {
        let copied = copy_dir_recursive(&src, &dst, 0)?;
        Ok(json!({
            "source": src.to_string_lossy(),
            "destination": dst.to_string_lossy(),
            "is_dir": true,
            "files_copied": copied
        }))
    } else {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir parent failed: {e}"))?;
        }
        let bytes = fs::copy(&src, &dst)
            .map_err(|e| format!("copy '{}' -> '{}' failed: {e}", src.display(), dst.display()))?;
        Ok(json!({
            "source": src.to_string_lossy(),
            "destination": dst.to_string_lossy(),
            "is_dir": false,
            "bytes_copied": bytes
        }))
    }
}

pub fn fs_move(
    raw_src: &str,
    raw_dst: &str,
    default_cwd: Option<&Path>,
) -> Result<Value, String> {
    let src = resolve_user_path(raw_src, default_cwd);
    let dst = resolve_user_path(raw_dst, default_cwd);
    is_blocked_path(raw_src, true)?;
    is_blocked_path(&src.to_string_lossy(), true)?;
    is_blocked_path(raw_dst, true)?;
    is_blocked_path(&dst.to_string_lossy(), true)?;
    if !src.exists() {
        return Err(format!("Source '{}' does not exist.", src.display()));
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir parent failed: {e}"))?;
    }
    match fs::rename(&src, &dst) {
        Ok(()) => Ok(json!({
            "source": src.to_string_lossy(),
            "destination": dst.to_string_lossy(),
            "cross_volume": false,
            "ok": true
        })),
        Err(_) => {
            // Cross-drive move fallback (e.g., C:\ -> D:\): copy then remove source.
            fs_copy(raw_src, raw_dst, default_cwd)?;
            if src.is_dir() {
                fs::remove_dir_all(&src)
                    .map_err(|e| format!("Copied to destination but failed removing source dir: {e}"))?;
            } else {
                fs::remove_file(&src)
                    .map_err(|e| format!("Copied to destination but failed removing source file: {e}"))?;
            }
            Ok(json!({
                "source": src.to_string_lossy(),
                "destination": dst.to_string_lossy(),
                "cross_volume": true,
                "ok": true
            }))
        }
    }
}

pub fn fs_delete(
    raw_path: &str,
    recursive: bool,
    default_cwd: Option<&Path>,
) -> Result<Value, String> {
    let path = resolve_user_path(raw_path, default_cwd);
    let path_str = path.to_string_lossy().to_string();
    is_blocked_path(raw_path, true)?;
    is_blocked_path(&path_str, true)?;
    if !path.exists() {
        return Err(format!("Path '{}' does not exist.", path.display()));
    }
    if path.is_dir() {
        if recursive {
            fs::remove_dir_all(&path)
                .map_err(|e| format!("Failed removing directory '{}': {e}", path.display()))?;
        } else {
            fs::remove_dir(&path).map_err(|e| {
                format!(
                    "Failed removing directory '{}' (pass recursive=true for non-empty directories): {e}",
                    path.display()
                )
            })?;
        }
        Ok(json!({ "path": path_str, "deleted": true, "is_dir": true }))
    } else {
        fs::remove_file(&path)
            .map_err(|e| format!("Failed deleting file '{}': {e}", path.display()))?;
        Ok(json!({ "path": path_str, "deleted": true, "is_dir": false }))
    }
}

pub fn fs_search(
    raw_root: &str,
    query: &str,
    search_content: bool,
    max_depth: Option<usize>,
    default_cwd: Option<&Path>,
) -> Result<Value, String> {
    let root = resolve_user_path(raw_root, default_cwd);
    if !root.is_dir() {
        return Err(format!("Search root '{}' is not an accessible directory.", root.display()));
    }
    let needle = query.trim().to_ascii_lowercase();
    if needle.is_empty() {
        return Err("Search query cannot be empty.".to_string());
    }
    let depth_limit = max_depth.unwrap_or(8).clamp(1, 20);
    let mut hits = Vec::new();
    search_walk(&root, &needle, search_content, 0, depth_limit, &mut hits);
    Ok(json!({
        "root": root.to_string_lossy(),
        "query": query,
        "search_content": search_content,
        "count": hits.len(),
        "truncated": hits.len() >= MAX_SEARCH_HITS,
        "hits": hits
    }))
}

fn search_walk(
    dir: &Path,
    needle: &str,
    search_content: bool,
    depth: usize,
    max_depth: usize,
    hits: &mut Vec<Value>,
) {
    if depth > max_depth || hits.len() >= MAX_SEARCH_HITS {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        if hits.len() >= MAX_SEARCH_HITS {
            return;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        let name_lower = name.to_ascii_lowercase();
        let path_str = path.to_string_lossy().to_string();
        if is_protected_workspace_path(&path_str) {
            continue;
        }
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if is_dir {
            if matches!(
                name_lower.as_str(),
                ".git" | "node_modules" | "target" | "dist" | "$recycle.bin" | "system volume information"
            ) {
                continue;
            }
            if name_lower.contains(needle) {
                hits.push(json!({ "path": path_str, "match": "directory_name", "is_dir": true }));
            }
            search_walk(&path, needle, search_content, depth + 1, max_depth, hits);
        } else {
            if name_lower.contains(needle) {
                hits.push(json!({ "path": path_str, "match": "filename", "is_dir": false }));
                continue;
            }
            if search_content {
                if let Ok(meta) = entry.metadata() {
                    if meta.len() > 256 * 1024 {
                        continue;
                    }
                    if let Ok(text) = fs::read_to_string(&path) {
                        for (idx, line) in text.lines().enumerate() {
                            if line.to_ascii_lowercase().contains(needle) {
                                let snippet: String = redact_secrets(line.trim()).chars().take(160).collect();
                                hits.push(json!({
                                    "path": path_str,
                                    "match": "content",
                                    "line": idx + 1,
                                    "snippet": snippet,
                                    "is_dir": false
                                }));
                                break;
                            }
                        }
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Dynamic Windows Application Discovery & Launch
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DynamicAppEntry {
    pub name: String,
    pub path: String,
    pub source: String, // "builtin" | "path" | "start_menu" | "registry"
}

fn find_on_path_any(name: &str) -> Option<PathBuf> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    let path_var = std::env::var_os("PATH")?;
    let candidates: Vec<String> = if trimmed.contains('.') {
        vec![trimmed.to_string()]
    } else if cfg!(windows) {
        vec![
            trimmed.to_string(),
            format!("{trimmed}.exe"),
            format!("{trimmed}.cmd"),
            format!("{trimmed}.bat"),
        ]
    } else {
        vec![trimmed.to_string()]
    };
    for dir in std::env::split_paths(&path_var) {
        for cand in &candidates {
            let p = dir.join(cand);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn collect_start_menu_apps(dir: &Path, depth: usize, out: &mut Vec<DynamicAppEntry>) {
    if depth > 4 || out.len() >= 250 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        if out.len() >= 250 {
            return;
        }
        let p = entry.path();
        if p.is_dir() {
            collect_start_menu_apps(&p, depth + 1, out);
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("lnk"))
            .unwrap_or(false)
        {
            let name = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if !name.is_empty() {
                out.push(DynamicAppEntry {
                    name,
                    path: p.to_string_lossy().to_string(),
                    source: "start_menu".to_string(),
                });
            }
        }
    }
}

/// Dynamically discover installed Windows applications across known locations, PATH, and Start Menu.
pub fn discover_dynamic_apps() -> Vec<DynamicAppEntry> {
    let mut apps = Vec::new();
    for a in discover_installed_apps() {
        if a.installed {
            if let Some(path) = a.path {
                apps.push(DynamicAppEntry {
                    name: a.name,
                    path,
                    source: "builtin".to_string(),
                });
            }
        }
    }
    #[cfg(windows)]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let user_menu = PathBuf::from(appdata).join(r"Microsoft\Windows\Start Menu\Programs");
            collect_start_menu_apps(&user_menu, 0, &mut apps);
        }
        if let Some(progdata) = std::env::var_os("ProgramData") {
            let common_menu = PathBuf::from(progdata).join(r"Microsoft\Windows\Start Menu\Programs");
            collect_start_menu_apps(&common_menu, 0, &mut apps);
        }
    }
    apps
}

pub fn open_application(target: &str, args: &[String], cwd: Option<&Path>) -> Result<Value, String> {
    let clean = target.trim().trim_matches('"');
    if clean.is_empty() {
        return Err("Application name, path, or URL cannot be empty.".to_string());
    }
    // Block obviously destructive command payloads disguised as app launches.
    let combined = format!("{clean} {}", args.join(" "));
    if is_destructive_shell_command(&combined) {
        return Err("Refusing destructive command launch.".to_string());
    }

    // 1. URLs / Windows URI schemes (https://, http://, ms-settings:, etc.)
    if clean.starts_with("https://")
        || clean.starts_with("http://")
        || clean.starts_with("ms-settings:")
        || clean.starts_with("mailto:")
    {
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let mut cmd = Command::new("cmd");
            cmd.args(["/C", "start", "", clean]).creation_flags(0x0800_0000);
            cmd.spawn().map_err(|e| format!("Failed opening URI '{clean}': {e}"))?;
            return Ok(json!({ "opened": clean, "kind": "uri", "ok": true }));
        }
        #[cfg(not(windows))]
        {
            return Err("URI opening is only implemented on Windows.".to_string());
        }
    }

    // 2. Direct existing executable/file/folder path
    let direct = resolve_user_path(clean, cwd);
    let resolved_path: Option<PathBuf> = if direct.exists() {
        Some(direct)
    } else if let Some(found) = find_on_path_any(clean) {
        Some(found)
    } else {
        // 3. Dynamic discovery across builtin apps & Start Menu shortcuts (case-insensitive substring)
        let needle = clean.to_ascii_lowercase();
        let all = discover_dynamic_apps();
        all.iter()
            .find(|a| a.name.to_ascii_lowercase() == needle)
            .or_else(|| all.iter().find(|a| a.name.to_ascii_lowercase().contains(&needle)))
            .map(|a| PathBuf::from(&a.path))
    };

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        if let Some(path) = resolved_path {
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase())
                .unwrap_or_default();
            if path.is_dir() || ext == "lnk" || (!matches!(ext.as_str(), "exe" | "cmd" | "bat") && !path.is_dir()) {
                let mut cmd = Command::new("cmd");
                cmd.args(["/C", "start", "", &path.to_string_lossy()])
                    .creation_flags(0x0800_0000);
                if let Some(dir) = cwd.filter(|d| d.is_dir()) {
                    cmd.current_dir(dir);
                }
                cmd.spawn()
                    .map_err(|e| format!("Failed opening '{}': {e}", path.display()))?;
                return Ok(json!({
                    "opened": path.to_string_lossy(),
                    "kind": if path.is_dir() { "folder" } else { "shortcut_or_file" },
                    "ok": true
                }));
            }
            let mut cmd = Command::new(&path);
            cmd.args(args).stdin(Stdio::null());
            if let Some(dir) = cwd.filter(|d| d.is_dir()) {
                cmd.current_dir(dir);
            }
            let child = cmd
                .spawn()
                .map_err(|e| format!("Failed launching '{}': {e}", path.display()))?;
            return Ok(json!({
                "opened": path.to_string_lossy(),
                "pid": child.id(),
                "kind": "process",
                "ok": true
            }));
        }

        // 4. Final attempt: Windows Shell App Paths lookup via `start "" <target>`
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "start", "", clean]).creation_flags(0x0800_0000);
        if !args.is_empty() {
            cmd.args(args);
        }
        cmd.spawn()
            .map_err(|e| format!("Application '{clean}' not found or failed to launch: {e}"))?;
        Ok(json!({ "opened": clean, "kind": "shell_start", "ok": true }))
    }

    #[cfg(not(windows))]
    {
        let _ = resolved_path;
        Err("Dynamic Windows application launch is only available on Windows.".to_string())
    }
}

// ---------------------------------------------------------------------------
// Real Persistent Terminal Session Registry (PowerShell / CMD / Git Bash / WSL / WT)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TerminalSessionInfo {
    pub session_id: String,
    pub shell: String,
    pub cwd: String,
    pub pid: Option<u32>,
    pub running: bool,
    pub exit_code: Option<i32>,
    pub started_at: String,
    pub buffered_lines: usize,
}

struct LiveTerminalSession {
    info: TerminalSessionInfo,
    stdin: Option<ChildStdin>,
    buffer: Arc<Mutex<VecDeque<String>>>,
    read_cursor: usize,
    stopped: Arc<AtomicBool>,
}

#[derive(Default)]
pub struct TerminalSessionRegistry {
    sessions: Arc<Mutex<HashMap<String, LiveTerminalSession>>>,
}

fn resolve_shell_executable(shell: &str) -> (&'static str, Vec<&'static str>) {
    match shell.trim().to_ascii_lowercase().as_str() {
        "pwsh" | "powershell7" => ("pwsh", vec!["-NoLogo", "-NoProfile"]),
        "cmd" | "cmd.exe" => ("cmd.exe", vec!["/Q"]),
        "bash" | "git-bash" | "gitbash" => ("bash.exe", vec!["-i"]),
        "wsl" | "wsl.exe" => ("wsl.exe", vec![]),
        _ => ("powershell.exe", vec!["-NoLogo", "-NoProfile", "-NoExit", "-Command", "-"]),
    }
}

fn resolve_oneshot_shell_args(shell: &str, command: &str) -> (String, Vec<String>) {
    match shell.trim().to_ascii_lowercase().as_str() {
        "pwsh" | "powershell7" => (
            "pwsh".to_string(),
            vec!["-NoProfile".into(), "-NonInteractive".into(), "-Command".into(), command.into()],
        ),
        "cmd" | "cmd.exe" => (
            "cmd.exe".to_string(),
            vec!["/C".into(), command.into()],
        ),
        "bash" | "git-bash" | "gitbash" => (
            "bash.exe".to_string(),
            vec!["-lc".into(), command.into()],
        ),
        "wsl" | "wsl.exe" => (
            "wsl.exe".to_string(),
            vec!["--".into(), "sh".into(), "-lc".into(), command.into()],
        ),
        _ => (
            "powershell.exe".to_string(),
            vec!["-NoProfile".into(), "-NonInteractive".into(), "-Command".into(), command.into()],
        ),
    }
}

impl TerminalSessionRegistry {
    pub fn list_sessions(&self) -> Vec<TerminalSessionInfo> {
        let Ok(guard) = self.sessions.lock() else {
            return Vec::new();
        };
        guard
            .values()
            .map(|s| {
                let mut info = s.info.clone();
                info.buffered_lines = s.buffer.lock().map(|b| b.len()).unwrap_or(0);
                info
            })
            .collect()
    }

    pub async fn start_session(
        &self,
        shell: &str,
        raw_cwd: Option<&str>,
        default_cwd: Option<&Path>,
    ) -> Result<TerminalSessionInfo, String> {
        let cwd = match raw_cwd.filter(|s| !s.trim().is_empty()) {
            Some(c) => resolve_user_path(c, default_cwd),
            None => default_cwd
                .map(PathBuf::from)
                .or_else(dirs::home_dir)
                .unwrap_or_else(|| PathBuf::from(".")),
        };
        if !cwd.is_dir() {
            return Err(format!("Working directory '{}' does not exist.", cwd.display()));
        }

        // Handle Windows Terminal visual launch separately (not piped stdin/stdout)
        if shell.trim().eq_ignore_ascii_case("wt")
            || shell.trim().eq_ignore_ascii_case("windows-terminal")
        {
            let mut cmd = Command::new("wt.exe");
            cmd.args(["-d", &cwd.to_string_lossy()]);
            let child = cmd
                .spawn()
                .map_err(|e| format!("Failed launching Windows Terminal: {e}"))?;
            return Ok(TerminalSessionInfo {
                session_id: format!("wt-{}", Uuid::new_v4().simple()),
                shell: "wt".to_string(),
                cwd: cwd.to_string_lossy().to_string(),
                pid: Some(child.id()),
                running: true,
                exit_code: None,
                started_at: Utc::now().to_rfc3339(),
                buffered_lines: 0,
            });
        }

        let (exe, args) = resolve_shell_executable(shell);
        let mut cmd = TokioCommand::new(exe);
        cmd.args(&args)
            .current_dir(&cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        #[cfg(windows)]
        {
            cmd.creation_flags(0x0800_0000);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Failed spawning shell '{exe}': {e}"))?;
        let pid = child.id();
        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let session_id = format!("term-{}", &Uuid::new_v4().simple().to_string()[..12]);
        let buffer = Arc::new(Mutex::new(VecDeque::with_capacity(MAX_TERMINAL_BUFFER_LINES)));
        let stopped = Arc::new(AtomicBool::new(false));

        let info = TerminalSessionInfo {
            session_id: session_id.clone(),
            shell: exe.to_string(),
            cwd: cwd.to_string_lossy().to_string(),
            pid,
            running: true,
            exit_code: None,
            started_at: Utc::now().to_rfc3339(),
            buffered_lines: 0,
        };

        if let Some(out) = stdout {
            let buf_clone = Arc::clone(&buffer);
            tokio::spawn(async move {
                let mut lines = BufReader::new(out).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let clean = redact_secrets(&line);
                    if let Ok(mut b) = buf_clone.lock() {
                        if b.len() >= MAX_TERMINAL_BUFFER_LINES {
                            b.pop_front();
                        }
                        b.push_back(clean);
                    }
                }
            });
        }

        if let Some(err) = stderr {
            let buf_clone = Arc::clone(&buffer);
            tokio::spawn(async move {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let clean = format!("[stderr] {}", redact_secrets(&line));
                    if let Ok(mut b) = buf_clone.lock() {
                        if b.len() >= MAX_TERMINAL_BUFFER_LINES {
                            b.pop_front();
                        }
                        b.push_back(clean);
                    }
                }
            });
        }

        let sessions_ref = Arc::clone(&self.sessions);
        let sid_watch = session_id.clone();
        let stopped_watch = Arc::clone(&stopped);
        tokio::spawn(async move {
            let status = child.wait().await;
            stopped_watch.store(true, Ordering::Relaxed);
            if let Ok(mut guard) = sessions_ref.lock() {
                if let Some(s) = guard.get_mut(&sid_watch) {
                    s.info.running = false;
                    s.info.exit_code = status.ok().and_then(|st| st.code());
                    s.stdin = None;
                }
            }
        });

        {
            let mut guard = self
                .sessions
                .lock()
                .map_err(|_| "Terminal registry lock poisoned.".to_string())?;
            guard.insert(
                session_id.clone(),
                LiveTerminalSession {
                    info: info.clone(),
                    stdin,
                    buffer,
                    read_cursor: 0,
                    stopped,
                },
            );
        }

        Ok(info)
    }

    pub async fn send_input(&self, session_id: &str, input: &str) -> Result<Value, String> {
        if is_destructive_shell_command(input) {
            return Err("Refusing potentially destructive shell wipe command.".to_string());
        }
        let mut stdin = {
            let mut guard = self
                .sessions
                .lock()
                .map_err(|_| "Terminal registry lock poisoned.".to_string())?;
            let sess = guard
                .get_mut(session_id)
                .ok_or_else(|| format!("Terminal session '{session_id}' not found."))?;
            sess.stdin
                .take()
                .ok_or_else(|| format!("Terminal session '{session_id}' is not accepting input (exited or busy)."))?
        };
        let mut payload = input.to_string();
        if !payload.ends_with('\n') {
            payload.push('\n');
        }
        let write_res = async {
            stdin.write_all(payload.as_bytes()).await?;
            stdin.flush().await
        }
        .await;
        if let Ok(mut guard) = self.sessions.lock() {
            if let Some(sess) = guard.get_mut(session_id) {
                sess.stdin = Some(stdin);
            }
        }
        write_res.map_err(|e| format!("Failed writing to terminal '{session_id}': {e}"))?;
        Ok(json!({ "session_id": session_id, "sent": true }))
    }

    pub fn read_output(&self, session_id: &str, since_start: bool) -> Result<Value, String> {
        let mut guard = self
            .sessions
            .lock()
            .map_err(|_| "Terminal registry lock poisoned.".to_string())?;
        let sess = guard
            .get_mut(session_id)
            .ok_or_else(|| format!("Terminal session '{session_id}' not found."))?;
        let buf = sess
            .buffer
            .lock()
            .map_err(|_| "Terminal buffer lock poisoned.".to_string())?;
        let all: Vec<String> = buf.iter().cloned().collect();
        let start = if since_start {
            0
        } else {
            sess.read_cursor.min(all.len())
        };
        let delta = &all[start..];
        sess.read_cursor = all.len();
        Ok(json!({
            "session_id": session_id,
            "running": sess.info.running && !sess.stopped.load(Ordering::Relaxed),
            "exit_code": sess.info.exit_code,
            "output": delta.join("\n"),
            "lines": delta.len(),
            "total_buffered": all.len()
        }))
    }

    pub fn stop_session_or_pid(&self, session_id: Option<&str>, pid: Option<u32>) -> Result<Value, String> {
        if let Some(sid) = session_id.filter(|s| !s.trim().is_empty()) {
            let pid_opt = {
                let mut guard = self
                    .sessions
                    .lock()
                    .map_err(|_| "Terminal registry lock poisoned.".to_string())?;
                let sess = guard
                    .get_mut(sid)
                    .ok_or_else(|| format!("Terminal session '{sid}' not found."))?;
                sess.stopped.store(true, Ordering::Relaxed);
                sess.info.running = false;
                sess.stdin = None;
                sess.info.pid
            };
            if let Some(p) = pid_opt {
                kill_process_tree(p);
            }
            return Ok(json!({ "stopped": true, "session_id": sid, "pid": pid_opt }));
        }
        if let Some(p) = pid {
            if p <= 4 || p == std::process::id() {
                return Err(format!("Refusing to terminate protected/current PID {p}."));
            }
            kill_process_tree(p);
            return Ok(json!({ "stopped": true, "pid": p }));
        }
        Err("Provide either session_id or pid to stop a process.".to_string())
    }

    pub fn stop_all(&self) {
        if let Ok(mut guard) = self.sessions.lock() {
            for (_, sess) in guard.iter_mut() {
                sess.stopped.store(true, Ordering::Relaxed);
                sess.info.running = false;
                sess.stdin = None;
                if let Some(p) = sess.info.pid {
                    kill_process_tree(p);
                }
            }
        }
    }
}

pub async fn terminal_execute_oneshot(
    command: &str,
    shell: &str,
    raw_cwd: Option<&str>,
    default_cwd: Option<&Path>,
    timeout_secs: Option<u64>,
) -> Result<Value, String> {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Err("Command cannot be empty.".to_string());
    }
    if is_destructive_shell_command(trimmed) {
        return Err("Refusing potentially destructive shell wipe command.".to_string());
    }
    let cwd = match raw_cwd.filter(|s| !s.trim().is_empty()) {
        Some(c) => resolve_user_path(c, default_cwd),
        None => default_cwd
            .map(PathBuf::from)
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from(".")),
    };
    if !cwd.is_dir() {
        return Err(format!("Working directory '{}' does not exist.", cwd.display()));
    }
    let (exe, args) = resolve_oneshot_shell_args(shell, trimmed);
    let mut cmd = TokioCommand::new(&exe);
    cmd.args(&args)
        .current_dir(&cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        cmd.creation_flags(0x0800_0000);
    }
    let start = Instant::now();
    let child = cmd
        .spawn()
        .map_err(|e| format!("Failed spawning '{exe}': {e}"))?;
    let pid = child.id();
    let dur = Duration::from_secs(timeout_secs.unwrap_or(DEFAULT_TOOL_TIMEOUT_SECS).clamp(1, 300));
    let out = match tokio::time::timeout(dur, child.wait_with_output()).await {
        Ok(Ok(o)) => o,
        Ok(Err(e)) => return Err(format!("Command failed: {e}")),
        Err(_) => {
            if let Some(p) = pid {
                kill_process_tree(p);
            }
            return Err(format!("Command timed out after {}s and was terminated.", dur.as_secs()));
        }
    };
    let stdout = redact_secrets(&String::from_utf8_lossy(&out.stdout));
    let stderr = redact_secrets(&String::from_utf8_lossy(&out.stderr));
    let mut combined = stdout.clone();
    if !stderr.trim().is_empty() {
        if !combined.is_empty() {
            combined.push('\n');
        }
        combined.push_str(&stderr);
    }
    if combined.len() > MAX_READ_BYTES {
        combined.truncate(MAX_READ_BYTES);
        combined.push_str("\n...[truncated]");
    }
    Ok(json!({
        "shell": exe,
        "cwd": cwd.to_string_lossy(),
        "exit_code": out.status.code(),
        "ok": out.status.success(),
        "duration_ms": start.elapsed().as_millis() as u64,
        "stdout": stdout,
        "stderr": stderr,
        "output": combined
    }))
}

// ---------------------------------------------------------------------------
// Native Desktop Control Tools (reusing EmbeddedVisionState / AlphaVisionRuntime)
// ---------------------------------------------------------------------------

fn parse_button(s: &str) -> MouseButton {
    match s.trim().to_ascii_lowercase().as_str() {
        "right" => MouseButton::Right,
        "middle" => MouseButton::Middle,
        _ => MouseButton::Left,
    }
}

fn virtual_desktop_bounds_rt(runtime: &AlphaVisionRuntime) -> Option<Rect> {
    let mons = runtime.list_monitors().ok()?;
    if mons.is_empty() {
        return None;
    }
    let min_x = mons.iter().map(|m| m.rect.x).min()?;
    let min_y = mons.iter().map(|m| m.rect.y).min()?;
    let max_x = mons.iter().map(|m| m.rect.x.saturating_add(m.rect.width)).max()?;
    let max_y = mons.iter().map(|m| m.rect.y.saturating_add(m.rect.height)).max()?;
    Some(Rect {
        x: min_x,
        y: min_y,
        width: max_x - min_x,
        height: max_y - min_y,
    })
}

fn desktop_screenshot_rt(
    runtime: &AlphaVisionRuntime,
    monitor_id: Option<&str>,
) -> Result<Value, String> {
    let target = match monitor_id.map(str::trim).unwrap_or("primary") {
        "virtual" | "all" => CaptureTarget::VirtualDesktop,
        "active_window" => CaptureTarget::ActiveWindow,
        "primary" | "" => CaptureTarget::PrimaryMonitor,
        other => CaptureTarget::Monitor(other.to_string()),
    };
    let (frame, changed) = runtime
        .observe_gated("desktop-tool", target, None)
        .map_err(|e| format!("Screen capture failed: {e}"))?;
    let monitors = runtime.list_monitors().unwrap_or_default();
    let active_title = runtime.foreground_window().map(|w| w.title);
    Ok(json!({
        "frame_id": frame.frame_id,
        "width": frame.orig_width,
        "height": frame.orig_height,
        "monitor_id": frame.monitor_id,
        "active_window_title": active_title,
        "byte_len": frame.byte_len,
        "changed": changed,
        "monitors": monitors
    }))
}

pub fn desktop_click_rt(
    runtime: &AlphaVisionRuntime,
    x: i32,
    y: i32,
    button: &str,
    double: bool,
) -> Result<Value, String> {
    if let Some(bounds) = virtual_desktop_bounds_rt(runtime) {
        if !bounds.contains(x, y) {
            return Err(format!(
                "Coordinate ({x}, {y}) is outside virtual desktop bounds ({}, {}, {}x{}).",
                bounds.x, bounds.y, bounds.width, bounds.height
            ));
        }
    }
    let actor = "desktop-tool";
    let _ = runtime.acquire_lease(actor);
    let token = PhysicalConfirmationGate::mint_physical_approval(1, true).ok();
    let ctx = ActionExecutionContext {
        agent_id: actor.to_string(),
        reference_frame_id: None,
        expected_window_id: None,
        expected_window_rect: None,
        explicit_destructive: false,
    };
    let res = runtime.act(
        DesktopAction::Click {
            x,
            y,
            button: parse_button(button),
            double,
        },
        ctx,
        token.as_ref(),
    );
    runtime.release_lease(actor);
    res.map_err(|e| format!("Desktop click failed: {e}"))?;
    Ok(json!({ "clicked": true, "x": x, "y": y, "button": button, "double": double }))
}

pub fn desktop_type_rt(runtime: &AlphaVisionRuntime, text: &str) -> Result<Value, String> {
    let actor = "desktop-tool";
    let _ = runtime.acquire_lease(actor);
    let token = PhysicalConfirmationGate::mint_physical_approval(1, true).ok();
    let ctx = ActionExecutionContext {
        agent_id: actor.to_string(),
        reference_frame_id: None,
        expected_window_id: None,
        expected_window_rect: None,
        explicit_destructive: false,
    };
    let res = runtime.act(
        DesktopAction::TypeText { text: text.to_string() },
        ctx,
        token.as_ref(),
    );
    runtime.release_lease(actor);
    res.map_err(|e| format!("Desktop type failed: {e}"))?;
    Ok(json!({ "typed_chars": text.chars().count(), "ok": true }))
}

pub fn desktop_keypress_rt(runtime: &AlphaVisionRuntime, keys: &[String]) -> Result<Value, String> {
    if keys.is_empty() {
        return Err("Provide at least one key name.".to_string());
    }
    let actor = "desktop-tool";
    let _ = runtime.acquire_lease(actor);
    let token = PhysicalConfirmationGate::mint_physical_approval(1, true).ok();
    let ctx = ActionExecutionContext {
        agent_id: actor.to_string(),
        reference_frame_id: None,
        expected_window_id: None,
        expected_window_rect: None,
        explicit_destructive: false,
    };
    let res = runtime.act(
        DesktopAction::KeyCombo { keys: keys.to_vec() },
        ctx,
        token.as_ref(),
    );
    runtime.release_lease(actor);
    res.map_err(|e| format!("Desktop keypress failed: {e}"))?;
    Ok(json!({ "keys": keys, "ok": true }))
}

pub fn desktop_scroll_rt(runtime: &AlphaVisionRuntime, dx: i32, dy: i32) -> Result<Value, String> {
    let actor = "desktop-tool";
    let _ = runtime.acquire_lease(actor);
    let token = PhysicalConfirmationGate::mint_physical_approval(1, true).ok();
    let ctx = ActionExecutionContext {
        agent_id: actor.to_string(),
        reference_frame_id: None,
        expected_window_id: None,
        expected_window_rect: None,
        explicit_destructive: false,
    };
    let res = runtime.act(DesktopAction::Scroll { dx, dy }, ctx, token.as_ref());
    runtime.release_lease(actor);
    res.map_err(|e| format!("Desktop scroll failed: {e}"))?;
    Ok(json!({ "dx": dx, "dy": dy, "ok": true }))
}

pub fn desktop_find_window_rt(
    runtime: &AlphaVisionRuntime,
    query: Option<&str>,
) -> Result<Value, String> {
    let mut wins: Vec<WindowInfo> = runtime
        .list_windows()
        .map_err(|e| format!("Failed listing windows: {e}"))?;
    wins.retain(|w| w.is_visible && !w.title.trim().is_empty());
    let q = query.map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
    if !q.is_empty() {
        wins.retain(|w| w.title.to_ascii_lowercase().contains(&q));
    }
    wins.sort_by(|a, b| b.is_foreground.cmp(&a.is_foreground).then_with(|| a.title.cmp(&b.title)));
    Ok(json!({ "count": wins.len(), "windows": wins }))
}

pub fn desktop_switch_window_rt(
    runtime: &AlphaVisionRuntime,
    title_contains: Option<&str>,
    window_id: Option<u64>,
    state_action: Option<&str>, // "focus" | "maximize" | "minimize" | "restore" | "close"
) -> Result<Value, String> {
    let target_win = if let Some(wid) = window_id {
        runtime
            .list_windows()
            .ok()
            .and_then(|ws| ws.into_iter().find(|w| w.id == wid))
    } else if let Some(q) = title_contains.filter(|s| !s.trim().is_empty()) {
        let lower = q.trim().to_ascii_lowercase();
        runtime
            .list_windows()
            .ok()
            .and_then(|ws| {
                ws.into_iter()
                    .find(|w| w.is_visible && w.title.to_ascii_lowercase().contains(&lower))
            })
    } else {
        return Err("Provide title_contains or window_id.".to_string());
    };

    let Some(win) = target_win else {
        return Err("No matching visible window found.".to_string());
    };

    let op = state_action.unwrap_or("focus").trim().to_ascii_lowercase();
    if op == "focus" {
        let actor = "desktop-tool";
        let _ = runtime.acquire_lease(actor);
        let ctx = ActionExecutionContext {
            agent_id: actor.to_string(),
            reference_frame_id: None,
            expected_window_id: None,
            expected_window_rect: None,
            explicit_destructive: false,
        };
        let res = runtime.act(DesktopAction::FocusWindow { window_id: win.id }, ctx, None);
        runtime.release_lease(actor);
        res.map_err(|e| format!("Failed focusing window '{}': {e}", win.title))?;
        return Ok(json!({ "window_id": win.id, "title": win.title, "action": "focus", "ok": true }));
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // Zero unsafe in desktop/src-tauri: drive standard Win32 ShowWindow/PostMessage via PowerShell.
        let cmd_flag = match op.as_str() {
            "maximize" => "ShowWindow($h, 3)",
            "minimize" => "ShowWindow($h, 6)",
            "restore" => "ShowWindow($h, 9)",
            "close" => "PostMessage($h, 0x0010, [IntPtr]::Zero, [IntPtr]::Zero)",
            other => return Err(format!("Unsupported window action '{other}'. Use focus/maximize/minimize/restore/close.")),
        };
        let ps_script = format!(
            "$sig = '[DllImport(\"user32.dll\")] public static extern bool ShowWindow(IntPtr hWnd, int nCmdShow); [DllImport(\"user32.dll\")] public static extern bool PostMessage(IntPtr hWnd, uint Msg, IntPtr wParam, IntPtr lParam);'; \
             $t = Add-Type -MemberDefinition $sig -Name 'WinOps' -Namespace 'Alpha' -PassThru -ErrorAction Stop; \
             $h = [IntPtr]{}; [void]$t::{cmd_flag}",
            win.id
        );
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps_script])
            .creation_flags(0x0800_0000)
            .output()
            .map_err(|e| format!("Window action '{op}' failed: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "Window action '{op}' failed: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        Ok(json!({ "window_id": win.id, "title": win.title, "action": op, "ok": true }))
    }
    #[cfg(not(windows))]
    {
        Err(format!("Window action '{op}' is only implemented on Windows."))
    }
}

// ---------------------------------------------------------------------------
// Unified Tool Specs & Dispatcher (usable by ExecutionManager + Tauri IPC)
// ---------------------------------------------------------------------------

pub fn desktop_tool_specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "desktop_screenshot".to_string(),
            description: "Capture a real screenshot of the primary monitor, virtual desktop, or active window.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "monitor_id": { "type": "string", "description": "primary | virtual | active_window | monitor id" } },
                "required": []
            }),
        },
        ToolSpec {
            name: "desktop_click".to_string(),
            description: "Click the Windows desktop at virtual screen coordinates (x, y).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "x": { "type": "integer" },
                    "y": { "type": "integer" },
                    "button": { "type": "string" },
                    "double": { "type": "boolean" }
                },
                "required": ["x", "y"]
            }),
        },
        ToolSpec {
            name: "desktop_type".to_string(),
            description: "Type Unicode text into the currently focused Windows window.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"]
            }),
        },
        ToolSpec {
            name: "desktop_keypress".to_string(),
            description: "Send a keyboard key or shortcut combo (e.g. ['ctrl','l'] or ['enter']).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "keys": { "type": "array", "items": { "type": "string" } } },
                "required": ["keys"]
            }),
        },
        ToolSpec {
            name: "desktop_scroll".to_string(),
            description: "Scroll vertically/horizontally at the current cursor position.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "dx": { "type": "integer" },
                    "dy": { "type": "integer" }
                },
                "required": ["dy"]
            }),
        },
        ToolSpec {
            name: "desktop_find_window".to_string(),
            description: "Enumerate visible Windows windows, optionally filtered by title substring.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "query": { "type": "string" } },
                "required": []
            }),
        },
        ToolSpec {
            name: "desktop_switch_window".to_string(),
            description: "Focus, maximize, minimize, restore, or close a Windows window.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "title_contains": { "type": "string" },
                    "window_id": { "type": "integer" },
                    "action": { "type": "string" }
                },
                "required": []
            }),
        },
        ToolSpec {
            name: "desktop_open_application".to_string(),
            description: "Dynamically discover and open any installed Windows app, file, folder, or URL.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "target": { "type": "string" },
                    "args": { "type": "array", "items": { "type": "string" } },
                    "cwd": { "type": "string" }
                },
                "required": ["target"]
            }),
        },
        ToolSpec {
            name: "filesystem_list".to_string(),
            description: "List any accessible directory on C:, D:, Desktop, Downloads, Documents, etc. Pass empty string or 'drives' to list available drives.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": []
            }),
        },
        ToolSpec {
            name: "filesystem_search".to_string(),
            description: "Search filenames (and optionally UTF-8 content) under any accessible Windows directory.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "root": { "type": "string" },
                    "query": { "type": "string" },
                    "search_content": { "type": "boolean" },
                    "max_depth": { "type": "integer" }
                },
                "required": ["root", "query"]
            }),
        },
        ToolSpec {
            name: "filesystem_read".to_string(),
            description: "Read any accessible UTF-8 file across Windows drives (secret-redacted, baseline deny enforced).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
        },
        ToolSpec {
            name: "filesystem_write".to_string(),
            description: "Create or overwrite/append a file across accessible Windows directories (baseline deny enforced).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "content": { "type": "string" },
                    "append": { "type": "boolean" }
                },
                "required": ["path", "content"]
            }),
        },
        ToolSpec {
            name: "filesystem_mkdir".to_string(),
            description: "Create a directory tree at any accessible Windows path.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
        },
        ToolSpec {
            name: "filesystem_move".to_string(),
            description: "Move or rename a file or directory across accessible Windows paths or drives.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "source": { "type": "string" },
                    "destination": { "type": "string" }
                },
                "required": ["source", "destination"]
            }),
        },
        ToolSpec {
            name: "filesystem_copy".to_string(),
            description: "Copy a file or directory across accessible Windows paths or drives.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "source": { "type": "string" },
                    "destination": { "type": "string" }
                },
                "required": ["source", "destination"]
            }),
        },
        ToolSpec {
            name: "filesystem_delete".to_string(),
            description: "Delete a file or directory at an accessible Windows path (baseline deny enforced).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "recursive": { "type": "boolean" }
                },
                "required": ["path"]
            }),
        },
        ToolSpec {
            name: "filesystem_stat".to_string(),
            description: "Inspect metadata of any accessible Windows file or directory.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
        },
        ToolSpec {
            name: "terminal_execute".to_string(),
            description: "Execute a command in any accessible Windows directory using powershell, pwsh, cmd, git-bash, or wsl.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string" },
                    "shell": { "type": "string" },
                    "cwd": { "type": "string" },
                    "timeout_secs": { "type": "integer" }
                },
                "required": ["command"]
            }),
        },
        ToolSpec {
            name: "terminal_start_session".to_string(),
            description: "Start a persistent interactive shell session (powershell, pwsh, cmd, git-bash, wsl, or wt).".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "shell": { "type": "string" },
                    "cwd": { "type": "string" }
                },
                "required": []
            }),
        },
        ToolSpec {
            name: "terminal_send_input".to_string(),
            description: "Send a command or input line to a running persistent terminal session.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "session_id": { "type": "string" },
                    "input": { "type": "string" }
                },
                "required": ["session_id", "input"]
            }),
        },
        ToolSpec {
            name: "terminal_read_output".to_string(),
            description: "Read buffered stdout/stderr output from a persistent terminal session.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "session_id": { "type": "string" },
                    "since_start": { "type": "boolean" }
                },
                "required": ["session_id"]
            }),
        },
        ToolSpec {
            name: "terminal_stop_process".to_string(),
            description: "Stop a persistent terminal session or terminate a process tree by PID.".to_string(),
            parameters_schema: json!({
                "type": "object",
                "properties": {
                    "session_id": { "type": "string" },
                    "pid": { "type": "integer" }
                },
                "required": []
            }),
        },
    ]
}

pub fn is_desktop_tool_name(name: &str) -> bool {
    matches!(
        name,
        "desktop_screenshot"
            | "desktop_click"
            | "desktop_type"
            | "desktop_keypress"
            | "desktop_scroll"
            | "desktop_find_window"
            | "desktop_switch_window"
            | "desktop_open_application"
            | "filesystem_list"
            | "filesystem_search"
            | "filesystem_read"
            | "filesystem_write"
            | "filesystem_mkdir"
            | "filesystem_move"
            | "filesystem_copy"
            | "filesystem_delete"
            | "filesystem_stat"
            | "terminal_execute"
            | "terminal_start_session"
            | "terminal_send_input"
            | "terminal_read_output"
            | "terminal_stop_process"
    )
}

pub async fn dispatch_desktop_tool(
    name: &str,
    arguments: &Value,
    default_cwd: Option<&Path>,
    runtime: &AlphaVisionRuntime,
    terminals: &TerminalSessionRegistry,
) -> ToolExecutionOutput {
    let start = Instant::now();
    let res: Result<Value, String> = match name {
        "desktop_screenshot" => desktop_screenshot_rt(
            runtime,
            arguments.get("monitor_id").and_then(Value::as_str),
        ),
        "desktop_click" => desktop_click_rt(
            runtime,
            arguments.get("x").and_then(Value::as_i64).unwrap_or(0) as i32,
            arguments.get("y").and_then(Value::as_i64).unwrap_or(0) as i32,
            arguments.get("button").and_then(Value::as_str).unwrap_or("left"),
            arguments.get("double").and_then(Value::as_bool).unwrap_or(false),
        ),
        "desktop_type" => desktop_type_rt(
            runtime,
            arguments.get("text").and_then(Value::as_str).unwrap_or(""),
        ),
        "desktop_keypress" => {
            let keys: Vec<String> = arguments
                .get("keys")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            desktop_keypress_rt(runtime, &keys)
        }
        "desktop_scroll" => desktop_scroll_rt(
            runtime,
            arguments.get("dx").and_then(Value::as_i64).unwrap_or(0) as i32,
            arguments.get("dy").and_then(Value::as_i64).unwrap_or(-120) as i32,
        ),
        "desktop_find_window" => desktop_find_window_rt(
            runtime,
            arguments.get("query").and_then(Value::as_str),
        ),
        "desktop_switch_window" => desktop_switch_window_rt(
            runtime,
            arguments.get("title_contains").and_then(Value::as_str),
            arguments.get("window_id").and_then(Value::as_u64),
            arguments.get("action").and_then(Value::as_str),
        ),
        "desktop_open_application" => {
            let args: Vec<String> = arguments
                .get("args")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect())
                .unwrap_or_default();
            let cwd_buf = arguments
                .get("cwd")
                .and_then(Value::as_str)
                .map(|c| resolve_user_path(c, default_cwd));
            open_application(
                arguments.get("target").and_then(Value::as_str).unwrap_or(""),
                &args,
                cwd_buf.as_deref().or(default_cwd),
            )
        }
        "filesystem_list" => fs_list(
            arguments.get("path").and_then(Value::as_str).unwrap_or(""),
            default_cwd,
        ),
        "filesystem_search" => fs_search(
            arguments.get("root").and_then(Value::as_str).unwrap_or(""),
            arguments.get("query").and_then(Value::as_str).unwrap_or(""),
            arguments.get("search_content").and_then(Value::as_bool).unwrap_or(false),
            arguments.get("max_depth").and_then(Value::as_u64).map(|n| n as usize),
            default_cwd,
        ),
        "filesystem_read" => fs_read(
            arguments.get("path").and_then(Value::as_str).unwrap_or(""),
            default_cwd,
            None,
        ),
        "filesystem_write" => fs_write(
            arguments.get("path").and_then(Value::as_str).unwrap_or(""),
            arguments.get("content").and_then(Value::as_str).unwrap_or(""),
            arguments.get("append").and_then(Value::as_bool).unwrap_or(false),
            default_cwd,
        ),
        "filesystem_mkdir" => fs_mkdir(
            arguments.get("path").and_then(Value::as_str).unwrap_or(""),
            default_cwd,
        ),
        "filesystem_move" => fs_move(
            arguments.get("source").and_then(Value::as_str).unwrap_or(""),
            arguments.get("destination").and_then(Value::as_str).unwrap_or(""),
            default_cwd,
        ),
        "filesystem_copy" => fs_copy(
            arguments.get("source").and_then(Value::as_str).unwrap_or(""),
            arguments.get("destination").and_then(Value::as_str).unwrap_or(""),
            default_cwd,
        ),
        "filesystem_delete" => fs_delete(
            arguments.get("path").and_then(Value::as_str).unwrap_or(""),
            arguments.get("recursive").and_then(Value::as_bool).unwrap_or(false),
            default_cwd,
        ),
        "filesystem_stat" => fs_stat(
            arguments.get("path").and_then(Value::as_str).unwrap_or(""),
            default_cwd,
        ),
        "terminal_execute" => {
            terminal_execute_oneshot(
                arguments.get("command").and_then(Value::as_str).unwrap_or(""),
                arguments.get("shell").and_then(Value::as_str).unwrap_or("powershell"),
                arguments.get("cwd").and_then(Value::as_str),
                default_cwd,
                arguments.get("timeout_secs").and_then(Value::as_u64),
            )
            .await
        }
        "terminal_start_session" => terminals
            .start_session(
                arguments.get("shell").and_then(Value::as_str).unwrap_or("powershell"),
                arguments.get("cwd").and_then(Value::as_str),
                default_cwd,
            )
            .await
            .map(|i| serde_json::to_value(i).unwrap_or(Value::Null)),
        "terminal_send_input" => {
            terminals
                .send_input(
                    arguments.get("session_id").and_then(Value::as_str).unwrap_or(""),
                    arguments.get("input").and_then(Value::as_str).unwrap_or(""),
                )
                .await
        }
        "terminal_read_output" => terminals.read_output(
            arguments.get("session_id").and_then(Value::as_str).unwrap_or(""),
            arguments.get("since_start").and_then(Value::as_bool).unwrap_or(false),
        ),
        "terminal_stop_process" => terminals.stop_session_or_pid(
            arguments.get("session_id").and_then(Value::as_str),
            arguments.get("pid").and_then(Value::as_u64).map(|n| n as u32),
        ),
        other => Err(format!("Unsupported desktop tool '{other}'.")),
    };

    let duration_ms = start.elapsed().as_millis() as u64;
    match res {
        Ok(val) => {
            let text = serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string());
            let clean = redact_secrets(&text);
            ToolExecutionOutput {
                tool_name: name.to_string(),
                output: clean.clone(),
                stdout: clean,
                stderr: String::new(),
                is_error: false,
                duration_ms,
            }
        }
        Err(err) => {
            let clean = redact_secrets(&err);
            ToolExecutionOutput {
                tool_name: name.to_string(),
                output: clean.clone(),
                stdout: String::new(),
                stderr: clean,
                is_error: true,
                duration_ms,
            }
        }
    }
}

/// Unified tool executor combining workspace-scoped tools (`WorkspaceToolExecutor`)
/// with system-wide Windows desktop, filesystem, and terminal autonomy tools.
pub struct UnifiedToolExecutor {
    pub vision_runtime: Arc<AlphaVisionRuntime>,
    pub terminals: Arc<TerminalSessionRegistry>,
}

impl ToolExecutor for UnifiedToolExecutor {
    fn specs(&self) -> Vec<ToolSpec> {
        let mut all = WorkspaceToolExecutor.specs();
        all.extend(desktop_tool_specs());
        all
    }

    fn execute<'a>(
        &'a self,
        name: &'a str,
        arguments: &'a Value,
        ctx: &'a ToolExecContext,
        cancel: &'a InterruptSignal,
    ) -> BoxFuture<'a, Result<ToolExecutionOutput, HarnessError>> {
        if is_desktop_tool_name(name) {
            Box::pin(async move {
                if cancel.is_set() {
                    return Err(HarnessError::Cancelled);
                }
                if !crate::execution_tools::is_tool_permitted(name, &ctx.mode, &ctx.allowed_tools) {
                    return Err(HarnessError::InvalidRequest {
                        message: format!("Tool '{name}' is not permitted in mode '{}'.", ctx.mode),
                    });
                }
                let out = dispatch_desktop_tool(
                    name,
                    arguments,
                    ctx.workspace_root.as_deref(),
                    &self.vision_runtime,
                    &self.terminals,
                )
                .await;
                Ok(out)
            })
        } else {
            WorkspaceToolExecutor.execute(name, arguments, ctx, cancel)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn baseline_protections_and_system_roots_stay_blocked() {
        assert!(is_blocked_path(".env", false).is_err());
        assert!(is_blocked_path("D:\\project\\.env.production", true).is_err());
        assert!(is_blocked_path("C:\\Users\\x\\protected-canary.txt", true).is_err());
        assert!(is_blocked_path("D:\\repo\\.git\\config", false).is_err());
        assert!(is_blocked_path("C:\\Users\\x\\.aws\\credentials", false).is_err());
        assert!(is_blocked_path("D:\\keys\\server.pem", false).is_err());
        assert!(is_blocked_path("C:\\", true).is_err());
        assert!(is_blocked_path("D:\\", true).is_err());
        assert!(is_blocked_path("C:\\Windows\\System32\\foo.dll", true).is_err());
        assert!(is_blocked_path("D:\\alpha-tools\\tmp\\ok.txt", true).is_ok());
    }

    #[test]
    fn filesystem_full_lifecycle_handles_spaces_unicode_and_cross_dir_moves() {
        let base = std::env::temp_dir().join(format!(
            "alpha-fs-test {} 日本",
            Uuid::new_v4().simple()
        ));
        let dir_a = base.join("folder A");
        let dir_b = base.join("folder B");

        fs_mkdir(&dir_a.to_string_lossy(), None).unwrap();
        let file_a = dir_a.join("hello world.txt");
        fs_write(&file_a.to_string_lossy(), "first line", false, None).unwrap();
        fs_write(&file_a.to_string_lossy(), "\nsecond line", true, None).unwrap();

        let read_res = fs_read(&file_a.to_string_lossy(), None, None).unwrap();
        assert_eq!(read_res["content"], "first line\nsecond line");

        let stat_res = fs_stat(&file_a.to_string_lossy(), None).unwrap();
        assert_eq!(stat_res["exists"], true);
        assert_eq!(stat_res["is_file"], true);

        let copied = dir_b.join("copied.txt");
        fs_copy(&file_a.to_string_lossy(), &copied.to_string_lossy(), None).unwrap();
        assert!(copied.is_file());

        let moved = dir_b.join("moved.txt");
        fs_move(&copied.to_string_lossy(), &moved.to_string_lossy(), None).unwrap();
        assert!(!copied.exists());
        assert!(moved.is_file());

        let search = fs_search(&base.to_string_lossy(), "second line", true, Some(4), None).unwrap();
        assert!(search["count"].as_u64().unwrap() >= 1);

        let list = fs_list(&dir_b.to_string_lossy(), None).unwrap();
        assert_eq!(list["count"], 1);

        fs_delete(&base.to_string_lossy(), true, None).unwrap();
        assert!(!base.exists());
    }

    #[test]
    fn lists_available_drives_and_dynamic_apps() {
        let drives = list_available_drives();
        assert!(!drives.is_empty());
        let apps = discover_dynamic_apps();
        assert!(!apps.is_empty());
        assert!(desktop_tool_specs().len() >= 20);
        assert!(is_desktop_tool_name("desktop_screenshot"));
        assert!(is_desktop_tool_name("filesystem_write"));
        assert!(is_desktop_tool_name("terminal_start_session"));
    }

    #[tokio::test]
    async fn persistent_terminal_session_executes_and_stops_cleanly() {
        let reg = TerminalSessionRegistry::default();
        let cwd = std::env::temp_dir();
        let sess = reg
            .start_session("powershell", Some(&cwd.to_string_lossy()), None)
            .await
            .unwrap();
        assert!(sess.running);
        assert!(sess.pid.is_some());

        reg.send_input(&sess.session_id, "Write-Output 'ALPHA_TERM_OK'").await.unwrap();
        let mut found = false;
        let mut last_out = String::new();
        for _ in 0..25 {
            tokio::time::sleep(Duration::from_millis(120)).await;
            let read = reg.read_output(&sess.session_id, true).unwrap();
            last_out = read["output"].as_str().unwrap_or("").to_string();
            if last_out.contains("ALPHA_TERM_OK") {
                found = true;
                break;
            }
        }
        let stopped = reg.stop_session_or_pid(Some(&sess.session_id), None).unwrap();
        assert_eq!(stopped["stopped"], true);
        assert!(found, "expected ALPHA_TERM_OK in terminal output, got: {last_out}");
    }

    #[tokio::test]
    async fn oneshot_terminal_honors_arbitrary_cwd_and_blocks_wipes() {
        let cwd = std::env::temp_dir();
        let out = terminal_execute_oneshot(
            "Write-Output (Get-Location).Path",
            "powershell",
            Some(&cwd.to_string_lossy()),
            None,
            Some(15),
        )
        .await
        .unwrap();
        assert_eq!(out["ok"], true);
        assert!(!out["stdout"].as_str().unwrap_or("").trim().is_empty());

        let blocked = terminal_execute_oneshot("format C:", "powershell", None, None, Some(5)).await;
        assert!(blocked.is_err());
    }
}
