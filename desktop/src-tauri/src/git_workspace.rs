//! Safe Argument-Based Local Git Engine + Extended GitHub Operations.
//!
//! Security (`#![forbid(unsafe_code)]`):
//! - Never executes shell-string concatenation (`cmd /C` or `sh -c`).
//! - Passes every flag and user argument as an explicit `Command::arg`.
//! - Redacts credentials from every stdout/stderr string returned or logged.
//! - Destructive operations (discard changes, delete branch, create/merge PR)
//!   require explicit `confirmed = true`.
#![forbid(unsafe_code)]

use crate::logger::redact_secrets;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitStatusFile {
    pub path: String,
    pub index_status: String,
    pub worktree_status: String,
    /// `"modified"` | `"added"` | `"deleted"` | `"renamed"` | `"untracked"`
    pub kind: String,
    pub staged: bool,
    pub orig_path: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitRepoStatus {
    pub is_git_repo: bool,
    pub branch: String,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub remote_origin: Option<String>,
    pub files: Vec<GitStatusFile>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitBranchInfo {
    pub name: String,
    pub is_current: bool,
    pub upstream: Option<String>,
    pub is_remote: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitCommitItem {
    pub sha: String,
    pub message: String,
    pub author: String,
    pub date: String,
}

fn run_git(repo_dir: &Path, args: &[&str]) -> Result<(bool, String, String), String> {
    if !repo_dir.is_dir() {
        return Err(format!("Directory '{}' does not exist.", repo_dir.display()));
    }
    let mut cmd = Command::new("git");
    cmd.args(args)
        .current_dir(repo_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Failed executing git: {e}"))?;
    Ok((
        out.status.success(),
        redact_secrets(&String::from_utf8_lossy(&out.stdout)),
        redact_secrets(&String::from_utf8_lossy(&out.stderr)),
    ))
}

fn validate_branch_name(name: &str) -> Result<String, String> {
    let clean = name.trim();
    if clean.is_empty() || clean.starts_with('-') || clean.contains("..") || clean.contains(' ') {
        return Err(format!("Invalid branch name '{clean}'."));
    }
    Ok(clean.to_string())
}

pub fn git_status_detailed_impl(path: &str) -> Result<GitRepoStatus, String> {
    let dir = PathBuf::from(path.trim());
    let (is_repo, _, _) = run_git(&dir, &["rev-parse", "--is-inside-work-tree"])?;
    if !is_repo {
        return Ok(GitRepoStatus {
            is_git_repo: false,
            branch: String::new(),
            upstream: None,
            ahead: 0,
            behind: 0,
            remote_origin: None,
            files: Vec::new(),
        });
    }

    let (_, status_out, _) = run_git(&dir, &["status", "--porcelain=v1", "-b"])?;
    let mut branch = String::new();
    let mut upstream = None;
    let mut ahead = 0u32;
    let mut behind = 0u32;
    let mut files = Vec::new();

    for line in status_out.lines() {
        if let Some(hdr) = line.strip_prefix("## ") {
            let (left, right) = hdr.split_once("...").unwrap_or((hdr, ""));
            branch = left.split_whitespace().next().unwrap_or(left).to_string();
            if !right.is_empty() {
                let mut parts = right.splitn(2, " [");
                if let Some(up) = parts.next() {
                    upstream = Some(up.trim().to_string());
                }
                if let Some(meta) = parts.next() {
                    let meta = meta.trim_end_matches(']');
                    for tok in meta.split(',') {
                        let t = tok.trim();
                        if let Some(n) = t.strip_prefix("ahead ") {
                            ahead = n.parse().unwrap_or(0);
                        } else if let Some(n) = t.strip_prefix("behind ") {
                            behind = n.parse().unwrap_or(0);
                        }
                    }
                }
            }
            continue;
        }
        if line.len() < 4 {
            continue;
        }
        let idx = line[0..1].to_string();
        let wt = line[1..2].to_string();
        let raw_path = line[3..].trim();
        let (path_s, orig_path) = if let Some((old, new)) = raw_path.split_once(" -> ") {
            (new.trim().to_string(), Some(old.trim().to_string()))
        } else {
            (raw_path.to_string(), None)
        };
        let kind = if idx == "?" && wt == "?" {
            "untracked"
        } else if idx == "R" || wt == "R" {
            "renamed"
        } else if idx == "D" || wt == "D" {
            "deleted"
        } else if idx == "A" {
            "added"
        } else {
            "modified"
        }
        .to_string();
        let staged = idx != " " && idx != "?";
        files.push(GitStatusFile {
            path: path_s,
            index_status: idx,
            worktree_status: wt,
            kind,
            staged,
            orig_path,
        });
    }

    let remote_origin = run_git(&dir, &["remote", "get-url", "origin"])
        .ok()
        .and_then(|(ok, out, _)| if ok { Some(out.trim().to_string()) } else { None });

    Ok(GitRepoStatus {
        is_git_repo: true,
        branch,
        upstream,
        ahead,
        behind,
        remote_origin,
        files,
    })
}

pub fn git_init_repo_impl(path: &str) -> Result<String, String> {
    let dir = PathBuf::from(path.trim());
    let (ok, out, err) = run_git(&dir, &["init", "-b", "main"])?;
    if !ok {
        return Err(format!("git init failed: {}", err.trim()));
    }
    Ok(out.trim().to_string())
}

pub fn git_stage_impl(path: &str, files: &[String], unstage: bool) -> Result<(), String> {
    let dir = PathBuf::from(path.trim());
    if files.is_empty() {
        let args = if unstage {
            vec!["reset", "HEAD"]
        } else {
            vec!["add", "-A"]
        };
        let (ok, _, err) = run_git(&dir, &args)?;
        if !ok {
            return Err(format!("git stage failed: {}", err.trim()));
        }
        return Ok(());
    }
    let mut args: Vec<&str> = if unstage {
        vec!["restore", "--staged", "--"]
    } else {
        vec!["add", "--"]
    };
    for f in files {
        args.push(f.as_str());
    }
    let (ok, _, err) = run_git(&dir, &args)?;
    if !ok {
        return Err(format!("git stage failed: {}", err.trim()));
    }
    Ok(())
}

pub fn git_discard_file_impl(path: &str, rel_file: &str, confirmed: bool) -> Result<(), String> {
    if !confirmed {
        return Err("Confirmation required before discarding file changes.".to_string());
    }
    let dir = PathBuf::from(path.trim());
    let clean = rel_file.trim();
    if clean.is_empty() || clean.starts_with('-') {
        return Err("Invalid file path.".to_string());
    }
    // Check if untracked first so we remove only that specific untracked file cleanly.
    let status = git_status_detailed_impl(path)?;
    if status.files.iter().any(|f| f.path == clean && f.kind == "untracked") {
        let target = dir.join(clean);
        if target.is_file() && target.starts_with(&dir) {
            std::fs::remove_file(&target).map_err(|e| format!("Failed removing untracked file: {e}"))?;
            return Ok(());
        }
    }
    let (ok, _, err) = run_git(&dir, &["checkout", "--", clean])?;
    if !ok {
        return Err(format!("Discard failed: {}", err.trim()));
    }
    Ok(())
}

pub fn git_commit_impl(path: &str, message: &str) -> Result<String, String> {
    let msg = message.trim();
    if msg.is_empty() {
        return Err("Commit message cannot be empty.".to_string());
    }
    let dir = PathBuf::from(path.trim());
    let (ok, out, err) = run_git(&dir, &["commit", "-m", msg])?;
    if !ok {
        return Err(format!("Commit failed: {}", if err.trim().is_empty() { out.trim() } else { err.trim() }));
    }
    Ok(out.trim().to_string())
}

pub fn git_remote_op_impl(path: &str, op: &str) -> Result<String, String> {
    let dir = PathBuf::from(path.trim());
    let (ok, out, err) = match op {
        "fetch" => run_git(&dir, &["fetch", "--all", "--prune"])?,
        "pull" => run_git(&dir, &["pull", "--ff-only"])?,
        "push" => run_git(&dir, &["push"])?,
        "push_upstream" => {
            let st = git_status_detailed_impl(path)?;
            run_git(&dir, &["push", "-u", "origin", &st.branch])?
        }
        "sync" => {
            let _ = run_git(&dir, &["pull", "--rebase"])?;
            run_git(&dir, &["push"])?
        }
        _ => return Err(format!("Unknown git operation '{op}'.")),
    };
    if !ok {
        return Err(format!("git {op} failed: {}", if err.trim().is_empty() { out.trim() } else { err.trim() }));
    }
    Ok(if !out.trim().is_empty() { out.trim().to_string() } else { err.trim().to_string() })
}

pub fn git_diff_detailed_impl(path: &str, file: Option<&str>, staged: bool) -> Result<String, String> {
    let dir = PathBuf::from(path.trim());
    let mut args = vec!["diff"];
    if staged {
        args.push("--cached");
    }
    if let Some(f) = file.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--");
        args.push(f);
    }
    let (ok, out, err) = run_git(&dir, &args)?;
    if !ok {
        return Err(format!("git diff failed: {}", err.trim()));
    }
    Ok(out)
}

pub fn git_list_commits_local_impl(path: &str, limit: usize) -> Result<Vec<GitCommitItem>, String> {
    let dir = PathBuf::from(path.trim());
    let lim = format!("-{}", limit.clamp(1, 50));
    let (ok, out, err) = run_git(&dir, &["log", &lim, "--pretty=format:%h\x1f%s\x1f%an\x1f%cr"])?;
    if !ok {
        if err.to_ascii_lowercase().contains("does not have any commits") {
            return Ok(Vec::new());
        }
        return Err(format!("git log failed: {}", err.trim()));
    }
    Ok(out
        .lines()
        .filter_map(|l| {
            let mut cols = l.split('\x1f');
            Some(GitCommitItem {
                sha: cols.next()?.to_string(),
                message: cols.next()?.to_string(),
                author: cols.next()?.to_string(),
                date: cols.next()?.to_string(),
            })
        })
        .collect())
}

pub fn git_list_branches_full_impl(path: &str) -> Result<Vec<GitBranchInfo>, String> {
    let dir = PathBuf::from(path.trim());
    let (ok, out, err) = run_git(
        &dir,
        &[
            "for-each-ref",
            "--format=%(HEAD)\x1f%(refname:short)\x1f%(upstream:short)\x1f%(refname)",
            "refs/heads",
            "refs/remotes",
        ],
    )?;
    if !ok {
        return Err(format!("git branch list failed: {}", err.trim()));
    }
    Ok(out
        .lines()
        .filter_map(|l| {
            let mut cols = l.split('\x1f');
            let head = cols.next()?;
            let name = cols.next()?.to_string();
            let up = cols.next().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
            let full = cols.next().unwrap_or("");
            if name.ends_with("/HEAD") {
                return None;
            }
            Some(GitBranchInfo {
                name,
                is_current: head.trim() == "*",
                upstream: up,
                is_remote: full.starts_with("refs/remotes/"),
            })
        })
        .collect())
}

pub fn git_create_branch_impl(path: &str, name: &str, checkout: bool) -> Result<String, String> {
    let dir = PathBuf::from(path.trim());
    let b = validate_branch_name(name)?;
    let args = if checkout {
        vec!["checkout", "-b", b.as_str()]
    } else {
        vec!["branch", b.as_str()]
    };
    let (ok, out, err) = run_git(&dir, &args)?;
    if !ok {
        return Err(format!("Create branch failed: {}", err.trim()));
    }
    Ok(if out.trim().is_empty() { b } else { out.trim().to_string() })
}

pub fn git_switch_branch_impl(path: &str, name: &str) -> Result<String, String> {
    let dir = PathBuf::from(path.trim());
    let b = validate_branch_name(name)?;
    let (ok, out, err) = run_git(&dir, &["checkout", b.as_str()])?;
    if !ok {
        return Err(format!("Switch branch failed: {}", err.trim()));
    }
    Ok(if out.trim().is_empty() { b } else { out.trim().to_string() })
}

pub fn git_rename_branch_impl(path: &str, old_name: &str, new_name: &str) -> Result<(), String> {
    let dir = PathBuf::from(path.trim());
    let o = validate_branch_name(old_name)?;
    let n = validate_branch_name(new_name)?;
    let (ok, _, err) = run_git(&dir, &["branch", "-m", o.as_str(), n.as_str()])?;
    if !ok {
        return Err(format!("Rename branch failed: {}", err.trim()));
    }
    Ok(())
}

pub fn git_delete_branch_impl(path: &str, name: &str, confirmed: bool) -> Result<(), String> {
    if !confirmed {
        return Err("Confirmation required before deleting a branch.".to_string());
    }
    let dir = PathBuf::from(path.trim());
    let b = validate_branch_name(name)?;
    let (ok, _, err) = run_git(&dir, &["branch", "-d", b.as_str()])?;
    if !ok {
        return Err(format!("Delete branch failed: {}", err.trim()));
    }
    Ok(())
}

pub fn git_merge_branch_impl(path: &str, source: &str) -> Result<String, String> {
    let dir = PathBuf::from(path.trim());
    let s = validate_branch_name(source)?;
    let (ok, out, err) = run_git(&dir, &["merge", "--no-ff", s.as_str()])?;
    if !ok {
        return Err(format!("Merge failed: {}", if err.trim().is_empty() { out.trim() } else { err.trim() }));
    }
    Ok(out.trim().to_string())
}

pub fn git_branch_diff_impl(path: &str, base: &str, compare: &str) -> Result<String, String> {
    let dir = PathBuf::from(path.trim());
    let b = validate_branch_name(base)?;
    let c = validate_branch_name(compare)?;
    let range = format!("{b}...{c}");
    let (ok, out, err) = run_git(&dir, &["diff", "--stat", &range])?;
    if !ok {
        return Err(format!("Branch diff failed: {}", err.trim()));
    }
    Ok(out)
}

pub fn git_add_remote_origin_impl(path: &str, url: &str) -> Result<(), String> {
    let dir = PathBuf::from(path.trim());
    let clean_url = url.trim();
    if !(clean_url.starts_with("https://") || clean_url.starts_with("git@")) {
        return Err("Remote URL must start with https:// or git@.".to_string());
    }
    let (exists, _, _) = run_git(&dir, &["remote", "get-url", "origin"])?;
    let args = if exists {
        vec!["remote", "set-url", "origin", clean_url]
    } else {
        vec!["remote", "add", "origin", clean_url]
    };
    let (ok, _, err) = run_git(&dir, &args)?;
    if !ok {
        return Err(format!("Failed configuring origin remote: {}", err.trim()));
    }
    Ok(())
}

pub fn summarize_repo_info(path: &str) -> Value {
    let status = git_status_detailed_impl(path).ok();
    json!({
        "is_git_repo": status.as_ref().is_some_and(|s| s.is_git_repo),
        "branch": status.as_ref().map(|s| s.branch.clone()).unwrap_or_default(),
        "remote_origin": status.as_ref().and_then(|s| s.remote_origin.clone()),
        "changed_count": status.as_ref().map(|s| s.files.len()).unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_branch_names_and_confirmation_guards() {
        assert!(validate_branch_name("feat/github-oauth").is_ok());
        assert!(validate_branch_name("-rf").is_err());
        assert!(validate_branch_name("a..b").is_err());
        assert!(validate_branch_name("has space").is_err());
        assert!(git_discard_file_impl(".", "a.rs", false).is_err());
        assert!(git_delete_branch_impl(".", "feat", false).is_err());
    }

    #[test]
    fn local_git_lifecycle_init_stage_commit_branch_diff() {
        let dir = std::env::temp_dir().join(format!("alpha-git-ws-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        let path_s = dir.display().to_string();

        git_init_repo_impl(&path_s).unwrap();
        let _ = run_git(&dir, &["config", "user.email", "test@alpha.local"]);
        let _ = run_git(&dir, &["config", "user.name", "Alpha Test"]);
        std::fs::write(dir.join("hello.txt"), "one\n").unwrap();

        let st1 = git_status_detailed_impl(&path_s).unwrap();
        assert!(st1.is_git_repo);
        assert_eq!(st1.files.len(), 1);
        assert_eq!(st1.files[0].kind, "untracked");

        git_stage_impl(&path_s, &["hello.txt".into()], false).unwrap();
        git_commit_impl(&path_s, "init").unwrap();

        git_create_branch_impl(&path_s, "feat/demo", true).unwrap();
        std::fs::write(dir.join("hello.txt"), "one\ntwo\n").unwrap();
        let diff = git_diff_detailed_impl(&path_s, Some("hello.txt"), false).unwrap();
        assert!(diff.contains("+two"));

        let branches = git_list_branches_full_impl(&path_s).unwrap();
        assert!(branches.iter().any(|b| b.name == "feat/demo" && b.is_current));
        let commits = git_list_commits_local_impl(&path_s, 10).unwrap();
        assert_eq!(commits.len(), 1);
        assert_eq!(commits[0].message, "init");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
