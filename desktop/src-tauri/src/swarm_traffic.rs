//! Read-only reader for `<alpha_home>/swarm-traffic.json` (owned by daemon)
//! plus atomic Desktop communication delivery/failure log (`desktop-comm-log.json`).
//!
//! Matches `crates/alpha-base/src/swarm_traffic.rs`:
//! - Never stores notification payloads inside `swarm-traffic.json`.
//! - Bounded to 1 MiB read.
//! - Handles Rust `serde_json` `SystemTime` (`{ secs_since_epoch, nanos_since_epoch }`)
//!   and optional ISO-8601 strings.

use crate::logger::redact_secrets;
use crate::mcp_config::{strip_utf8_bom, write_json_atomic};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use uuid::Uuid;

const MAX_TRAFFIC_BYTES: u64 = 1024 * 1024;
const MAX_COMM_LOG_ENTRIES: usize = 200;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SwarmTrafficEntry {
    pub id: String,
    pub timestamp_ms: u64,
    pub from: String,
    pub to: String,
    pub report: bool,
    pub estimated_tokens: Option<usize>,
    pub source: String,
    pub status: String,
    pub task_id: Option<String>,
    pub summary: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DesktopCommLogRecord {
    pub id: String,
    pub timestamp_ms: u64,
    pub from: String,
    pub to: String,
    pub kind: String,
    pub delivery: Option<String>,
    pub task_id: Option<String>,
    pub summary: Option<String>,
    pub status: String,
    pub error: Option<String>,
}

fn parse_system_time_ms(v: &Value) -> u64 {
    if let Some(secs) = v.get("secs_since_epoch").and_then(Value::as_u64) {
        let nanos = v
            .get("nanos_since_epoch")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        return secs.saturating_mul(1000).saturating_add(nanos / 1_000_000);
    }
    if let Some(ms) = v.as_u64() {
        return ms;
    }
    if let Some(s) = v.as_str() {
        if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
            return dt.timestamp_millis().max(0) as u64;
        }
    }
    0
}

/// Read daemon-owned `<alpha_home>/swarm-traffic.json` without modifying it.
pub fn read_swarm_traffic(path: &Path) -> Vec<SwarmTrafficEntry> {
    let Ok(file) = File::open(path) else {
        return Vec::new();
    };
    let mut data = Vec::new();
    if file
        .take(MAX_TRAFFIC_BYTES)
        .read_to_end(&mut data)
        .is_err()
    {
        return Vec::new();
    }
    let Ok(raw_text) = std::str::from_utf8(&data) else {
        return Vec::new();
    };
    let Ok(entries) = serde_json::from_str::<Vec<Value>>(strip_utf8_bom(raw_text)) else {
        return Vec::new();
    };

    let mut out = Vec::with_capacity(entries.len());
    for e in entries {
        let flight = e.get("flight").unwrap_or(&e);
        let Some(from) = flight.get("from").and_then(Value::as_str) else {
            continue;
        };
        let Some(to) = flight.get("to").and_then(Value::as_str) else {
            continue;
        };
        let id = flight
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let ts = e.get("at").map(parse_system_time_ms).unwrap_or(0);
        out.push(SwarmTrafficEntry {
            id,
            timestamp_ms: ts,
            from: from.to_string(),
            to: to.to_string(),
            report: flight
                .get("report")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            estimated_tokens: flight
                .get("estimated_tokens")
                .and_then(Value::as_u64)
                .map(|n| n as usize),
            source: "daemon_traffic".to_string(),
            status: "delivered".to_string(),
            task_id: None,
            summary: None,
        });
    }
    out.sort_by(|a, b| b.timestamp_ms.cmp(&a.timestamp_ms));
    out
}

pub fn read_desktop_comm_log(path: &Path) -> Vec<DesktopCommLogRecord> {
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(strip_utf8_bom(&raw)).unwrap_or_default()
}

pub fn append_desktop_comm_log(
    path: &Path,
    from: &str,
    to: &str,
    kind: &str,
    delivery: Option<&str>,
    task_id: Option<&str>,
    summary: Option<&str>,
    status: &str,
    error: Option<&str>,
) {
    let mut records = read_desktop_comm_log(path);
    records.insert(
        0,
        DesktopCommLogRecord {
            id: Uuid::new_v4().to_string(),
            timestamp_ms: Utc::now().timestamp_millis().max(0) as u64,
            from: from.to_string(),
            to: to.to_string(),
            kind: kind.to_string(),
            delivery: delivery.map(str::to_string),
            task_id: task_id.map(str::to_string),
            summary: summary.map(|s| redact_secrets(s)),
            status: status.to_string(),
            error: error.map(redact_secrets),
        },
    );
    records.truncate(MAX_COMM_LOG_ENTRIES);
    let _ = write_json_atomic(path, &records);
}

#[derive(Clone, Debug, Serialize)]
pub struct SwarmTrafficFeed {
    pub daemon_traffic: Vec<SwarmTrafficEntry>,
    pub desktop_comm_log: Vec<DesktopCommLogRecord>,
    pub combined_edges: Vec<SwarmTrafficEntry>,
}

pub fn load_traffic_feed(alpha_home: &Path) -> SwarmTrafficFeed {
    let daemon_traffic = read_swarm_traffic(&alpha_home.join("swarm-traffic.json"));
    let desktop_comm_log = read_desktop_comm_log(&alpha_home.join("desktop-comm-log.json"));
    let mut combined_edges = daemon_traffic.clone();
    for rec in &desktop_comm_log {
        combined_edges.push(SwarmTrafficEntry {
            id: rec.id.clone(),
            timestamp_ms: rec.timestamp_ms,
            from: rec.from.clone(),
            to: rec.to.clone(),
            report: rec.kind == "report",
            estimated_tokens: None,
            source: "desktop_comm".to_string(),
            status: rec.status.clone(),
            task_id: rec.task_id.clone(),
            summary: rec.summary.clone(),
        });
    }
    combined_edges.sort_by(|a, b| b.timestamp_ms.cmp(&a.timestamp_ms));
    combined_edges.truncate(250);
    SwarmTrafficFeed {
        daemon_traffic,
        desktop_comm_log,
        combined_edges,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_real_rust_systemtime_swarm_traffic_and_desktop_log() {
        let dir = std::env::temp_dir().join(format!("alpha-traffic-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let traffic_path = dir.join("swarm-traffic.json");
        fs::write(
            &traffic_path,
            serde_json::to_string(&json!([
                {
                    "at": { "secs_since_epoch": 1700000001, "nanos_since_epoch": 500_000_000 },
                    "flight": { "id": "f1", "from": "coord-1", "to": "dev-1", "report": false, "estimated_tokens": 120 }
                },
                {
                    "at": { "secs_since_epoch": 1700000005, "nanos_since_epoch": 0 },
                    "flight": { "id": "f2", "from": "dev-1", "to": "coord-1", "report": true, "estimated_tokens": 450 }
                }
            ]))
            .unwrap(),
        )
        .unwrap();

        let log_path = dir.join("desktop-comm-log.json");
        append_desktop_comm_log(
            &log_path,
            "coord-1",
            "rev-1",
            "message",
            Some("wake"),
            Some("t-9"),
            Some("Check token sk-secret12345678901234"),
            "failed",
            Some("daemon offline"),
        );

        let feed = load_traffic_feed(&dir);
        assert_eq!(feed.daemon_traffic.len(), 2);
        assert_eq!(feed.daemon_traffic[0].id, "f2");
        assert_eq!(feed.daemon_traffic[1].timestamp_ms, 1700000001500);
        assert_eq!(feed.daemon_traffic[1].estimated_tokens, Some(120));
        assert_eq!(feed.desktop_comm_log.len(), 1);
        assert!(!feed.desktop_comm_log[0].summary.as_deref().unwrap().contains("sk-secret"));
        assert_eq!(feed.combined_edges.len(), 3);

        let _ = fs::remove_dir_all(&dir);
    }
}
