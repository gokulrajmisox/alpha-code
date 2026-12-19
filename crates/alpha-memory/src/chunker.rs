use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::Path;

const MAX_CHUNK_LINES: usize = 120;
const FALLBACK_OVERLAP_LINES: usize = 12;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodeChunk {
    pub title: String,
    pub content: String,
    pub symbol_name: Option<String>,
    pub language: Option<String>,
    pub chunk_type: String,
    pub line_start: usize,
    pub line_end: usize,
    pub content_hash: String,
}

pub fn sha256_hex(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    hex::encode(hasher.finalize())
}

pub fn detect_language(path: &Path) -> Option<&'static str> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())?;
    match ext.as_str() {
        "rs" => Some("rust"),
        "ts" | "mts" | "cts" => Some("typescript"),
        "tsx" => Some("tsx"),
        "js" | "mjs" | "cjs" => Some("javascript"),
        "jsx" => Some("jsx"),
        "py" | "pyi" => Some("python"),
        "c" | "h" => Some("c"),
        "cc" | "cpp" | "cxx" | "hpp" | "hh" | "hxx" => Some("cpp"),
        "go" => Some("go"),
        "java" => Some("java"),
        "md" | "mdx" | "markdown" => Some("markdown"),
        "json" | "jsonc" => Some("json"),
        "toml" => Some("toml"),
        "yaml" | "yml" => Some("yaml"),
        "sql" => Some("sql"),
        "html" | "htm" => Some("html"),
        "css" | "scss" | "sass" => Some("css"),
        "sh" | "bash" | "zsh" => Some("shell"),
        "ps1" => Some("powershell"),
        _ => None,
    }
}

pub fn is_supported_text_file(path: &Path) -> bool {
    if detect_language(path).is_some() {
        return true;
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        name.as_str(),
        "dockerfile" | "makefile" | "cargo.toml" | "package.json" | "readme" | "license" | ".gitignore"
    )
}

struct Boundary {
    line_idx: usize,
    symbol: Option<String>,
    chunk_type: &'static str,
}

fn detect_boundary(language: Option<&str>, line: &str) -> Option<(Option<String>, &'static str)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }
    match language {
        Some("rust") => {
            if is_comment_line(trimmed, "//") {
                return None;
            }
            for (kw, kind) in [
                ("pub async fn ", "function"),
                ("pub(crate) async fn ", "function"),
                ("async fn ", "function"),
                ("pub fn ", "function"),
                ("pub(crate) fn ", "function"),
                ("fn ", "function"),
                ("pub struct ", "struct"),
                ("struct ", "struct"),
                ("pub enum ", "enum"),
                ("enum ", "enum"),
                ("pub trait ", "trait"),
                ("trait ", "trait"),
                ("impl ", "impl"),
                ("impl<", "impl"),
                ("pub mod ", "module"),
                ("mod ", "module"),
            ] {
                if let Some(rest) = trimmed.strip_prefix(kw) {
                    let sym = extract_ident(rest);
                    if !sym.is_empty() {
                        return Some((Some(sym), kind));
                    }
                }
            }
            None
        }
        Some("typescript" | "tsx" | "javascript" | "jsx") => {
            if is_comment_line(trimmed, "//") {
                return None;
            }
            for (kw, kind) in [
                ("export default function ", "function"),
                ("export async function ", "function"),
                ("export function ", "function"),
                ("async function ", "function"),
                ("function ", "function"),
                ("export default class ", "class"),
                ("export class ", "class"),
                ("class ", "class"),
                ("export interface ", "interface"),
                ("interface ", "interface"),
                ("export type ", "type"),
                ("export const ", "const"),
            ] {
                if let Some(rest) = trimmed.strip_prefix(kw) {
                    let sym = extract_ident(rest);
                    if !sym.is_empty() {
                        return Some((Some(sym), kind));
                    }
                }
            }
            None
        }
        Some("python") => {
            if line.starts_with(' ') || line.starts_with('\t') || trimmed.starts_with('#') {
                return None;
            }
            for (kw, kind) in [
                ("async def ", "function"),
                ("def ", "function"),
                ("class ", "class"),
            ] {
                if let Some(rest) = trimmed.strip_prefix(kw) {
                    let sym = extract_ident(rest);
                    if !sym.is_empty() {
                        return Some((Some(sym), kind));
                    }
                }
            }
            None
        }
        Some("go") => {
            if trimmed.starts_with("//") {
                return None;
            }
            if let Some(rest) = trimmed.strip_prefix("func ") {
                let sym = if rest.starts_with('(') {
                    rest.split(')').nth(1).map(|s| extract_ident(s.trim())).unwrap_or_default()
                } else {
                    extract_ident(rest)
                };
                if !sym.is_empty() {
                    return Some((Some(sym), "function"));
                }
            }
            if let Some(rest) = trimmed.strip_prefix("type ") {
                let sym = extract_ident(rest);
                if !sym.is_empty() {
                    return Some((Some(sym), "type"));
                }
            }
            None
        }
        Some("java" | "c" | "cpp") => {
            if is_comment_line(trimmed, "//") {
                return None;
            }
            for (kw, kind) in [
                ("public class ", "class"),
                ("class ", "class"),
                ("public interface ", "interface"),
                ("struct ", "struct"),
                ("enum ", "enum"),
            ] {
                if let Some(rest) = trimmed.strip_prefix(kw) {
                    let sym = extract_ident(rest);
                    if !sym.is_empty() {
                        return Some((Some(sym), kind));
                    }
                }
            }
            None
        }
        Some("markdown") => {
            if trimmed.starts_with('#') {
                let title = trimmed.trim_start_matches('#').trim();
                if !title.is_empty() {
                    return Some((Some(title.chars().take(80).collect()), "section"));
                }
            }
            None
        }
        Some("toml") => {
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                let sec = trimmed.trim_matches(|c| c == '[' || c == ']').trim();
                if !sec.is_empty() {
                    return Some((Some(sec.to_string()), "config_section"));
                }
            }
            None
        }
        Some("sql") => {
            let upper = trimmed.to_ascii_uppercase();
            for (prefix, kind) in [
                ("CREATE TABLE ", "sql_table"),
                ("CREATE VIRTUAL TABLE ", "sql_table"),
                ("CREATE INDEX ", "sql_index"),
                ("CREATE VIEW ", "sql_view"),
                ("ALTER TABLE ", "sql_migration"),
            ] {
                if upper.starts_with(prefix) {
                    let rest = &trimmed[prefix.len()..];
                    let rest = rest
                        .strip_prefix("IF NOT EXISTS ")
                        .or_else(|| rest.strip_prefix("if not exists "))
                        .unwrap_or(rest);
                    let sym = extract_ident(rest);
                    if !sym.is_empty() {
                        return Some((Some(sym), kind));
                    }
                }
            }
            None
        }
        _ => None,
    }
}

fn is_comment_line(trimmed: &str, prefix: &str) -> bool {
    trimmed.starts_with(prefix) || trimmed.starts_with("/*") || trimmed.starts_with('*')
}

fn extract_ident(s: &str) -> String {
    s.chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '.')
        .collect()
}

/// Split source text along language-aware semantic boundaries while enforcing max chunk size.
pub fn chunk_file(rel_path: &str, content: &str) -> Vec<CodeChunk> {
    let language = detect_language(Path::new(rel_path));
    let lines: Vec<&str> = content.lines().collect();
    if lines.is_empty() {
        return Vec::new();
    }

    let mut boundaries: Vec<Boundary> = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        if let Some((symbol, chunk_type)) = detect_boundary(language, line) {
            // Avoid splitting tiny consecutive lines (e.g. rustdoc or back-to-back stubs)
            if boundaries
                .last()
                .map(|b| idx.saturating_sub(b.line_idx) >= 3)
                .unwrap_or(true)
            {
                boundaries.push(Boundary {
                    line_idx: idx,
                    symbol,
                    chunk_type,
                });
            }
        }
    }

    let mut raw_ranges: Vec<(usize, usize, Option<String>, &'static str)> = Vec::new();
    if boundaries.is_empty() {
        raw_ranges.push((0, lines.len(), None, "file"));
    } else {
        if boundaries[0].line_idx > 0 {
            raw_ranges.push((0, boundaries[0].line_idx, None, "header"));
        }
        for i in 0..boundaries.len() {
            let start = boundaries[i].line_idx;
            let end = boundaries
                .get(i + 1)
                .map(|b| b.line_idx)
                .unwrap_or(lines.len());
            if start < end {
                raw_ranges.push((start, end, boundaries[i].symbol.clone(), boundaries[i].chunk_type));
            }
        }
    }

    let mut chunks = Vec::new();
    for (start, end, symbol, kind) in raw_ranges {
        let len = end - start;
        if len <= MAX_CHUNK_LINES {
            let slice = lines[start..end].join("\n");
            if slice.trim().is_empty() {
                continue;
            }
            let title = match &symbol {
                Some(sym) => format!("{rel_path}::{sym}"),
                None => format!("{rel_path}:{}-{}", start + 1, end),
            };
            chunks.push(CodeChunk {
                title,
                content_hash: sha256_hex(&slice),
                content: slice,
                symbol_name: symbol,
                language: language.map(str::to_string),
                chunk_type: kind.to_string(),
                line_start: start + 1,
                line_end: end,
            });
        } else {
            let mut cursor = start;
            let step = MAX_CHUNK_LINES.saturating_sub(FALLBACK_OVERLAP_LINES).max(1);
            let mut part = 1usize;
            while cursor < end {
                let win_end = (cursor + MAX_CHUNK_LINES).min(end);
                let slice = lines[cursor..win_end].join("\n");
                if !slice.trim().is_empty() {
                    let title = match &symbol {
                        Some(sym) => format!("{rel_path}::{sym} (part {part})"),
                        None => format!("{rel_path}:{}-{}", cursor + 1, win_end),
                    };
                    chunks.push(CodeChunk {
                        title,
                        content_hash: sha256_hex(&slice),
                        content: slice,
                        symbol_name: symbol.clone(),
                        language: language.map(str::to_string),
                        chunk_type: kind.to_string(),
                        line_start: cursor + 1,
                        line_end: win_end,
                    });
                }
                if win_end == end {
                    break;
                }
                cursor += step;
                part += 1;
            }
        }
    }

    chunks
}
