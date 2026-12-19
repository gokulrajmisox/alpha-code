use crate::chunker::CodeChunk;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GraphQueryOptions {
    pub project_id: String,
    pub node_kind: Option<String>,
    pub relation: Option<String>,
    pub search: Option<String>,
    pub limit: Option<usize>,
}

#[derive(Clone, Debug)]
pub struct ExtractedNode {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub path: Option<String>,
    pub symbol: Option<String>,
    pub metadata: BTreeMap<String, String>,
}

#[derive(Clone, Debug)]
pub struct ExtractedEdge {
    pub id: String,
    pub from_node: String,
    pub to_node: String,
    pub relation: String,
    pub weight: f32,
    pub evidence_path: Option<String>,
    pub evidence_line: Option<usize>,
}

fn import_regexes() -> &'static Vec<(&'static str, Regex)> {
    static PATS: OnceLock<Vec<(&'static str, Regex)>> = OnceLock::new();
    PATS.get_or_init(|| {
        vec![
            ("rust", Regex::new(r"(?m)^\s*(?:pub\s+)?use\s+([A-Za-z0-9_:]+)").unwrap()),
            (
                "ts",
                Regex::new(r#"(?m)^\s*import\s+.*?\s+from\s+["']([^"']+)["']"#).unwrap(),
            ),
            ("python", Regex::new(r"(?m)^\s*(?:from\s+([A-Za-z0-9_.]+)\s+import|import\s+([A-Za-z0-9_.]+))").unwrap()),
            ("c", Regex::new(r#"(?m)^\s*#include\s*["<]([^">]+)[">]"#).unwrap()),
        ]
    })
}

fn api_route_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r#"(?m)(?:#\[tauri::command\]|"/api/[A-Za-z0-9_/\-]+"|'/api/[A-Za-z0-9_/\-]+')"#)
            .unwrap()
    })
}

pub fn node_id(project_id: &str, kind: &str, key: &str) -> String {
    format!("{project_id}::{kind}::{key}")
}

pub fn edge_id(from: &str, relation: &str, to: &str) -> String {
    format!("{from}--{relation}-->{to}")
}

/// Extract module, symbol, import, API, and test relationships from a file without spawning external parsers.
pub fn extract_file_graph(
    project_id: &str,
    rel_path: &str,
    language: Option<&str>,
    content: &str,
    chunks: &[CodeChunk],
) -> (Vec<ExtractedNode>, Vec<ExtractedEdge>) {
    let mut nodes = Vec::new();
    let mut edges = Vec::new();

    let proj_node = node_id(project_id, "project", project_id);
    let mod_node = node_id(project_id, "module", rel_path);
    let is_test = rel_path.contains("/tests/")
        || rel_path.starts_with("tests/")
        || rel_path.contains("_test.")
        || rel_path.contains(".test.")
        || rel_path.ends_with("_tests.rs");

    let mut mod_meta = BTreeMap::new();
    if let Some(lang) = language {
        mod_meta.insert("language".to_string(), lang.to_string());
    }
    if is_test {
        mod_meta.insert("is_test".to_string(), "true".to_string());
    }

    nodes.push(ExtractedNode {
        id: mod_node.clone(),
        kind: if is_test { "test_module" } else { "module" }.to_string(),
        name: rel_path.to_string(),
        path: Some(rel_path.to_string()),
        symbol: None,
        metadata: mod_meta,
    });
    edges.push(ExtractedEdge {
        id: edge_id(&proj_node, "contains_module", &mod_node),
        from_node: proj_node.clone(),
        to_node: mod_node.clone(),
        relation: "contains_module".to_string(),
        weight: 1.0,
        evidence_path: Some(rel_path.to_string()),
        evidence_line: Some(1),
    });

    for chunk in chunks {
        if let Some(ref sym) = chunk.symbol_name {
            if matches!(
                chunk.chunk_type.as_str(),
                "function" | "struct" | "enum" | "trait" | "class" | "interface" | "type" | "sql_table"
            ) {
                let sym_key = format!("{rel_path}::{sym}");
                let sym_node = node_id(project_id, "symbol", &sym_key);
                let mut meta = BTreeMap::new();
                meta.insert("chunk_type".to_string(), chunk.chunk_type.clone());
                nodes.push(ExtractedNode {
                    id: sym_node.clone(),
                    kind: "symbol".to_string(),
                    name: sym.clone(),
                    path: Some(rel_path.to_string()),
                    symbol: Some(sym.clone()),
                    metadata: meta,
                });
                edges.push(ExtractedEdge {
                    id: edge_id(&mod_node, "contains_symbol", &sym_node),
                    from_node: mod_node.clone(),
                    to_node: sym_node,
                    relation: "contains_symbol".to_string(),
                    weight: 1.0,
                    evidence_path: Some(rel_path.to_string()),
                    evidence_line: Some(chunk.line_start),
                });
            }
        }
    }

    // Extract imports/dependencies.
    let lang_family = match language {
        Some("rust") => Some("rust"),
        Some("typescript" | "tsx" | "javascript" | "jsx") => Some("ts"),
        Some("python") => Some("python"),
        Some("c" | "cpp") => Some("c"),
        _ => None,
    };
    if let Some(fam) = lang_family {
        for (pat_fam, re) in import_regexes() {
            if *pat_fam != fam {
                continue;
            }
            for cap in re.captures_iter(content).take(48) {
                let dep = cap
                    .get(1)
                    .or_else(|| cap.get(2))
                    .map(|m| m.as_str().trim())
                    .unwrap_or("");
                if dep.is_empty() {
                    continue;
                }
                let dep_node = node_id(project_id, "dependency", dep);
                nodes.push(ExtractedNode {
                    id: dep_node.clone(),
                    kind: "dependency".to_string(),
                    name: dep.to_string(),
                    path: None,
                    symbol: None,
                    metadata: BTreeMap::new(),
                });
                edges.push(ExtractedEdge {
                    id: edge_id(&mod_node, "imports", &dep_node),
                    from_node: mod_node.clone(),
                    to_node: dep_node,
                    relation: "imports".to_string(),
                    weight: 0.8,
                    evidence_path: Some(rel_path.to_string()),
                    evidence_line: None,
                });
            }
        }
    }

    // Detect API endpoint / IPC command markers.
    for m in api_route_regex().find_iter(content).take(16) {
        let raw = m.as_str().trim_matches(|c| c == '"' || c == '\'');
        let api_node = node_id(project_id, "api", raw);
        nodes.push(ExtractedNode {
            id: api_node.clone(),
            kind: "api".to_string(),
            name: raw.to_string(),
            path: Some(rel_path.to_string()),
            symbol: None,
            metadata: BTreeMap::new(),
        });
        edges.push(ExtractedEdge {
            id: edge_id(&mod_node, "exposes_api", &api_node),
            from_node: mod_node.clone(),
            to_node: api_node,
            relation: "exposes_api".to_string(),
            weight: 1.0,
            evidence_path: Some(rel_path.to_string()),
            evidence_line: None,
        });
    }

    (nodes, edges)
}
