//! Native GitHub integration powered by the official `gh` CLI (OS keyring auth).
//!
//! Security guarantees (`#![forbid(unsafe_code)]`):
//! - Never reads, logs, stores, or returns GitHub OAuth/PAT tokens to the React frontend.
//! - Uses `gh`'s OS keyring credential manager directly.
//! - Externally visible write actions (`github_create_pr`) require explicit `confirmed = true`.
//! - Targeted context retrieval (`github_prepare_context`) keeps model prompts compact.

use crate::logger::redact_secrets;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitHubAuthStatus {
    pub installed: bool,
    pub authenticated: bool,
    pub host: String,
    pub account: Option<String>,
    #[serde(default)]
    pub display_name: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub auth_method: Option<String>,
    #[serde(default)]
    pub expired: bool,
    pub scopes: Vec<String>,
    pub message: Option<String>,
}

const KEYRING_SERVICE: &str = "alpha-code-github";
const KEYRING_USER: &str = "oauth_token";

fn read_keyring_token() -> Option<String> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)
        .ok()
        .and_then(|e| e.get_password().ok())
        .filter(|s| !s.trim().is_empty())
}

fn save_keyring_token(token: &str) -> Result<(), String> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER)
        .map_err(|e| format!("OS keyring unavailable: {e}"))?
        .set_password(token)
        .map_err(|e| format!("Failed saving credential in OS keyring: {e}"))
}

fn delete_keyring_token() {
    if let Ok(entry) = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER) {
        let _ = entry.delete_credential();
    }
}

/// Start a browser-based GitHub OAuth sign-in via `gh auth login --web` (zero PAT copy/paste).
pub fn github_oauth_launch_browser_impl() -> Result<String, String> {
    let gh = find_gh_binary().ok_or_else(|| {
        "GitHub CLI (`gh`) is not installed. Install GitHub CLI or provide ALPHA_GITHUB_CLIENT_ID for native Device Flow.".to_string()
    })?;
    #[cfg(windows)]
    {
        let cmd_text = format!(
            "& '{}' auth login --web --hostname github.com --git-protocol https",
            gh.display().to_string().replace('\'', "''")
        );
        Command::new("powershell.exe")
            .args(["-NoExit", "-Command", &cmd_text])
            .spawn()
            .map_err(|e| format!("Failed launching GitHub OAuth browser flow: {e}"))?;
        Ok("Opened GitHub OAuth sign-in in your browser/terminal. Complete authorization and click Refresh.".to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = gh;
        Err("Use `gh auth login --web` in your terminal to sign in.".to_string())
    }
}

/// Native GitHub OAuth Device Flow (`https://github.com/login/device/code`), storing token
/// exclusively in Windows Credential Manager (`keyring`). Requires a valid OAuth App `client_id`.
pub async fn github_oauth_start_device_impl(client_id: Option<&str>) -> Result<Value, String> {
    let cid = client_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| std::env::var("ALPHA_GITHUB_CLIENT_ID").ok().filter(|s| !s.trim().is_empty()))
        .ok_or_else(|| {
            "No GitHub OAuth Client ID configured (ALPHA_GITHUB_CLIENT_ID). Use one-click browser OAuth via GitHub CLI instead.".to_string()
        })?;
    let client = reqwest::Client::new();
    let res = client
        .post("https://github.com/login/device/code")
        .header("Accept", "application/json")
        .form(&[("client_id", cid.as_str()), ("scope", "repo read:user")])
        .send()
        .await
        .map_err(|e| format!("Device flow request failed: {e}"))?;
    if !res.status().is_success() {
        return Err(format!("GitHub OAuth returned HTTP {}", res.status()));
    }
    let body: Value = res.json().await.map_err(|e| format!("Invalid device flow JSON: {e}"))?;
    // Return only public user_code + verification_uri + device_code metadata (never any secret).
    Ok(json!({
        "client_id": cid,
        "device_code": body["device_code"],
        "user_code": body["user_code"],
        "verification_uri": body["verification_uri"],
        "interval": body["interval"].as_u64().unwrap_or(5),
        "expires_in": body["expires_in"].as_u64().unwrap_or(900),
    }))
}

pub async fn github_oauth_poll_device_impl(client_id: &str, device_code: &str) -> Result<Value, String> {
    let client = reqwest::Client::new();
    let res = client
        .post("https://github.com/login/oauth/access_token")
        .header("Accept", "application/json")
        .form(&[
            ("client_id", client_id.trim()),
            ("device_code", device_code.trim()),
            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
        ])
        .send()
        .await
        .map_err(|e| format!("OAuth poll failed: {e}"))?;
    let body: Value = res.json().await.map_err(|e| format!("Invalid OAuth poll JSON: {e}"))?;
    if let Some(tok) = body.get("access_token").and_then(Value::as_str).filter(|s| !s.is_empty()) {
        save_keyring_token(tok)?;
        // Never return the raw access token to frontend state!
        return Ok(json!({ "status": "connected" }));
    }
    let err = body.get("error").and_then(Value::as_str).unwrap_or("authorization_pending");
    Ok(json!({ "status": err }))
}

pub fn github_disconnect_impl() -> Result<String, String> {
    delete_keyring_token();
    if find_gh_binary().is_some() {
        let _ = run_gh(&["auth", "logout", "--hostname", "github.com"], None);
    }
    Ok("Disconnected GitHub account and cleared stored credentials.".to_string())
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitHubRepo {
    pub name_with_owner: String,
    pub name: String,
    pub description: Option<String>,
    pub default_branch: Option<String>,
    pub is_private: bool,
    pub url: String,
    pub pushed_at: Option<String>,
}

fn find_gh_binary() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "gh.exe" } else { "gh" };
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let p = dir.join(exe);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    #[cfg(windows)]
    {
        for p in [
            r"C:\Program Files\GitHub CLI\gh.exe",
            r"C:\Program Files (x86)\GitHub CLI\gh.exe",
        ] {
            let pb = PathBuf::from(p);
            if pb.is_file() {
                return Some(pb);
            }
        }
    }
    None
}

fn run_gh(args: &[&str], cwd: Option<&Path>) -> Result<(bool, String, String), String> {
    let gh = find_gh_binary().ok_or_else(|| {
        "GitHub CLI (`gh`) is not installed. Install GitHub CLI and run `gh auth login`.".to_string()
    })?;
    let mut cmd = Command::new(gh);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(d) = cwd.filter(|p| p.is_dir()) {
        cmd.current_dir(d);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("Failed executing GitHub CLI: {e}"))?;
    let stdout = redact_secrets(&String::from_utf8_lossy(&out.stdout));
    let stderr = redact_secrets(&String::from_utf8_lossy(&out.stderr));
    Ok((out.status.success(), stdout, stderr))
}

/// Parse `gh auth status` output without ever exposing token values.
pub fn parse_gh_auth_status(output: &str, ok: bool) -> GitHubAuthStatus {
    let mut account = None;
    let mut scopes = Vec::new();
    for line in output.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("✓ Logged in to github.com account ") {
            account = rest.split_whitespace().next().map(str::to_string);
        } else if t.contains("account ") && account.is_none() {
            if let Some(idx) = t.find("account ") {
                let after = &t[idx + 8..];
                account = after.split_whitespace().next().map(str::to_string);
            }
        }
        if t.to_ascii_lowercase().contains("token scopes:") {
            if let Some((_, list)) = t.split_once(':') {
                scopes = list
                    .split(',')
                    .map(|s| s.trim().trim_matches('\'').trim_matches('"').to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
        }
    }
    GitHubAuthStatus {
        installed: true,
        authenticated: ok && account.is_some(),
        host: "github.com".to_string(),
        account,
        display_name: None,
        avatar_url: None,
        auth_method: Some("gh_oauth".to_string()),
        expired: !ok && output.to_ascii_lowercase().contains("invalid"),
        scopes,
        message: if ok {
            None
        } else {
            Some("Not signed in to GitHub. Click Sign in with GitHub to connect securely.".to_string())
        },
    }
}

pub async fn github_status_impl() -> GitHubAuthStatus {
    if let Some(tok) = read_keyring_token() {
        // Check token validity cleanly via GitHub API without exposing token.
        let c = reqwest::Client::new();
        if let Ok(resp) = c
            .get("https://api.github.com/user")
            .header("User-Agent", "alpha-code-desktop")
            .header("Accept", "application/vnd.github+json")
            .bearer_auth(&tok)
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(u) = resp.json::<Value>().await {
                    return GitHubAuthStatus {
                        installed: true,
                        authenticated: true,
                        host: "github.com".to_string(),
                        account: u["login"].as_str().map(str::to_string),
                        display_name: u["name"].as_str().map(str::to_string),
                        avatar_url: u["avatar_url"].as_str().map(str::to_string),
                        auth_method: Some("oauth_device".to_string()),
                        expired: false,
                        scopes: vec!["repo".to_string(), "read:user".to_string()],
                        message: None,
                    };
                }
            } else if resp.status().as_u16() == 401 {
                return GitHubAuthStatus {
                    installed: find_gh_binary().is_some(),
                    authenticated: false,
                    host: "github.com".to_string(),
                    account: None,
                    display_name: None,
                    avatar_url: None,
                    auth_method: Some("oauth_device".to_string()),
                    expired: true,
                    scopes: Vec::new(),
                    message: Some("GitHub authorization expired or was revoked. Please sign in again.".to_string()),
                };
            }
        }
    }
    tokio::task::spawn_blocking(github_status_gh_blocking)
        .await
        .unwrap_or_else(|e| GitHubAuthStatus {
            installed: find_gh_binary().is_some(),
            authenticated: false,
            host: "github.com".to_string(),
            account: None,
            display_name: None,
            avatar_url: None,
            auth_method: Some("gh_oauth".to_string()),
            expired: false,
            scopes: Vec::new(),
            message: Some(format!("GitHub status check failed: {e}")),
        })
}

fn github_status_gh_blocking() -> GitHubAuthStatus {
    if find_gh_binary().is_none() {
        return GitHubAuthStatus {
            installed: false,
            authenticated: false,
            host: "github.com".to_string(),
            account: None,
            display_name: None,
            avatar_url: None,
            auth_method: None,
            expired: false,
            scopes: Vec::new(),
            message: Some("Install GitHub CLI (`gh`) or configure ALPHA_GITHUB_CLIENT_ID to sign in with GitHub.".to_string()),
        };
    }
    match run_gh(&["auth", "status", "--hostname", "github.com"], None) {
        Ok((ok, stdout, stderr)) => {
            let combined = format!("{stdout}\n{stderr}");
            let mut st = parse_gh_auth_status(&combined, ok);
            if st.authenticated {
                if let Ok((true, profile_out, _)) = run_gh(&["api", "user", "--jq", "{login:.login,name:.name,avatar_url:.avatar_url}"], None) {
                    if let Ok(u) = serde_json::from_str::<Value>(&profile_out) {
                        st.display_name = u["name"].as_str().map(str::to_string);
                        st.avatar_url = u["avatar_url"].as_str().map(str::to_string);
                    }
                }
            }
            st
        }
        Err(msg) => GitHubAuthStatus {
            installed: true,
            authenticated: false,
            host: "github.com".to_string(),
            account: None,
            display_name: None,
            avatar_url: None,
            auth_method: Some("gh_oauth".to_string()),
            expired: false,
            scopes: Vec::new(),
            message: Some(msg),
        },
    }
}

pub fn github_list_repos_impl(query: Option<&str>, limit: usize) -> Result<Vec<GitHubRepo>, String> {
    let lim = limit.clamp(1, 50).to_string();
    let (ok, stdout, stderr) = run_gh(
        &[
            "repo",
            "list",
            "--limit",
            &lim,
            "--json",
            "nameWithOwner,name,description,defaultBranchRef,isPrivate,url,pushedAt",
        ],
        None,
    )?;
    if !ok {
        return Err(format!("Failed listing repositories: {}", stderr.trim()));
    }
    let raw: Vec<Value> = serde_json::from_str(&stdout)
        .map_err(|e| format!("Failed parsing GitHub repo list: {e}"))?;
    let needle = query.map(|q| q.trim().to_ascii_lowercase()).unwrap_or_default();
    let repos = raw
        .into_iter()
        .filter_map(|v| {
            let full = v.get("nameWithOwner").and_then(Value::as_str)?.to_string();
            let name = v.get("name").and_then(Value::as_str).unwrap_or(&full).to_string();
            let desc = v
                .get("description")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            if !needle.is_empty() {
                let hay = format!("{} {}", full, desc.as_deref().unwrap_or("")).to_ascii_lowercase();
                if !hay.contains(&needle) {
                    return None;
                }
            }
            Some(GitHubRepo {
                name_with_owner: full,
                name,
                description: desc,
                default_branch: v
                    .get("defaultBranchRef")
                    .and_then(|b| b.get("name"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
                is_private: v.get("isPrivate").and_then(Value::as_bool).unwrap_or(false),
                url: v.get("url").and_then(Value::as_str).unwrap_or("").to_string(),
                pushed_at: v.get("pushedAt").and_then(Value::as_str).map(str::to_string),
            })
        })
        .collect();
    Ok(repos)
}

pub fn github_list_branches_impl(repo: &str) -> Result<Value, String> {
    let ep = format!("repos/{}/branches?per_page=30", repo.trim());
    let (ok, stdout, stderr) = run_gh(&["api", &ep], None)?;
    if !ok {
        return Err(format!("Failed listing branches for '{repo}': {}", stderr.trim()));
    }
    serde_json::from_str(&stdout).map_err(|e| format!("Invalid branch JSON: {e}"))
}

pub fn github_list_commits_impl(repo: &str, limit: usize) -> Result<Value, String> {
    let lim = limit.clamp(1, 30);
    let ep = format!("repos/{}/commits?per_page={lim}", repo.trim());
    let (ok, stdout, stderr) = run_gh(&["api", &ep], None)?;
    if !ok {
        return Err(format!("Failed listing commits for '{repo}': {}", stderr.trim()));
    }
    let items: Vec<Value> =
        serde_json::from_str(&stdout).map_err(|e| format!("Invalid commit JSON: {e}"))?;
    let compact: Vec<Value> = items
        .into_iter()
        .map(|c| {
            let sha = c.get("sha").and_then(Value::as_str).unwrap_or("");
            let msg = c
                .get("commit")
                .and_then(|x| x.get("message"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .lines()
                .next()
                .unwrap_or("");
            json!({
                "sha": &sha[..sha.len().min(7)],
                "message": msg,
                "author": c.get("commit").and_then(|x| x.get("author")).and_then(|a| a.get("name")).and_then(Value::as_str),
                "date": c.get("commit").and_then(|x| x.get("author")).and_then(|a| a.get("date")).and_then(Value::as_str),
            })
        })
        .collect();
    Ok(json!(compact))
}

pub fn github_list_issues_impl(repo: &str, state: &str, limit: usize) -> Result<Value, String> {
    let lim = limit.clamp(1, 30).to_string();
    let st = match state.trim().to_ascii_lowercase().as_str() {
        "closed" => "closed",
        "all" => "all",
        _ => "open",
    };
    let (ok, stdout, stderr) = run_gh(
        &[
            "issue",
            "list",
            "--repo",
            repo.trim(),
            "--state",
            st,
            "--limit",
            &lim,
            "--json",
            "number,title,state,labels,url,updatedAt",
        ],
        None,
    )?;
    if !ok {
        return Err(format!("Failed listing issues for '{repo}': {}", stderr.trim()));
    }
    serde_json::from_str(&stdout).map_err(|e| format!("Invalid issue JSON: {e}"))
}

pub fn github_list_prs_impl(repo: &str, state: &str, limit: usize) -> Result<Value, String> {
    let lim = limit.clamp(1, 30).to_string();
    let st = match state.trim().to_ascii_lowercase().as_str() {
        "closed" => "closed",
        "merged" => "merged",
        "all" => "all",
        _ => "open",
    };
    let (ok, stdout, stderr) = run_gh(
        &[
            "pr",
            "list",
            "--repo",
            repo.trim(),
            "--state",
            st,
            "--limit",
            &lim,
            "--json",
            "number,title,state,headRefName,baseRefName,url,updatedAt",
        ],
        None,
    )?;
    if !ok {
        return Err(format!("Failed listing PRs for '{repo}': {}", stderr.trim()));
    }
    serde_json::from_str(&stdout).map_err(|e| format!("Invalid PR JSON: {e}"))
}

pub fn github_get_repo_tree_impl(repo: &str, path: Option<&str>) -> Result<Value, String> {
    let clean_path = path.unwrap_or("").trim().trim_start_matches('/');
    let ep = if clean_path.is_empty() {
        format!("repos/{}/contents", repo.trim())
    } else {
        format!("repos/{}/contents/{clean_path}", repo.trim())
    };
    let (ok, stdout, stderr) = run_gh(&["api", &ep], None)?;
    if !ok {
        return Err(format!("Failed browsing repository files: {}", stderr.trim()));
    }
    let val: Value = serde_json::from_str(&stdout).map_err(|e| format!("Invalid tree JSON: {e}"))?;
    if let Some(arr) = val.as_array() {
        let entries: Vec<Value> = arr
            .iter()
            .take(200)
            .map(|item| {
                json!({
                    "name": item.get("name"),
                    "path": item.get("path"),
                    "type": item.get("type"),
                    "size": item.get("size"),
                })
            })
            .collect();
        Ok(json!(entries))
    } else {
        Ok(val)
    }
}

pub fn github_clone_repo_impl(repo: &str, dest_dir: &str) -> Result<Value, String> {
    let target = PathBuf::from(dest_dir.trim());
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Failed creating parent dir: {e}"))?;
    }
    let (ok, stdout, stderr) = run_gh(&["repo", "clone", repo.trim(), &target.to_string_lossy()], None)?;
    if !ok {
        return Err(format!("Clone failed: {}", stderr.trim()));
    }
    Ok(json!({
        "cloned": true,
        "repo": repo.trim(),
        "path": target.to_string_lossy(),
        "output": stdout.trim()
    }))
}

/// Create a pull request — strictly requires explicit `confirmed = true` before publishing externally.
pub fn github_create_pr_impl(
    repo_dir: &str,
    title: &str,
    body: &str,
    base: Option<&str>,
    confirmed: bool,
) -> Result<Value, String> {
    if !confirmed {
        return Err(
            "Confirmation required before publishing a pull request on GitHub.".to_string(),
        );
    }
    let cwd = PathBuf::from(repo_dir.trim());
    if !cwd.is_dir() {
        return Err(format!("Repository directory '{}' does not exist.", cwd.display()));
    }
    let mut args = vec!["pr", "create", "--title", title.trim(), "--body", body.trim()];
    if let Some(b) = base.filter(|s| !s.trim().is_empty()) {
        args.push("--base");
        args.push(b.trim());
    }
    let (ok, stdout, stderr) = run_gh(&args, Some(&cwd))?;
    if !ok {
        return Err(format!("PR creation failed: {}", stderr.trim()));
    }
    Ok(json!({ "created": true, "url": stdout.trim() }))
}

/// Create a new GitHub repository with optional README, `.gitignore`, and license.
pub fn github_create_repo_impl(
    name: &str,
    description: Option<&str>,
    is_private: bool,
    init_readme: bool,
    gitignore_template: Option<&str>,
    license_template: Option<&str>,
) -> Result<Value, String> {
    let clean = name.trim();
    if clean.is_empty() || clean.contains(' ') {
        return Err("Repository name must be non-empty without spaces.".to_string());
    }
    let mut args = vec!["repo", "create", clean, if is_private { "--private" } else { "--public" }];
    if let Some(d) = description.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--description");
        args.push(d);
    }
    if init_readme {
        args.push("--add-readme");
    }
    if let Some(g) = gitignore_template.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--gitignore");
        args.push(g);
    }
    if let Some(l) = license_template.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--license");
        args.push(l);
    }
    let (ok, stdout, stderr) = run_gh(&args, None)?;
    if !ok {
        return Err(format!("Create repository failed: {}", stderr.trim()));
    }
    let url = stdout.lines().last().unwrap_or("").trim().to_string();
    Ok(json!({ "created": true, "name": clean, "url": url }))
}

/// Initialize local git if needed, create remote GitHub repo, and wire `origin`.
pub fn github_publish_local_repo_impl(
    local_path: &str,
    name: &str,
    description: Option<&str>,
    is_private: bool,
) -> Result<Value, String> {
    let dir = PathBuf::from(local_path.trim());
    if !dir.is_dir() {
        return Err("Local project directory does not exist.".to_string());
    }
    let st = crate::git_workspace::git_status_detailed_impl(local_path)?;
    if !st.is_git_repo {
        crate::git_workspace::git_init_repo_impl(local_path)?;
    }
    let created = github_create_repo_impl(name, description, is_private, false, None, None)?;
    let url = created["url"].as_str().unwrap_or("").to_string();
    if url.starts_with("https://") {
        let remote_url = if url.ends_with(".git") { url.clone() } else { format!("{url}.git") };
        let _ = crate::git_workspace::git_add_remote_origin_impl(local_path, &remote_url);
    }
    Ok(json!({
        "published": true,
        "name": name.trim(),
        "url": url,
        "path": local_path,
    }))
}

pub fn github_pr_files_impl(repo: &str, pr_number: u32) -> Result<Value, String> {
    let ep = format!("repos/{}/pulls/{pr_number}/files", repo.trim());
    let (ok, stdout, stderr) = run_gh(&["api", &ep], None)?;
    if !ok {
        return Err(format!("Failed fetching PR #{pr_number} files: {}", stderr.trim()));
    }
    let items: Vec<Value> = serde_json::from_str(&stdout).map_err(|e| format!("Invalid PR files JSON: {e}"))?;
    Ok(json!(items
        .into_iter()
        .map(|f| json!({
            "filename": f["filename"],
            "status": f["status"],
            "additions": f["additions"],
            "deletions": f["deletions"],
        }))
        .collect::<Vec<_>>()))
}

pub fn github_merge_pr_impl(
    repo: &str,
    pr_number: u32,
    method: &str,
    confirmed: bool,
) -> Result<Value, String> {
    if !confirmed {
        return Err("Confirmation required before merging a pull request.".to_string());
    }
    let flag = match method {
        "rebase" => "--rebase",
        "merge" => "--merge",
        _ => "--squash",
    };
    let num = pr_number.to_string();
    let (ok, stdout, stderr) = run_gh(&["pr", "merge", &num, "--repo", repo.trim(), flag], None)?;
    if !ok {
        return Err(format!("PR merge failed: {}", stderr.trim()));
    }
    Ok(json!({ "merged": true, "number": pr_number, "output": stdout.trim() }))
}

pub fn github_create_issue_impl(
    repo: &str,
    title: &str,
    body: &str,
    labels: &[String],
) -> Result<Value, String> {
    if title.trim().is_empty() {
        return Err("Issue title cannot be empty.".to_string());
    }
    let mut args = vec!["issue", "create", "--repo", repo.trim(), "--title", title.trim(), "--body", body.trim()];
    let label_csv = labels.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(",");
    if !label_csv.is_empty() {
        args.push("--label");
        args.push(&label_csv);
    }
    let (ok, stdout, stderr) = run_gh(&args, None)?;
    if !ok {
        return Err(format!("Issue creation failed: {}", stderr.trim()));
    }
    Ok(json!({ "created": true, "url": stdout.trim() }))
}

pub fn github_edit_issue_impl(
    repo: &str,
    number: u32,
    title: Option<&str>,
    body: Option<&str>,
    add_labels: &[String],
    assignees: &[String],
) -> Result<Value, String> {
    let num = number.to_string();
    let mut args = vec!["issue", "edit", &num, "--repo", repo.trim()];
    if let Some(t) = title.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--title");
        args.push(t);
    }
    if let Some(b) = body {
        args.push("--body");
        args.push(b);
    }
    let lcsv = add_labels.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(",");
    if !lcsv.is_empty() {
        args.push("--add-label");
        args.push(&lcsv);
    }
    let acsv = assignees.iter().map(|s| s.trim()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(",");
    if !acsv.is_empty() {
        args.push("--add-assignee");
        args.push(&acsv);
    }
    let (ok, stdout, stderr) = run_gh(&args, None)?;
    if !ok {
        return Err(format!("Issue edit failed: {}", stderr.trim()));
    }
    Ok(json!({ "updated": true, "number": number, "output": stdout.trim() }))
}

pub fn github_set_issue_state_impl(repo: &str, number: u32, closed: bool) -> Result<Value, String> {
    let num = number.to_string();
    let action = if closed { "close" } else { "reopen" };
    let (ok, stdout, stderr) = run_gh(&["issue", action, &num, "--repo", repo.trim()], None)?;
    if !ok {
        return Err(format!("Issue {action} failed: {}", stderr.trim()));
    }
    Ok(json!({ "number": number, "state": if closed { "CLOSED" } else { "OPEN" }, "output": stdout.trim() }))
}

/// Build a compact, targeted GitHub repository context payload for agents.
pub fn github_prepare_context_impl(repo: &str) -> Result<Value, String> {
    let commits = github_list_commits_impl(repo, 5).unwrap_or_else(|_| json!([]));
    let issues = github_list_issues_impl(repo, "open", 8).unwrap_or_else(|_| json!([]));
    let prs = github_list_prs_impl(repo, "open", 5).unwrap_or_else(|_| json!([]));
    Ok(json!({
        "repo": repo.trim(),
        "recent_commits": commits,
        "open_issues": issues,
        "open_pull_requests": prs
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gh_auth_status_without_leaking_tokens() {
        let sample = "github.com\n  ✓ Logged in to github.com account octocat (keyring)\n  - Token: gho_secret123456\n  - Token scopes: 'gist', 'repo', 'workflow'\n";
        let st = parse_gh_auth_status(sample, true);
        assert!(st.authenticated);
        assert_eq!(st.account.as_deref(), Some("octocat"));
        assert_eq!(st.scopes, vec!["gist", "repo", "workflow"]);
        let serialized = serde_json::to_string(&st).unwrap();
        assert!(!serialized.contains("gho_secret"));
    }

    #[test]
    fn requires_confirmation_before_creating_pull_request() {
        let err = github_create_pr_impl(".", "Fix bug", "body", None, false).unwrap_err();
        assert!(err.contains("Confirmation required"));
    }
}
