use crate::models::McpServerSummary;
use serde_json::{json, Map, Value};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use uuid::Uuid;

/// Strip an optional UTF-8 Byte Order Mark produced by Windows editors/PowerShell 5.1.
pub fn strip_utf8_bom(raw: &str) -> &str {
    raw.strip_prefix('\u{FEFF}').unwrap_or(raw)
}

/// Atomically write JSON using a collision-safe unique temporary file in the same directory.
pub fn write_json_atomic<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create dir failed: {e}"))?;
    }
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "data.json".to_string());
    let tmp = path.with_file_name(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        Uuid::new_v4().simple()
    ));
    let data = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    let write_res = (|| -> Result<(), String> {
        let mut f = File::create(&tmp).map_err(|e| format!("create temp failed: {e}"))?;
        f.write_all(data.as_bytes())
            .map_err(|e| format!("write temp failed: {e}"))?;
        f.sync_all().map_err(|e| format!("sync temp failed: {e}"))?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("rename failed: {e}"));
    }
    Ok(())
}

/// Parse an existing `mcp.json` strictly without swallowing malformed JSON errors.
/// Returns `Ok(json!({ "servers": {} }))` only if the file does not exist yet or is blank.
pub fn load_mcp_value_strict(path: &Path) -> Result<Value, String> {
    if !path.exists() {
        return Ok(json!({ "servers": {} }));
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Could not read {}: {e}", path.display()))?;
    let clean = strip_utf8_bom(&raw).trim();
    if clean.is_empty() {
        return Ok(json!({ "servers": {} }));
    }
    let val: Value = serde_json::from_str(clean).map_err(|e| {
        format!(
            "Could not parse {}: {e}. Original file was left untouched.",
            path.display()
        )
    })?;
    if !val.is_object() {
        return Err(format!(
            "Invalid {}: expected a top-level JSON object. Original file was left untouched.",
            path.display()
        ));
    }
    Ok(val)
}

fn summarize_entry(name: &str, cfg: &Value) -> McpServerSummary {
    let has_url = cfg.get("url").and_then(Value::as_str).is_some();
    let transport = cfg
        .get("type")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or_else(|| {
            if has_url {
                "http".to_string()
            } else {
                "stdio".to_string()
            }
        });
    let target_label = cfg
        .get("url")
        .or_else(|| cfg.get("command"))
        .and_then(Value::as_str)
        .unwrap_or("configured")
        .to_string();
    let has_auth_header = cfg
        .get("headers")
        .and_then(Value::as_object)
        .map(|h| !h.is_empty())
        .unwrap_or(false);
    let enabled = cfg
        .get("disabled")
        .and_then(Value::as_bool)
        .map(|d| !d)
        .unwrap_or_else(|| cfg.get("enabled").and_then(Value::as_bool).unwrap_or(true));
    McpServerSummary {
        name: name.to_string(),
        transport,
        target_label,
        has_auth_header,
        enabled,
    }
}

/// Summarize servers from canonical `"servers"` first, plus any legacy `"mcpServers"` entries
/// not already defined under `"servers"`.
pub fn read_mcp_summaries_from(path: &Path) -> Vec<McpServerSummary> {
    let Ok(val) = load_mcp_value_strict(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for key in ["servers", "mcpServers"] {
        if let Some(map) = val.get(key).and_then(Value::as_object) {
            for (name, cfg) in map {
                if seen.insert(name.clone()) {
                    out.push(summarize_entry(name, cfg));
                }
            }
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

/// Add or update an MCP server using the canonical `"servers"` key while preserving all
/// unknown top-level keys, legacy `"mcpServers"` entries, and existing server properties.
pub fn add_mcp_server_to(
    path: &Path,
    name: &str,
    transport: &str,
    target: &str,
) -> Result<(), String> {
    let trimmed_name = name.trim();
    let trimmed_target = target.trim();
    if trimmed_name.is_empty() || trimmed_target.is_empty() {
        return Err("MCP server name and target cannot be empty.".to_string());
    }
    let mut val = load_mcp_value_strict(path)?;
    let obj = val
        .as_object_mut()
        .ok_or_else(|| "Invalid mcp.json root object.".to_string())?;
    let servers = obj
        .entry("servers".to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if !servers.is_object() {
        return Err(
            "Invalid `servers` field in mcp.json: expected an object. Original file was left untouched."
                .to_string(),
        );
    }
    let entry = if transport == "http" || transport == "sse" {
        json!({ "type": transport, "url": trimmed_target })
    } else {
        let mut parts = trimmed_target.split_whitespace();
        let cmd = parts.next().unwrap_or("");
        let args: Vec<&str> = parts.collect();
        json!({ "command": cmd, "args": args })
    };
    if let Some(map) = servers.as_object_mut() {
        if let Some(existing) = map.get_mut(trimmed_name).and_then(Value::as_object_mut) {
            // Preserve unknown properties (e.g. env, headers, shared) when updating target/transport.
            if let Some(new_obj) = entry.as_object() {
                for (k, v) in new_obj {
                    existing.insert(k.clone(), v.clone());
                }
            }
        } else {
            map.insert(trimmed_name.to_string(), entry);
        }
    }
    write_json_atomic(path, &val)
}

/// Remove a server from `"servers"` (and legacy `"mcpServers"` if present) without disturbing
/// any other entries or unknown top-level properties. Refuses to overwrite invalid JSON.
pub fn remove_mcp_server_from(path: &Path, name: &str) -> Result<(), String> {
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err("MCP server name cannot be empty.".to_string());
    }
    if !path.exists() {
        return Ok(());
    }
    let mut val = load_mcp_value_strict(path)?;
    let mut removed = false;
    for key in ["servers", "mcpServers"] {
        if let Some(map) = val.get_mut(key).and_then(Value::as_object_mut) {
            if map.remove(trimmed_name).is_some() {
                removed = true;
            }
        }
    }
    if removed {
        write_json_atomic(path, &val)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_mcp_path(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!(
            "alpha-desktop-mcp-test-{tag}-{}",
            Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("mcp.json");
        (dir, file)
    }

    #[test]
    fn reads_canonical_servers_and_preserves_unknown_fields() {
        let (dir, path) = temp_mcp_path("canon");
        let original = json!({
            "customTopLevel": { "keep": true },
            "servers": {
                "node_repl": {
                    "command": "node_repl.exe",
                    "args": [],
                    "shared": true,
                    "env": { "FOO": "bar" }
                }
            }
        });
        fs::write(&path, serde_json::to_string_pretty(&original).unwrap()).unwrap();

        let list = read_mcp_summaries_from(&path);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "node_repl");

        add_mcp_server_to(&path, "qa_http", "http", "http://127.0.0.1:9999/mcp").unwrap();
        let after: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(after["customTopLevel"]["keep"], true);
        assert_eq!(after["servers"]["node_repl"]["shared"], true);
        assert_eq!(after["servers"]["node_repl"]["env"]["FOO"], "bar");
        assert_eq!(after["servers"]["qa_http"]["url"], "http://127.0.0.1:9999/mcp");
        assert!(after.get("mcpServers").is_none());

        remove_mcp_server_from(&path, "qa_http").unwrap();
        let after_rm: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(after_rm["servers"].get("qa_http").is_none());
        assert!(after_rm["servers"].get("node_repl").is_some());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn handles_utf8_bom_without_data_loss() {
        let (dir, path) = temp_mcp_path("bom");
        let with_bom = "\u{FEFF}{\"servers\":{\"existing_bom\":{\"command\":\"echo\",\"args\":[\"ok\"],\"shared\":true}}}";
        fs::write(&path, with_bom.as_bytes()).unwrap();

        let list = read_mcp_summaries_from(&path);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "existing_bom");

        add_mcp_server_to(&path, "second", "http", "http://127.0.0.1:8888").unwrap();
        let after: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(after["servers"].get("existing_bom").is_some());
        assert!(after["servers"].get("second").is_some());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn merges_legacy_mcp_servers_key_without_dropping_it() {
        let (dir, path) = temp_mcp_path("legacy");
        fs::write(
            &path,
            r#"{"mcpServers":{"legacy_one":{"type":"http","url":"https://example.test/mcp"}}}"#,
        )
        .unwrap();

        let list = read_mcp_summaries_from(&path);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "legacy_one");

        add_mcp_server_to(&path, "modern_one", "stdio", "echo hi").unwrap();
        let after: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert!(after["mcpServers"].get("legacy_one").is_some());
        assert!(after["servers"].get("modern_one").is_some());

        remove_mcp_server_from(&path, "legacy_one").unwrap();
        let list2 = read_mcp_summaries_from(&path);
        assert_eq!(list2.len(), 1);
        assert_eq!(list2[0].name, "modern_one");
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn invalid_json_is_never_overwritten() {
        let (dir, path) = temp_mcp_path("invalid");
        let bad = "{ not valid json !!!";
        fs::write(&path, bad).unwrap();

        assert!(add_mcp_server_to(&path, "x", "http", "http://127.0.0.1").is_err());
        assert!(remove_mcp_server_from(&path, "x").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), bad);
        let _ = fs::remove_dir_all(dir);
    }
}
