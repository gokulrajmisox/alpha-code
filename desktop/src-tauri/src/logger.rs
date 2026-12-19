use chrono::Utc;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

static LOG_LOCK: Mutex<()> = Mutex::new(());
static LOG_PATH: OnceLock<PathBuf> = OnceLock::new();

/// Redact obvious API keys, bearer tokens, and `KEY=value` secret assignments before logging.
pub fn redact_secrets(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for (idx, line) in input.split('\n').enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let trimmed = line.trim_start();
        let upper = trimmed.to_ascii_uppercase();
        if let Some((k, _)) = trimmed.split_once('=') {
            let ku = k.trim().to_ascii_uppercase();
            if ku.ends_with("_API_KEY")
                || ku.ends_with("_TOKEN")
                || ku.ends_with("_SECRET")
                || ku == "API_KEY"
            {
                out.push_str(k.trim());
                out.push_str("=[REDACTED]");
                continue;
            }
        }
        if upper.contains("BEARER ") {
            let mut rest = line;
            while let Some(pos) = rest.to_ascii_uppercase().find("BEARER ") {
                out.push_str(&rest[..pos + 7]);
                out.push_str("[REDACTED]");
                let after = &rest[pos + 7..];
                let end = after.find(char::is_whitespace).unwrap_or(after.len());
                rest = &after[end..];
            }
            out.push_str(rest);
            continue;
        }
        // Mask JSON-style secret assignments like `"api_key": "..."`, `"token": "..."`, `"hf_token": "..."`.
        if contains_sensitive_json_key(&upper) {
            out.push_str(&redact_json_secrets(line));
            continue;
        }
        // Mask common provider token prefixes inline.
        let mut cursor = 0usize;
        let bytes = line.as_bytes();
        while cursor < line.len() {
            let slice = &line[cursor..];
            let hit = [
                "sk-", "fgd_", "fga_", "AIza", "ghp_", "gho_", "hf_", "gsk_", "xai-", "nvapi-",
                "glpat-",
            ]
            .iter()
            .filter_map(|p| slice.find(p).map(|off| (off, *p)))
            .min_by_key(|(off, _)| *off);
            let Some((off, prefix)) = hit else {
                out.push_str(slice);
                break;
            };
            out.push_str(&slice[..off]);
            out.push_str(prefix);
            out.push_str("[REDACTED]");
            let mut end = cursor + off + prefix.len();
            while end < bytes.len()
                && (bytes[end].is_ascii_alphanumeric()
                    || matches!(bytes[end], b'-' | b'_' | b'.'))
            {
                end += 1;
            }
            cursor = end;
        }
    }
    out
}

fn contains_sensitive_json_key(upper_line: &str) -> bool {
    [
        "\"API_KEY\"",
        "\"TOKEN\"",
        "\"ACCESS_TOKEN\"",
        "\"REFRESH_TOKEN\"",
        "\"SECRET\"",
        "\"CLIENT_SECRET\"",
        "\"PASSWORD\"",
        "\"AUTHORIZATION\"",
        "\"X-API-KEY\"",
        "\"X-GOOG-API-KEY\"",
    ]
    .iter()
    .any(|k| upper_line.contains(k))
}

fn redact_json_secrets(line: &str) -> String {
    let sensitive = [
        "api_key",
        "token",
        "access_token",
        "refresh_token",
        "secret",
        "client_secret",
        "password",
        "authorization",
        "x-api-key",
        "x-goog-api-key",
    ];
    let mut out = line.to_string();
    for key in sensitive {
        let mut search_from = 0usize;
        let needle = format!("\"{key}\"");
        while let Some(rel_pos) = out[search_from..].to_ascii_lowercase().find(&needle) {
            let abs = search_from + rel_pos + needle.len();
            let rest = &out[abs..];
            let Some(colon_rel) = rest.find(':') else {
                break;
            };
            let after_colon = abs + colon_rel + 1;
            let trimmed = out[after_colon..].trim_start();
            let ws_len = out[after_colon..].len() - trimmed.len();
            if let Some(after_quote) = trimmed.strip_prefix('"') {
                if let Some(end_quote) = after_quote.find('"') {
                    let val_start = after_colon + ws_len + 1;
                    let val_end = val_start + end_quote;
                    if &out[val_start..val_end] != "[REDACTED]" {
                        out.replace_range(val_start..val_end, "[REDACTED]");
                        search_from = val_start + "[REDACTED]".len() + 1;
                        continue;
                    }
                    search_from = val_end + 1;
                    continue;
                }
            }
            search_from = after_colon;
        }
    }
    out
}

pub fn init_logging(alpha_home: &Path) {
    let log_dir = alpha_home.join("logs");
    let path = log_dir.join("desktop.log");
    let _ = fs::create_dir_all(&log_dir);
    let _ = LOG_PATH.set(path);

    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "panic".to_string()
        };
        log_event("PANIC", &format!("at {loc}: {}", redact_secrets(&msg)));
        prev(info);
    }));
    log_event("INFO", "ALPHA CODE Desktop initialized");
}

pub fn log_event(level: &str, message: &str) {
    let Some(path) = LOG_PATH.get() else {
        return;
    };
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(meta) = fs::metadata(path) {
        if meta.len() > 2 * 1024 * 1024 {
            let rotated = path.with_extension("log.1");
            let _ = fs::rename(path, rotated);
        }
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let ts = Utc::now().to_rfc3339();
        let safe = redact_secrets(message);
        let _ = writeln!(f, "[{ts}] [{level}] {safe}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_common_secret_patterns() {
        let s = "OPENAI_API_KEY=sk-proj-abc123456\nAuthorization: Bearer eyJhbGciOiJI\nHF_KEY=hf_AbCdEf12345\nGROQ=gsk_XyZ987654\nXAI=xai-secret111\n{\"api_key\":\"super-secret-value\",\"ok\":true}\nnormal text ok";
        let r = redact_secrets(s);
        assert!(!r.contains("sk-proj-abc123456"));
        assert!(!r.contains("eyJhbGciOiJI"));
        assert!(!r.contains("hf_AbCdEf12345"));
        assert!(!r.contains("gsk_XyZ987654"));
        assert!(!r.contains("xai-secret111"));
        assert!(!r.contains("super-secret-value"));
        assert!(r.contains("[REDACTED]"));
        assert!(r.contains("normal text ok"));
        assert!(r.contains("\"ok\":true"));
    }
}
