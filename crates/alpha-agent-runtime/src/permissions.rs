//! Shared granular permission model for both Alpha TUI / daemon and Alpha Desktop.
//!
//! Enforces least privilege by default (`AskBeforeActions`), separates destructive
//! and sensitive capabilities from ordinary file access, guarantees monotonic
//! parent-to-child inheritance (`Deny > Ask > Allow`), requires explicit user
//! confirmation before enabling `FullControl`, and classifies shell commands so
//! agents cannot bypass capability checks via subprocesses.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// High-level user-selectable permission presets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionPreset {
    /// Read-only inspection and planning. All mutations, exec, and external actions are denied.
    PlanOnly,
    /// Default least-privilege preset: workspace read allowed, everything else asks first.
    #[default]
    AskBeforeActions,
    /// Custom per-capability policy controlled directly by the user.
    AllowSelectedAccess,
    /// Broad execution access (still bounded by immutable baseline security protections).
    /// Requires explicit user confirmation to activate.
    FullControl,
}

impl PermissionPreset {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::PlanOnly => "plan_only",
            Self::AskBeforeActions => "ask_before_actions",
            Self::AllowSelectedAccess => "allow_selected_access",
            Self::FullControl => "full_control",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::PlanOnly => "Plan Only",
            Self::AskBeforeActions => "Ask Before Actions",
            Self::AllowSelectedAccess => "Allow Selected Access",
            Self::FullControl => "Full Control",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::PlanOnly => "PLAN",
            Self::AskBeforeActions => "ASK",
            Self::AllowSelectedAccess => "SELECTED",
            Self::FullControl => "FULL",
        }
    }
}

/// Individual granular agent capabilities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    WorkspaceRead,
    WorkspaceWrite,
    FileDeletion,
    TerminalExecution,
    GitOperations,
    NetworkAccess,
    BrowserInteraction,
    DependencyInstallation,
    EnvironmentVariableAccess,
    ExternalToolExecution,
}

impl Capability {
    pub const ALL: [Capability; 10] = [
        Self::WorkspaceRead,
        Self::WorkspaceWrite,
        Self::FileDeletion,
        Self::TerminalExecution,
        Self::GitOperations,
        Self::NetworkAccess,
        Self::BrowserInteraction,
        Self::DependencyInstallation,
        Self::EnvironmentVariableAccess,
        Self::ExternalToolExecution,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::WorkspaceRead => "workspace_read",
            Self::WorkspaceWrite => "workspace_write",
            Self::FileDeletion => "file_deletion",
            Self::TerminalExecution => "terminal_execution",
            Self::GitOperations => "git_operations",
            Self::NetworkAccess => "network_access",
            Self::BrowserInteraction => "browser_interaction",
            Self::DependencyInstallation => "dependency_installation",
            Self::EnvironmentVariableAccess => "environment_variable_access",
            Self::ExternalToolExecution => "external_tool_execution",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::WorkspaceRead => "Workspace Read",
            Self::WorkspaceWrite => "Workspace Write",
            Self::FileDeletion => "File Deletion",
            Self::TerminalExecution => "Terminal Execution",
            Self::GitOperations => "Git Operations",
            Self::NetworkAccess => "Network Access",
            Self::BrowserInteraction => "Browser Interaction",
            Self::DependencyInstallation => "Dependency Installation",
            Self::EnvironmentVariableAccess => "Environment Variable Access",
            Self::ExternalToolExecution => "External Tool Execution",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::WorkspaceRead => "Read files, list directories, and search inside the active workspace.",
            Self::WorkspaceWrite => "Create and modify files inside the active workspace.",
            Self::FileDeletion => "Delete files or directories inside the active workspace (destructive).",
            Self::TerminalExecution => "Execute shell commands or subprocesses in the workspace.",
            Self::GitOperations => "Run mutating git commands (stage, commit, checkout, reset, push).",
            Self::NetworkAccess => "Make outbound HTTP/network requests or download remote assets.",
            Self::BrowserInteraction => "Open, navigate, or automate web browsers and URLs.",
            Self::DependencyInstallation => "Install or modify packages (npm, pip, cargo, winget, etc.).",
            Self::EnvironmentVariableAccess => "Read host environment variables (sensitive).",
            Self::ExternalToolExecution => "Invoke MCP servers, external CLIs, or third-party integrations.",
        }
    }

    /// Destructive or sensitive operations treated separately from ordinary file access.
    pub fn is_sensitive_or_destructive(self) -> bool {
        matches!(
            self,
            Self::FileDeletion
                | Self::TerminalExecution
                | Self::NetworkAccess
                | Self::DependencyInstallation
                | Self::EnvironmentVariableAccess
                | Self::ExternalToolExecution
                | Self::BrowserInteraction
        )
    }

    pub fn is_destructive(self) -> bool {
        matches!(self, Self::FileDeletion)
    }

    pub fn risk_level(self) -> RiskTier {
        match self {
            Self::WorkspaceRead => RiskTier::Low,
            Self::WorkspaceWrite | Self::GitOperations => RiskTier::Medium,
            Self::TerminalExecution
            | Self::NetworkAccess
            | Self::BrowserInteraction
            | Self::DependencyInstallation
            | Self::ExternalToolExecution => RiskTier::High,
            Self::FileDeletion | Self::EnvironmentVariableAccess => RiskTier::Critical,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskTier {
    Low,
    Medium,
    High,
    Critical,
}

impl RiskTier {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }
}

/// Decision rule for a single capability.
/// Ordering reflects restrictiveness: `Allow < Ask < Deny`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityRule {
    Allow,
    #[default]
    Ask,
    Deny,
}

impl CapabilityRule {
    /// Strictest of two rules (monotonic inheritance helper).
    pub fn strictest(self, other: Self) -> Self {
        self.max(other)
    }
}

/// Scope at which a permission rule or policy applies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionScope {
    Global,
    Workspace,
    #[default]
    Session,
}

/// Outcome of evaluating a single capability check against a [`PermissionPolicy`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionDecision {
    Allow,
    Ask,
    Deny,
    /// Hard-blocked by immutable baseline protections (`FG-P001`–`FG-P008`),
    /// never unlockable even under `FullControl`.
    BlockedBaseline,
}

/// Concrete permission policy controlling all 10 capabilities.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionPolicy {
    pub preset: PermissionPreset,
    pub rules: BTreeMap<Capability, CapabilityRule>,
    /// True only when the user explicitly confirmed enabling `FullControl`.
    #[serde(default)]
    pub full_control_confirmed: bool,
    /// Monotonically incremented on every update or revocation.
    #[serde(default)]
    pub version: u64,
}

impl Default for PermissionPolicy {
    fn default() -> Self {
        Self::from_preset(PermissionPreset::AskBeforeActions)
    }
}

impl PermissionPolicy {
    /// Build a policy from a preset. For `FullControl`, caller MUST also confirm
    /// explicitly via [`Self::set_preset`] or [`Self::full_control_confirmed`].
    pub fn from_preset(preset: PermissionPreset) -> Self {
        let mut rules = BTreeMap::new();
        for cap in Capability::ALL {
            let rule = match preset {
                PermissionPreset::PlanOnly => {
                    if cap == Capability::WorkspaceRead {
                        CapabilityRule::Allow
                    } else {
                        CapabilityRule::Deny
                    }
                }
                PermissionPreset::AskBeforeActions => {
                    if cap == Capability::WorkspaceRead {
                        CapabilityRule::Allow
                    } else {
                        CapabilityRule::Ask
                    }
                }
                PermissionPreset::AllowSelectedAccess => {
                    if cap == Capability::WorkspaceRead {
                        CapabilityRule::Allow
                    } else if cap == Capability::FileDeletion
                        || cap == Capability::EnvironmentVariableAccess
                    {
                        CapabilityRule::Deny
                    } else {
                        CapabilityRule::Ask
                    }
                }
                PermissionPreset::FullControl => {
                    // File deletion & env access remain explicitly separated: even FullControl
                    // starts them as Allow only after explicit user confirmation of FullControl.
                    CapabilityRule::Allow
                }
            };
            rules.insert(cap, rule);
        }
        Self {
            preset,
            rules,
            full_control_confirmed: false,
            version: 1,
        }
    }

    /// Least-privilege helper for applying a preset with explicit Full Control gating.
    pub fn set_preset(
        &mut self,
        preset: PermissionPreset,
        explicit_confirm: bool,
    ) -> Result<(), &'static str> {
        if preset == PermissionPreset::FullControl && !explicit_confirm {
            return Err("Full Control requires explicit user confirmation.");
        }
        let next_version = self.version.saturating_add(1);
        let mut next = Self::from_preset(preset);
        next.full_control_confirmed = preset == PermissionPreset::FullControl && explicit_confirm;
        next.version = next_version;
        *self = next;
        Ok(())
    }

    pub fn rule_for(&self, cap: Capability) -> CapabilityRule {
        // Never allow an unconfirmed FullControl policy to grant silent Allow.
        if self.preset == PermissionPreset::FullControl && !self.full_control_confirmed {
            return if cap == Capability::WorkspaceRead {
                CapabilityRule::Allow
            } else {
                CapabilityRule::Ask
            };
        }
        self.rules.get(&cap).copied().unwrap_or(CapabilityRule::Ask)
    }

    pub fn set_rule(&mut self, cap: Capability, rule: CapabilityRule) {
        self.rules.insert(cap, rule);
        if self.preset != PermissionPreset::AllowSelectedAccess {
            self.preset = PermissionPreset::AllowSelectedAccess;
            self.full_control_confirmed = false;
        }
        self.version = self.version.saturating_add(1);
    }

    /// Immediately revoke a capability (reverts to `Deny` for sensitive/destructive
    /// ops or `Ask` for read-only/ordinary ops, bumping `version`).
    pub fn revoke(&mut self, cap: Capability) {
        let next_rule = if cap == Capability::WorkspaceRead {
            CapabilityRule::Ask
        } else {
            CapabilityRule::Deny
        };
        self.rules.insert(cap, next_rule);
        if self.preset == PermissionPreset::FullControl {
            self.preset = PermissionPreset::AllowSelectedAccess;
            self.full_control_confirmed = false;
        }
        self.version = self.version.saturating_add(1);
    }

    /// Revoke every mutating, sensitive, destructive, and external capability at once.
    pub fn revoke_all_elevated(&mut self) {
        for cap in Capability::ALL {
            if cap != Capability::WorkspaceRead {
                self.rules.insert(cap, CapabilityRule::Deny);
            }
        }
        self.preset = PermissionPreset::PlanOnly;
        self.full_control_confirmed = false;
        self.version = self.version.saturating_add(1);
    }

    /// Monotonic least-privilege inheritance: a child agent can NEVER hold greater
    /// permissions than its parent session (`Deny > Ask > Allow`).
    pub fn inherit_child(&self, child_requested: &PermissionPolicy) -> PermissionPolicy {
        let mut rules = BTreeMap::new();
        for cap in Capability::ALL {
            let parent_rule = self.rule_for(cap);
            let child_rule = child_requested.rule_for(cap);
            rules.insert(cap, parent_rule.strictest(child_rule));
        }
        let preset = match (self.preset, child_requested.preset) {
            (PermissionPreset::PlanOnly, _) | (_, PermissionPreset::PlanOnly) => {
                PermissionPreset::PlanOnly
            }
            (PermissionPreset::FullControl, PermissionPreset::FullControl)
                if self.full_control_confirmed && child_requested.full_control_confirmed =>
            {
                PermissionPreset::FullControl
            }
            (PermissionPreset::AskBeforeActions, PermissionPreset::AskBeforeActions) => {
                PermissionPreset::AskBeforeActions
            }
            _ => PermissionPreset::AllowSelectedAccess,
        };
        let full_control_confirmed = preset == PermissionPreset::FullControl
            && self.full_control_confirmed
            && child_requested.full_control_confirmed;
        PermissionPolicy {
            preset,
            rules,
            full_control_confirmed,
            version: self.version.max(child_requested.version),
        }
    }

    /// Evaluate a requested capability. `baseline_blocked` ALWAYS wins (FG-P001..FG-P008).
    pub fn evaluate(&self, cap: Capability, baseline_blocked: bool) -> PermissionDecision {
        if baseline_blocked {
            return PermissionDecision::BlockedBaseline;
        }
        match self.rule_for(cap) {
            CapabilityRule::Allow => PermissionDecision::Allow,
            CapabilityRule::Ask => PermissionDecision::Ask,
            CapabilityRule::Deny => PermissionDecision::Deny,
        }
    }
}

/// Structured audit record for every permission decision (never contains secrets/payloads).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionAuditEntry {
    pub id: String,
    pub timestamp_ms: u64,
    pub session_id: String,
    pub agent_id: String,
    pub workspace_id: Option<String>,
    pub capability: Capability,
    pub action: String,
    pub target: String,
    pub reason: String,
    pub decision: PermissionDecision,
    pub decided_by: String,
}

/// Structured approval prompt presented in Desktop / TUI when an action requires user confirmation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionApprovalRequest {
    pub request_id: String,
    pub session_id: String,
    pub agent_id: String,
    pub workspace_id: Option<String>,
    pub capability: Capability,
    pub action: String,
    pub target: String,
    pub reason: String,
    pub risk_level: RiskTier,
    pub destructive: bool,
    pub created_at_ms: u64,
}

/// Classify a shell command into every capability it invokes so agents cannot
/// bypass granular permissions via `run_command` / PowerShell / `sh` subprocesses.
pub fn classify_shell_command(command: &str) -> Vec<(Capability, String)> {
    let mut found: Vec<(Capability, String)> = vec![(
        Capability::TerminalExecution,
        "Shell subprocess execution requested.".to_string(),
    )];
    let lower = command.to_ascii_lowercase();
    let padded = format!(" {lower} ");

    let has_any = |needles: &[&str]| needles.iter().any(|n| padded.contains(n));

    // File deletion / destructive fs
    if has_any(&[
        " rm ",
        " rm-",
        "rm -rf",
        "rm -f",
        " del ",
        " erase ",
        " rmdir ",
        " rd ",
        "remove-item",
        "unlink ",
        "shred ",
        "truncate ",
        ";rm ",
        "|rm ",
        "&rm ",
    ]) {
        found.push((
            Capability::FileDeletion,
            "Shell command deletes files or directories.".to_string(),
        ));
    }

    // Mutating git operations (also allow read-only git status/diff/log under WorkspaceRead + GitOperations check)
    if has_any(&[
        " git add",
        " git commit",
        " git push",
        " git pull",
        " git merge",
        " git rebase",
        " git reset",
        " git checkout",
        " git switch",
        " git clean",
        " git revert",
        " git cherry-pick",
        " git stash",
        " git branch -d",
        " git tag ",
        " git init",
        " git clone",
    ]) || lower.trim_start().starts_with("git ")
        && !matches!(
            lower
                .trim_start()
                .strip_prefix("git ")
                .and_then(|r| r.split_whitespace().next()),
            Some("status" | "diff" | "log" | "show" | "rev-parse" | "branch")
        )
    {
        found.push((
            Capability::GitOperations,
            "Shell command performs a mutating git operation.".to_string(),
        ));
    }

    // Dependency installation
    if has_any(&[
        "npm install",
        "npm i ",
        "npm ci",
        "npm add",
        "pnpm add",
        "pnpm install",
        "yarn add",
        "yarn install",
        "pip install",
        "pip3 install",
        "uv pip install",
        "uv add",
        "poetry add",
        "cargo add",
        "cargo install",
        "winget install",
        "choco install",
        "brew install",
        "apt install",
        "apt-get install",
        "go get ",
    ]) {
        found.push((
            Capability::DependencyInstallation,
            "Shell command installs or mutates dependencies.".to_string(),
        ));
    }

    // Network access
    if has_any(&[
        "curl ",
        "wget ",
        "invoke-webrequest",
        "invoke-restmethod",
        " iwr ",
        " irm ",
        "http://",
        "https://",
        " ssh ",
        " scp ",
        " rsync ",
        " ftp ",
        " nc ",
        "netcat ",
        " git clone",
        " git push",
        " git fetch",
        " git pull",
    ]) {
        found.push((
            Capability::NetworkAccess,
            "Shell command accesses external network resources.".to_string(),
        ));
    }

    // Browser interaction
    if has_any(&[
        "start-process chrome",
        "start-process msedge",
        "start-process firefox",
        "start-process http",
        "start http",
        "chrome.exe",
        "msedge.exe",
        "firefox.exe",
        "playwright",
        "puppeteer",
        "open http",
        "xdg-open http",
    ]) {
        found.push((
            Capability::BrowserInteraction,
            "Shell command launches or interacts with a web browser.".to_string(),
        ));
    }

    // Environment variable inspection (sensitive)
    if has_any(&[
        "printenv",
        " env ",
        " env|",
        " env;",
        "get-childitem env:",
        "gci env:",
        "dir env:",
        "ls env:",
        "$env:",
        " set ",
        "%path%",
        "echo $",
        "process.env",
        "os.environ",
    ]) || lower.trim() == "env"
        || lower.trim() == "set"
    {
        found.push((
            Capability::EnvironmentVariableAccess,
            "Shell command inspects host environment variables.".to_string(),
        ));
    }

    // Workspace write via shell redirection or write cmdlets
    if has_any(&[
        "set-content",
        "add-content",
        "out-file",
        "new-item",
        "move-item",
        "copy-item",
        " > ",
        " >> ",
        "tee ",
    ]) {
        found.push((
            Capability::WorkspaceWrite,
            "Shell command writes or modifies files.".to_string(),
        ));
    }

    // Deduplicate preserving order
    let mut seen = std::collections::HashSet::new();
    found.retain(|(cap, _)| seen.insert(*cap));
    found
}

/// Classify a structured tool call into required capabilities and human-readable reasons.
pub fn classify_tool_call(tool_name: &str, command_or_target: Option<&str>) -> Vec<(Capability, String)> {
    match tool_name {
        "read_file" | "list_dir" | "search_files" | "git_status" | "git_diff" => {
            vec![(
                Capability::WorkspaceRead,
                format!("Tool '{tool_name}' reads workspace metadata or file contents."),
            )]
        }
        "write_file" | "edit_file" | "create_dir" => {
            vec![(
                Capability::WorkspaceWrite,
                format!("Tool '{tool_name}' creates or modifies workspace files."),
            )]
        }
        "delete_file" => {
            vec![(
                Capability::FileDeletion,
                "Tool 'delete_file' permanently removes a file from the workspace.".to_string(),
            )]
        }
        "git_stage" | "git_commit" | "git_checkout" => {
            vec![(
                Capability::GitOperations,
                format!("Tool '{tool_name}' mutates git repository state."),
            )]
        }
        "run_command" => classify_shell_command(command_or_target.unwrap_or("")),
        "browser_action" | "browser_open" => {
            vec![(
                Capability::BrowserInteraction,
                format!("Tool '{tool_name}' interacts with a web browser."),
            )]
        }
        "http_fetch" | "web_search" => {
            vec![(
                Capability::NetworkAccess,
                format!("Tool '{tool_name}' accesses external network endpoints."),
            )]
        }
        "read_env" => {
            vec![(
                Capability::EnvironmentVariableAccess,
                "Tool 'read_env' inspects host environment variables.".to_string(),
            )]
        }
        _ => {
            vec![(
                Capability::ExternalToolExecution,
                format!("External or MCP tool '{tool_name}' requested execution."),
            )]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_to_least_privilege_ask_before_actions() {
        let p = PermissionPolicy::default();
        assert_eq!(p.preset, PermissionPreset::AskBeforeActions);
        assert_eq!(p.evaluate(Capability::WorkspaceRead, false), PermissionDecision::Allow);
        assert_eq!(p.evaluate(Capability::WorkspaceWrite, false), PermissionDecision::Ask);
        assert_eq!(p.evaluate(Capability::FileDeletion, false), PermissionDecision::Ask);
        assert_eq!(p.evaluate(Capability::TerminalExecution, false), PermissionDecision::Ask);
        assert_eq!(p.evaluate(Capability::EnvironmentVariableAccess, false), PermissionDecision::Ask);
    }

    #[test]
    fn full_control_requires_explicit_confirmation_and_respects_baseline() {
        let mut p = PermissionPolicy::default();
        assert!(p.set_preset(PermissionPreset::FullControl, false).is_err());
        assert_eq!(p.preset, PermissionPreset::AskBeforeActions);

        // Even a deserialized unconfirmed FullControl cannot silently allow writes.
        let spoofed = PermissionPolicy::from_preset(PermissionPreset::FullControl);
        assert!(!spoofed.full_control_confirmed);
        assert_eq!(spoofed.evaluate(Capability::WorkspaceWrite, false), PermissionDecision::Ask);

        p.set_preset(PermissionPreset::FullControl, true).unwrap();
        assert_eq!(p.evaluate(Capability::WorkspaceWrite, false), PermissionDecision::Allow);
        // Baseline FG-P001..FG-P008 ALWAYS deny even under confirmed Full Control.
        assert_eq!(
            p.evaluate(Capability::WorkspaceRead, true),
            PermissionDecision::BlockedBaseline
        );
        assert_eq!(
            p.evaluate(Capability::TerminalExecution, true),
            PermissionDecision::BlockedBaseline
        );
    }

    #[test]
    fn child_inheritance_never_escalates_above_parent() {
        let mut parent = PermissionPolicy::from_preset(PermissionPreset::PlanOnly);
        let mut child = PermissionPolicy::default();
        child.set_preset(PermissionPreset::FullControl, true).unwrap();

        let effective = parent.inherit_child(&child);
        assert_eq!(effective.preset, PermissionPreset::PlanOnly);
        assert_eq!(effective.evaluate(Capability::WorkspaceRead, false), PermissionDecision::Allow);
        assert_eq!(effective.evaluate(Capability::WorkspaceWrite, false), PermissionDecision::Deny);
        assert_eq!(effective.evaluate(Capability::TerminalExecution, false), PermissionDecision::Deny);
        assert_eq!(effective.evaluate(Capability::FileDeletion, false), PermissionDecision::Deny);

        parent.set_preset(PermissionPreset::AllowSelectedAccess, false).unwrap();
        parent.set_rule(Capability::WorkspaceWrite, CapabilityRule::Ask);
        parent.set_rule(Capability::FileDeletion, CapabilityRule::Deny);
        let effective2 = parent.inherit_child(&child);
        assert_eq!(effective2.evaluate(Capability::WorkspaceWrite, false), PermissionDecision::Ask);
        assert_eq!(effective2.evaluate(Capability::FileDeletion, false), PermissionDecision::Deny);
    }

    #[test]
    fn shell_classifier_prevents_subprocess_bypass() {
        let caps = |cmd: &str| -> Vec<Capability> {
            classify_shell_command(cmd).into_iter().map(|(c, _)| c).collect()
        };
        assert!(caps("rm -rf dist").contains(&Capability::FileDeletion));
        assert!(caps("Remove-Item foo.txt").contains(&Capability::FileDeletion));
        assert!(caps("git push origin main").contains(&Capability::GitOperations));
        assert!(caps("git push origin main").contains(&Capability::NetworkAccess));
        assert!(caps("npm install lodash").contains(&Capability::DependencyInstallation));
        assert!(caps("curl https://example.com").contains(&Capability::NetworkAccess));
        assert!(caps("Get-ChildItem Env:").contains(&Capability::EnvironmentVariableAccess));
        assert!(caps("echo $env:OPENAI_API_KEY").contains(&Capability::EnvironmentVariableAccess));
        assert!(caps("Start-Process chrome.exe").contains(&Capability::BrowserInteraction));
    }

    #[test]
    fn revoke_and_revoke_all_take_effect_immediately() {
        let mut p = PermissionPolicy::default();
        p.set_preset(PermissionPreset::FullControl, true).unwrap();
        let v0 = p.version;
        p.revoke(Capability::FileDeletion);
        assert!(p.version > v0);
        assert_eq!(p.evaluate(Capability::FileDeletion, false), PermissionDecision::Deny);
        assert_ne!(p.preset, PermissionPreset::FullControl);

        p.revoke_all_elevated();
        assert_eq!(p.preset, PermissionPreset::PlanOnly);
        assert_eq!(p.evaluate(Capability::WorkspaceWrite, false), PermissionDecision::Deny);
        assert_eq!(p.evaluate(Capability::TerminalExecution, false), PermissionDecision::Deny);
    }
}
