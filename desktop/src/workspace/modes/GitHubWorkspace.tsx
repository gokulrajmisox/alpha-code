import { useCallback, useEffect, useMemo, useState } from "react";
import { open as openNativeDialog } from "@tauri-apps/plugin-dialog";
import {
  AlertCircle,
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  Check,
  CircleDot,
  Download,
  ExternalLink,
  FolderGit2,
  GitBranch,
  GitCommitHorizontal,
  GitMerge,
  GitPullRequest,
  Globe,
  KeyRound,
  Loader2,
  Lock,
  LogOut,
  Plus,
  RefreshCw,
  RotateCcw,
  Search,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import { useAppStore } from "../../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type {
  GitBranchInfo,
  GitCommitItem,
  GitHubAuthStatusEx,
  GitRepoStatus,
  GitStatusFile,
} from "../../lib/types";
import { cn } from "../../lib/utils";

type GitHubSection = "overview" | "repositories" | "changes" | "commits" | "prs" | "issues";

interface RepoSummary {
  name_with_owner: string;
  name: string;
  description: string | null;
  default_branch: string | null;
  is_private: boolean;
  url: string;
  pushed_at: string | null;
}

const SECTIONS: { id: GitHubSection; label: string; icon: React.ReactNode }[] = [
  { id: "overview", label: "Overview", icon: <FolderGit2 className="h-3.5 w-3.5" /> },
  { id: "repositories", label: "Repositories", icon: <Globe className="h-3.5 w-3.5" /> },
  { id: "changes", label: "Changes", icon: <GitBranch className="h-3.5 w-3.5" /> },
  { id: "commits", label: "Commits", icon: <GitCommitHorizontal className="h-3.5 w-3.5" /> },
  { id: "prs", label: "Pull Requests", icon: <GitPullRequest className="h-3.5 w-3.5" /> },
  { id: "issues", label: "Issues", icon: <CircleDot className="h-3.5 w-3.5" /> },
];

function DiffView({ diff }: { diff: string }) {
  if (!diff.trim()) {
    return (
      <div className="border border-dashed border-[var(--border-subtle)] px-4 py-8 text-center text-[12px] text-[var(--text-secondary)]">
        No diff lines to display.
      </div>
    );
  }
  return (
    <pre className="max-h-[420px] overflow-auto border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-2 font-mono text-[11px] leading-[1.55]">
      {diff.split("\n").map((line, idx) => {
        const isAdd = line.startsWith("+") && !line.startsWith("+++");
        const isDel = line.startsWith("-") && !line.startsWith("---");
        const isHunk = line.startsWith("@@") || line.startsWith("diff --git");
        return (
          <div
            key={idx}
            className={cn(
              "whitespace-pre px-2",
              isAdd && "bg-[var(--success)]/12 text-[var(--success)]",
              isDel && "bg-[var(--error)]/12 text-[var(--error)]",
              isHunk && "font-semibold text-[var(--accent)]",
              !isAdd && !isDel && !isHunk && "text-[var(--text-primary)]/90"
            )}
          >
            {line || " "}
          </div>
        );
      })}
    </pre>
  );
}

function fileStatusBadge(kind: string): { short: string; cls: string } {
  switch (kind) {
    case "added":
      return { short: "A", cls: "text-[var(--success)]" };
    case "deleted":
      return { short: "D", cls: "text-[var(--error)]" };
    case "renamed":
      return { short: "R", cls: "text-[var(--accent)]" };
    case "untracked":
      return { short: "U", cls: "text-[var(--success)]" };
    default:
      return { short: "M", cls: "text-[var(--warning)]" };
  }
}

export function GitHubWorkspace() {
  const { projects, activeProjectId, refreshProjects, setActiveProjectId, askConfirm, pushToast } =
    useAppStore();

  const activeProject = useMemo(
    () => projects.find((p) => p.id === activeProjectId) ?? null,
    [projects, activeProjectId]
  );

  const [section, setSection] = useState<GitHubSection>("overview");
  const [auth, setAuth] = useState<GitHubAuthStatusEx | null>(null);
  const [authLoading, setAuthLoading] = useState(false);
  const [deviceOpen, setDeviceOpen] = useState(false);
  const [deviceClientId, setDeviceClientId] = useState("");
  const [deviceState, setDeviceState] = useState<{
    client_id: string;
    device_code: string;
    user_code: string;
    verification_uri: string;
    status?: string;
  } | null>(null);
  const [deviceBusy, setDeviceBusy] = useState(false);

  const [repos, setRepos] = useState<RepoSummary[]>([]);
  const [repoSearch, setRepoSearch] = useState("");
  const [selectedRepo, setSelectedRepo] = useState("");
  const [reposLoading, setReposLoading] = useState(false);

  // Create / Publish modals
  const [createRepoOpen, setCreateRepoOpen] = useState(false);
  const [newRepoName, setNewRepoName] = useState("");
  const [newRepoDesc, setNewRepoDesc] = useState("");
  const [newRepoPrivate, setNewRepoPrivate] = useState(true);
  const [newRepoReadme, setNewRepoReadme] = useState(true);
  const [newRepoGitignore, setNewRepoGitignore] = useState("Node");
  const [newRepoLicense, setNewRepoLicense] = useState("mit");
  const [repoBusy, setRepoBusy] = useState(false);

  const [publishOpen, setPublishOpen] = useState(false);
  const [publishPath, setPublishPath] = useState("");
  const [publishName, setPublishName] = useState("");
  const [publishDesc, setPublishDesc] = useState("");
  const [publishPrivate, setPublishPrivate] = useState(true);

  // Local Git workspace state
  const [localRepoPath, setLocalRepoPath] = useState<string>("");
  const [gitStatus, setGitStatus] = useState<GitRepoStatus | null>(null);
  const [gitLoading, setGitLoading] = useState(false);
  const [gitBusy, setGitBusy] = useState<string | null>(null);
  const [gitError, setGitError] = useState<string | null>(null);
  const [selectedDiffFile, setSelectedDiffFile] = useState<{ path: string; staged: boolean } | null>(
    null
  );
  const [diffText, setDiffText] = useState("");
  const [commitMessage, setCommitMessage] = useState("");

  // Branches
  const [branches, setBranches] = useState<GitBranchInfo[]>([]);
  const [branchesOpen, setBranchesOpen] = useState(false);
  const [newBranchName, setNewBranchName] = useState("");
  const [renameTarget, setRenameTarget] = useState<{ old: string; draft: string } | null>(null);
  const [compareBase, setCompareBase] = useState("");
  const [compareHead, setCompareHead] = useState("");
  const [branchDiffText, setBranchDiffText] = useState<string | null>(null);

  // Commits
  const [localCommits, setLocalCommits] = useState<GitCommitItem[]>([]);
  const [remoteCommits, setRemoteCommits] = useState<Record<string, unknown>[]>([]);
  const [commitsSource, setCommitsSource] = useState<"local" | "remote">("local");

  // PRs
  const [prStateFilter, setPrStateFilter] = useState<"open" | "closed" | "all">("open");
  const [prs, setPrs] = useState<Record<string, unknown>[]>([]);
  const [prLoading, setPrLoading] = useState(false);
  const [selectedPr, setSelectedPr] = useState<Record<string, unknown> | null>(null);
  const [prFiles, setPrFiles] = useState<Record<string, unknown>[]>([]);
  const [createPrOpen, setCreatePrOpen] = useState(false);
  const [prTitle, setPrTitle] = useState("");
  const [prBody, setPrBody] = useState("");
  const [prBase, setPrBase] = useState("main");
  const [prConfirmed, setPrConfirmed] = useState(false);

  // Issues
  const [issueStateFilter, setIssueStateFilter] = useState<"open" | "closed" | "all">("open");
  const [issues, setIssues] = useState<Record<string, unknown>[]>([]);
  const [issueLoading, setIssueLoading] = useState(false);
  const [createIssueOpen, setCreateIssueOpen] = useState(false);
  const [issueTitle, setIssueTitle] = useState("");
  const [issueBody, setIssueBody] = useState("");
  const [issueLabels, setIssueLabels] = useState("");
  const [editingIssue, setEditingIssue] = useState<{
    number: number;
    title: string;
    body: string;
    addLabels: string;
    assignees: string;
  } | null>(null);

  useEffect(() => {
    if (activeProject?.path && !localRepoPath) {
      setLocalRepoPath(activeProject.path);
    }
  }, [activeProject?.path, localRepoPath]);

  useEffect(() => {
    if (activeProject?.path && !publishPath) {
      setPublishPath(activeProject.path);
      setPublishName(activeProject.name.toLowerCase().replace(/[^a-z0-9._-]+/g, "-"));
    }
  }, [activeProject, publishPath]);

  const loadAuth = useCallback(async () => {
    if (!isTauriRuntime()) return;
    setAuthLoading(true);
    try {
      const st = await alphaIpc.githubStatus();
      setAuth(st);
    } catch (err) {
      pushToast({ tone: "error", title: "GitHub status failed", description: String(err) });
    } finally {
      setAuthLoading(false);
    }
  }, [pushToast]);

  const loadRepos = useCallback(
    async (q?: string) => {
      if (!isTauriRuntime()) return;
      setReposLoading(true);
      try {
        const list = await alphaIpc.githubListRepos(q?.trim() || null, 40);
        setRepos(list);
        if (!selectedRepo && list.length > 0) {
          setSelectedRepo(list[0].name_with_owner);
        }
      } catch (err) {
        pushToast({ tone: "error", title: "Could not load repos", description: String(err) });
      } finally {
        setReposLoading(false);
      }
    },
    [selectedRepo, pushToast]
  );

  const loadLocalGit = useCallback(async () => {
    if (!isTauriRuntime() || !localRepoPath.trim()) {
      setGitStatus(null);
      setBranches([]);
      setLocalCommits([]);
      return;
    }
    setGitLoading(true);
    setGitError(null);
    try {
      const st = await alphaIpc.gitWsStatus(localRepoPath);
      setGitStatus(st);
      if (st?.is_git_repo) {
        const [brs, cms] = await Promise.all([
          alphaIpc.gitWsBranches(localRepoPath).catch(() => []),
          alphaIpc.gitWsCommits(localRepoPath, 30).catch(() => []),
        ]);
        setBranches(brs);
        setLocalCommits(cms);
        if (!compareBase && brs.length > 0) setCompareBase(brs[0].name);
        if (!compareHead && st.branch) setCompareHead(st.branch);
      } else {
        setBranches([]);
        setLocalCommits([]);
      }
    } catch (err) {
      setGitError(String(err));
    } finally {
      setGitLoading(false);
    }
  }, [localRepoPath, compareBase, compareHead]);

  const loadDiff = useCallback(
    async (file: string | null, staged: boolean) => {
      if (!isTauriRuntime() || !localRepoPath.trim()) return;
      try {
        const d = await alphaIpc.gitWsDiff(localRepoPath, file, staged);
        setDiffText(d);
      } catch (err) {
        setDiffText(`Failed loading diff: ${String(err)}`);
      }
    },
    [localRepoPath]
  );

  const loadRemoteCommits = useCallback(async () => {
    if (!isTauriRuntime() || !selectedRepo) return;
    try {
      const list = await alphaIpc.githubListCommits(selectedRepo, 25);
      setRemoteCommits(list);
    } catch (err) {
      pushToast({ tone: "error", title: "Could not load GitHub commits", description: String(err) });
    }
  }, [selectedRepo, pushToast]);

  const loadPrs = useCallback(async () => {
    if (!isTauriRuntime() || !selectedRepo) return;
    setPrLoading(true);
    try {
      const list = await alphaIpc.githubListPrs(selectedRepo, prStateFilter, 30);
      setPrs(list);
    } catch (err) {
      pushToast({ tone: "error", title: "Could not load pull requests", description: String(err) });
    } finally {
      setPrLoading(false);
    }
  }, [selectedRepo, prStateFilter, pushToast]);

  const loadIssues = useCallback(async () => {
    if (!isTauriRuntime() || !selectedRepo) return;
    setIssueLoading(true);
    try {
      const list = await alphaIpc.githubListIssues(selectedRepo, issueStateFilter, 30);
      setIssues(list);
    } catch (err) {
      pushToast({ tone: "error", title: "Could not load issues", description: String(err) });
    } finally {
      setIssueLoading(false);
    }
  }, [selectedRepo, issueStateFilter, pushToast]);

  useEffect(() => {
    void loadAuth();
  }, [loadAuth]);

  useEffect(() => {
    if (auth?.authenticated) {
      void loadRepos();
    }
  }, [auth?.authenticated, loadRepos]);

  useEffect(() => {
    if (section === "changes" || section === "commits" || section === "overview") {
      void loadLocalGit();
    }
    if (section === "commits" && commitsSource === "remote" && selectedRepo) {
      void loadRemoteCommits();
    }
    if (section === "prs" && selectedRepo) {
      void loadPrs();
    }
    if (section === "issues" && selectedRepo) {
      void loadIssues();
    }
  }, [section, commitsSource, selectedRepo, loadLocalGit, loadRemoteCommits, loadPrs, loadIssues]);

  useEffect(() => {
    if (section === "changes" && gitStatus?.is_git_repo) {
      void loadDiff(selectedDiffFile?.path ?? null, selectedDiffFile?.staged ?? false);
    }
  }, [section, gitStatus?.is_git_repo, selectedDiffFile, loadDiff]);

  const handleBrowserOAuth = async () => {
    if (!isTauriRuntime()) {
      pushToast({ tone: "info", title: "Desktop runtime required for GitHub OAuth." });
      return;
    }
    try {
      const msg = await alphaIpc.githubOauthLaunchBrowser();
      pushToast({ tone: "info", title: "GitHub OAuth started", description: msg });
    } catch (err) {
      pushToast({ tone: "error", title: "Could not launch sign-in", description: String(err) });
    }
  };

  const handleStartDeviceFlow = async () => {
    setDeviceBusy(true);
    try {
      const res = await alphaIpc.githubOauthStartDevice(deviceClientId.trim() || null);
      setDeviceState({
        client_id: String(res.client_id ?? deviceClientId.trim()),
        device_code: String(res.device_code ?? ""),
        user_code: String(res.user_code ?? ""),
        verification_uri: String(res.verification_uri ?? "https://github.com/login/device"),
        status: "authorization_pending",
      });
    } catch (err) {
      pushToast({ tone: "error", title: "Device Flow unavailable", description: String(err) });
    } finally {
      setDeviceBusy(false);
    }
  };

  const handlePollDeviceFlow = async () => {
    if (!deviceState) return;
    setDeviceBusy(true);
    try {
      const res = await alphaIpc.githubOauthPollDevice(
        deviceState.client_id,
        deviceState.device_code
      );
      if (res.status === "connected") {
        setDeviceState(null);
        setDeviceOpen(false);
        pushToast({ tone: "success", title: "Connected to GitHub" });
        await loadAuth();
      } else {
        setDeviceState({ ...deviceState, status: res.status });
        pushToast({ tone: "info", title: `Authorization status: ${res.status}` });
      }
    } catch (err) {
      pushToast({ tone: "error", title: "OAuth verification failed", description: String(err) });
    } finally {
      setDeviceBusy(false);
    }
  };

  const handleDisconnect = () => {
    askConfirm({
      title: "Disconnect GitHub account?",
      description:
        "Clears Alpha Code's Windows Credential Manager OAuth token and logs out GitHub CLI on github.com.",
      confirmLabel: "Disconnect",
      danger: true,
      onConfirm: async () => {
        try {
          const msg = await alphaIpc.githubDisconnect();
          pushToast({ tone: "success", title: "Disconnected", description: msg });
          setRepos([]);
          setSelectedRepo("");
          await loadAuth();
        } catch (err) {
          pushToast({ tone: "error", title: "Disconnect failed", description: String(err) });
        }
      },
    });
  };

  const handlePickLocalFolder = async (onPick: (folder: string) => void) => {
    if (!isTauriRuntime()) return;
    try {
      const chosen = await openNativeDialog({ directory: true, multiple: false });
      if (typeof chosen === "string" && chosen.trim()) {
        onPick(chosen.trim());
      }
    } catch (err) {
      pushToast({ tone: "error", title: "Folder picker failed", description: String(err) });
    }
  };

  const handleCreateRepo = async () => {
    if (!newRepoName.trim()) return;
    setRepoBusy(true);
    try {
      await alphaIpc.githubCreateRepo({
        name: newRepoName.trim(),
        description: newRepoDesc.trim() || null,
        isPrivate: newRepoPrivate,
        initReadme: newRepoReadme,
        gitignoreTemplate: newRepoGitignore.trim() || null,
        licenseTemplate: newRepoLicense.trim() || null,
      });
      pushToast({ tone: "success", title: `Created ${newRepoName.trim()}` });
      setCreateRepoOpen(false);
      setNewRepoName("");
      setNewRepoDesc("");
      await loadRepos();
    } catch (err) {
      pushToast({ tone: "error", title: "Create repository failed", description: String(err) });
    } finally {
      setRepoBusy(false);
    }
  };

  const handlePublishLocal = async () => {
    if (!publishPath.trim() || !publishName.trim()) return;
    setRepoBusy(true);
    try {
      await alphaIpc.githubPublishLocalRepo({
        localPath: publishPath.trim(),
        name: publishName.trim(),
        description: publishDesc.trim() || null,
        isPrivate: publishPrivate,
      });
      pushToast({
        tone: "success",
        title: `Published ${publishName.trim()}`,
        description: "Initialized Git (if needed), linked origin, and pushed to GitHub.",
      });
      setPublishOpen(false);
      setLocalRepoPath(publishPath.trim());
      await Promise.all([loadRepos(), loadLocalGit()]);
    } catch (err) {
      pushToast({ tone: "error", title: "Publish failed", description: String(err) });
    } finally {
      setRepoBusy(false);
    }
  };

  const handleCloneRepo = async (repo: RepoSummary) => {
    if (!isTauriRuntime()) return;
    const parent = await openNativeDialog({ directory: true, multiple: false });
    if (typeof parent !== "string" || !parent.trim()) return;
    const target = `${parent.replace(/[\\/]+$/, "")}\\${repo.name}`;
    setRepoBusy(true);
    try {
      await alphaIpc.githubCloneRepo(repo.name_with_owner, target);
      const imported = await alphaIpc.importProject(target).catch(() => null);
      if (imported) {
        await refreshProjects();
        setActiveProjectId(imported.id);
      }
      setLocalRepoPath(target);
      pushToast({ tone: "success", title: `Cloned ${repo.name_with_owner}`, description: target });
    } catch (err) {
      pushToast({ tone: "error", title: "Clone failed", description: String(err) });
    } finally {
      setRepoBusy(false);
    }
  };

  const runGitAction = async (label: string, fn: () => Promise<unknown>) => {
    setGitBusy(label);
    try {
      const out = await fn();
      if (typeof out === "string" && out.trim()) {
        pushToast({ tone: "success", title: label, description: out.slice(0, 200) });
      }
      await loadLocalGit();
      if (selectedDiffFile) {
        await loadDiff(selectedDiffFile.path, selectedDiffFile.staged);
      }
    } catch (err) {
      pushToast({ tone: "error", title: `${label} failed`, description: String(err) });
    } finally {
      setGitBusy(null);
    }
  };

  const handleDiscardFile = (file: GitStatusFile) => {
    askConfirm({
      title: `Discard changes in ${file.path}?`,
      description:
        "This permanently discards uncommitted changes for this file (or deletes it if untracked).",
      confirmLabel: "Discard",
      danger: true,
      onConfirm: async () => {
        await runGitAction("Discard", () =>
          alphaIpc.gitWsDiscardFile(localRepoPath, file.path, true)
        );
      },
    });
  };

  const handleCommit = async (pushAfter: boolean) => {
    if (!commitMessage.trim() || !localRepoPath.trim()) return;
    await runGitAction(pushAfter ? "Commit & Push" : "Commit", async () => {
      const msg = await alphaIpc.gitWsCommit(localRepoPath, commitMessage.trim());
      setCommitMessage("");
      if (pushAfter) {
        const pushOp = gitStatus?.upstream ? "push" : "push_upstream";
        await alphaIpc.gitWsRemoteOp(localRepoPath, pushOp);
      }
      return msg;
    });
  };

  const stagedFiles = useMemo(
    () => (gitStatus?.files ?? []).filter((f) => f.staged),
    [gitStatus?.files]
  );
  const unstagedFiles = useMemo(
    () => (gitStatus?.files ?? []).filter((f) => !f.staged),
    [gitStatus?.files]
  );

  const handleCreatePr = async () => {
    if (!localRepoPath.trim() || !prTitle.trim() || !prConfirmed) return;
    try {
      await alphaIpc.githubCreatePr({
        repoDir: localRepoPath,
        title: prTitle.trim(),
        body: prBody.trim(),
        base: prBase.trim() || null,
        confirmed: true,
      });
      pushToast({ tone: "success", title: "Pull request created" });
      setCreatePrOpen(false);
      setPrTitle("");
      setPrBody("");
      setPrConfirmed(false);
      await loadPrs();
    } catch (err) {
      pushToast({ tone: "error", title: "Create PR failed", description: String(err) });
    }
  };

  const handleSelectPr = async (pr: Record<string, unknown>) => {
    setSelectedPr(pr);
    setPrFiles([]);
    if (!selectedRepo || typeof pr.number !== "number") return;
    const files = await alphaIpc.githubPrFiles(selectedRepo, pr.number).catch(() => []);
    setPrFiles(files);
  };

  const handleMergePr = (pr: Record<string, unknown>, method: "squash" | "merge" | "rebase") => {
    const num = Number(pr.number);
    if (!selectedRepo || !Number.isFinite(num)) return;
    askConfirm({
      title: `Merge PR #${num} (${method})?`,
      description: `Merges "${String(pr.title ?? "")}" into its base branch on GitHub.`,
      confirmLabel: "Merge PR",
      danger: false,
      onConfirm: async () => {
        try {
          await alphaIpc.githubMergePr(selectedRepo, num, method, true);
          pushToast({ tone: "success", title: `Merged PR #${num}` });
          setSelectedPr(null);
          await loadPrs();
        } catch (err) {
          pushToast({ tone: "error", title: "Merge PR failed", description: String(err) });
        }
      },
    });
  };

  const handleCreateIssue = async () => {
    if (!selectedRepo || !issueTitle.trim()) return;
    try {
      const labels = issueLabels
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean);
      await alphaIpc.githubCreateIssue(selectedRepo, issueTitle.trim(), issueBody.trim(), labels);
      pushToast({ tone: "success", title: "Issue created" });
      setCreateIssueOpen(false);
      setIssueTitle("");
      setIssueBody("");
      setIssueLabels("");
      await loadIssues();
    } catch (err) {
      pushToast({ tone: "error", title: "Create issue failed", description: String(err) });
    }
  };

  const handleSaveIssueEdit = async () => {
    if (!selectedRepo || !editingIssue) return;
    try {
      await alphaIpc.githubEditIssue({
        repo: selectedRepo,
        number: editingIssue.number,
        title: editingIssue.title.trim() || null,
        body: editingIssue.body,
        addLabels: editingIssue.addLabels
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
        assignees: editingIssue.assignees
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
      });
      pushToast({ tone: "success", title: `Updated issue #${editingIssue.number}` });
      setEditingIssue(null);
      await loadIssues();
    } catch (err) {
      pushToast({ tone: "error", title: "Issue edit failed", description: String(err) });
    }
  };

  const handleToggleIssueState = async (issue: Record<string, unknown>) => {
    const num = Number(issue.number);
    const isClosed = String(issue.state ?? "").toUpperCase() === "CLOSED";
    if (!selectedRepo || !Number.isFinite(num)) return;
    try {
      await alphaIpc.githubSetIssueState(selectedRepo, num, !isClosed);
      pushToast({
        tone: "success",
        title: !isClosed ? `Closed issue #${num}` : `Reopened issue #${num}`,
      });
      await loadIssues();
    } catch (err) {
      pushToast({ tone: "error", title: "Issue update failed", description: String(err) });
    }
  };

  return (
    <div className="flex h-full min-h-0 flex-1 overflow-hidden bg-[var(--bg-canvas)]">
      {/* Minimal GitHub Section Sidebar */}
      <nav
        aria-label="GitHub sections"
        className="flex w-52 shrink-0 flex-col border-r border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3"
      >
        <div className="mb-3 px-2 font-mono text-[10px] font-semibold uppercase tracking-[0.08em] text-[var(--text-secondary)]">
          GitHub & Git
        </div>
        <div className="space-y-0.5">
          {SECTIONS.map((s) => {
            const active = section === s.id;
            return (
              <button
                key={s.id}
                type="button"
                onClick={() => setSection(s.id)}
                className={cn(
                  "flex w-full items-center gap-2.5 px-2.5 py-2 text-left text-[12.5px] transition-colors cursor-pointer",
                  active
                    ? "border-l-2 border-[var(--accent)] bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                    : "border-l-2 border-transparent font-medium text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
                )}
              >
                {s.icon}
                <span>{s.label}</span>
              </button>
            );
          })}
        </div>

        {/* Account Summary Footer */}
        <div className="mt-auto border-t border-[var(--border-subtle)] pt-3">
          {auth?.authenticated ? (
            <div className="space-y-2 px-1">
              <div className="flex items-center gap-2">
                {auth.avatar_url ? (
                  <img
                    src={auth.avatar_url}
                    alt={auth.account || "GitHub user"}
                    className="h-7 w-7 border border-[var(--border-subtle)] object-cover"
                  />
                ) : (
                  <div className="flex h-7 w-7 items-center justify-center border border-[var(--border-subtle)] bg-[var(--bg-canvas)] font-mono text-[11px] font-semibold">
                    {(auth.account || "G")[0]?.toUpperCase()}
                  </div>
                )}
                <div className="min-w-0 flex-1">
                  <div className="truncate text-[12px] font-semibold text-[var(--text-primary)]">
                    {auth.display_name || auth.account}
                  </div>
                  <div className="truncate font-mono text-[10px] text-[var(--text-secondary)]">
                    @{auth.account}
                  </div>
                </div>
              </div>
              <button
                type="button"
                onClick={handleDisconnect}
                className="btn-tertiary btn-sm w-full justify-start gap-1.5 text-[11px] text-[var(--error)]"
              >
                <LogOut className="h-3 w-3" />
                Disconnect
              </button>
            </div>
          ) : (
            <button
              type="button"
              onClick={() => void handleBrowserOAuth()}
              className="btn-primary btn-sm w-full gap-1.5"
            >
              <KeyRound className="h-3.5 w-3.5" />
              Sign in with GitHub
            </button>
          )}
        </div>
      </nav>

      {/* Main Content */}
      <div className="min-w-0 flex-1 overflow-y-auto px-6 py-5">
        <div className="mx-auto max-w-[980px] space-y-5">
          {/* Header Strip for Selected Repo / Local Folder */}
          <div className="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border-subtle)] pb-3">
            <div>
              <h1 className="text-[18px] font-semibold tracking-[-0.02em] text-[var(--text-primary)]">
                {SECTIONS.find((s) => s.id === section)?.label}
              </h1>
              <div className="mt-0.5 font-mono text-[11px] text-[var(--text-secondary)]">
                {section === "changes" || (section === "commits" && commitsSource === "local")
                  ? localRepoPath || "No local folder selected"
                  : selectedRepo || "Select or connect a GitHub repository"}
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              {(section === "changes" || section === "commits" || section === "overview") && (
                <button
                  type="button"
                  onClick={() => void handlePickLocalFolder((p) => setLocalRepoPath(p))}
                  className="btn-secondary btn-sm gap-1.5"
                >
                  <FolderGit2 className="h-3.5 w-3.5" />
                  Folder…
                </button>
              )}

              {(section === "prs" || section === "issues" || (section === "commits" && commitsSource === "remote")) &&
                repos.length > 0 && (
                  <select
                    aria-label="Select GitHub repository"
                    value={selectedRepo}
                    onChange={(e) => setSelectedRepo(e.target.value)}
                    className="swiss-input h-8 px-2.5 font-mono text-[11.5px]"
                  >
                    {repos.map((r) => (
                      <option key={r.name_with_owner} value={r.name_with_owner}>
                        {r.name_with_owner}
                      </option>
                    ))}
                  </select>
                )}

              <button
                type="button"
                onClick={() => {
                  void loadAuth();
                  if (auth?.authenticated) void loadRepos(repoSearch);
                  void loadLocalGit();
                  if (section === "prs") void loadPrs();
                  if (section === "issues") void loadIssues();
                }}
                className="btn-tertiary btn-sm gap-1"
              >
                <RefreshCw className={cn("h-3.5 w-3.5", (authLoading || gitLoading || reposLoading) && "animate-spin")} />
                Refresh
              </button>
            </div>
          </div>

          {/* OVERVIEW */}
          {section === "overview" && (
            <div className="space-y-4">
              {/* Native OAuth Connection Card */}
              <div className="border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                <div className="flex flex-wrap items-start justify-between gap-4">
                  <div className="flex items-start gap-3">
                    {auth?.authenticated && auth.avatar_url ? (
                      <img
                        src={auth.avatar_url}
                        alt={auth.account || "GitHub"}
                        className="h-11 w-11 border border-[var(--border-subtle)] object-cover"
                      />
                    ) : (
                      <div className="flex h-11 w-11 items-center justify-center border border-[var(--border-subtle)] bg-[var(--bg-canvas)] text-[var(--accent)]">
                        <KeyRound className="h-5 w-5" />
                      </div>
                    )}
                    <div>
                      <div className="flex items-center gap-2">
                        <span className="text-[14px] font-semibold text-[var(--text-primary)]">
                          {auth?.authenticated
                            ? `Connected as ${auth.display_name || auth.account}`
                            : auth?.expired
                              ? "GitHub session expired"
                              : "Connect GitHub with OAuth"}
                        </span>
                        {auth?.authenticated && (
                          <span className="border border-[var(--success)]/40 bg-[var(--success)]/10 px-1.5 py-0.5 font-mono text-[9.5px] uppercase text-[var(--success)]">
                            {auth.auth_method === "oauth_device" ? "Device OAuth" : "Browser OAuth"}
                          </span>
                        )}
                      </div>
                      <p className="mt-1 text-[12.5px] text-[var(--text-secondary)]">
                        {auth?.authenticated
                          ? `@${auth.account} on ${auth.host}${auth.scopes.length ? ` · Scopes: ${auth.scopes.join(", ")}` : ""}`
                          : auth?.message ||
                            "No personal access tokens required. Sign in via GitHub OAuth stored securely in Windows Credential Manager."}
                      </p>
                    </div>
                  </div>

                  <div className="flex flex-wrap items-center gap-2">
                    {auth?.authenticated ? (
                      <button type="button" onClick={handleDisconnect} className="btn-secondary btn-sm text-[var(--error)]">
                        Disconnect
                      </button>
                    ) : (
                      <>
                        <button type="button" onClick={() => void handleBrowserOAuth()} className="btn-primary btn-sm gap-1.5">
                          <KeyRound className="h-3.5 w-3.5" />
                          Sign in with GitHub
                        </button>
                        <button
                          type="button"
                          onClick={() => setDeviceOpen((v) => !v)}
                          className="btn-secondary btn-sm"
                        >
                          Device Flow
                        </button>
                      </>
                    )}
                  </div>
                </div>

                {auth?.expired && (
                  <div className="mt-3 flex items-center gap-2 border border-[var(--warning)]/40 bg-[var(--warning)]/10 px-3 py-2 text-[12px] text-[var(--warning)]">
                    <AlertTriangle className="h-4 w-4 shrink-0" />
                    <span>Your GitHub authorization expired or was revoked. Sign in again to restore access.</span>
                  </div>
                )}

                {deviceOpen && !auth?.authenticated && (
                  <div className="mt-4 space-y-2.5 border-t border-[var(--border-subtle)] pt-3">
                    <div className="text-[12px] text-[var(--text-secondary)]">
                      Optional native OAuth Device Flow using Windows Credential Manager (`keyring`). Leave blank if <code>ALPHA_GITHUB_CLIENT_ID</code> is set in your environment.
                    </div>
                    <div className="flex flex-wrap gap-2">
                      <input
                        value={deviceClientId}
                        onChange={(e) => setDeviceClientId(e.target.value)}
                        placeholder="OAuth Client ID (optional)"
                        className="swiss-input h-8 flex-1 min-w-[240px] px-2.5 font-mono text-[11.5px]"
                      />
                      <button
                        type="button"
                        disabled={deviceBusy}
                        onClick={() => void handleStartDeviceFlow()}
                        className="btn-primary btn-sm"
                      >
                        {deviceBusy ? <Loader2 className="h-3.5 w-3.5 animate-spin" /> : "Start Device Flow"}
                      </button>
                    </div>
                    {deviceState && (
                      <div className="flex flex-wrap items-center justify-between gap-3 border border-[var(--accent)]/40 bg-[var(--accent-soft)] p-3 text-[12px]">
                        <div>
                          Open{" "}
                          <a
                            href={deviceState.verification_uri}
                            target="_blank"
                            rel="noreferrer"
                            className="font-mono font-semibold text-[var(--accent)] underline"
                          >
                            {deviceState.verification_uri}
                          </a>{" "}
                          and enter code{" "}
                          <code className="border border-[var(--border-strong)] bg-[var(--bg-surface)] px-2 py-0.5 font-mono font-bold">
                            {deviceState.user_code}
                          </code>
                          {deviceState.status && (
                            <span className="ml-2 font-mono text-[11px] text-[var(--text-secondary)]">
                              ({deviceState.status})
                            </span>
                          )}
                        </div>
                        <button
                          type="button"
                          disabled={deviceBusy}
                          onClick={() => void handlePollDeviceFlow()}
                          className="btn-primary btn-sm"
                        >
                          I Authorized — Verify
                        </button>
                      </div>
                    )}
                  </div>
                )}
              </div>

              {/* Quick Actions */}
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
                <button
                  type="button"
                  onClick={() => {
                    setSection("repositories");
                    setCreateRepoOpen(true);
                  }}
                  className="border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 text-left transition-colors hover:border-[var(--accent)] cursor-pointer"
                >
                  <Plus className="mb-2 h-4 w-4 text-[var(--accent)]" />
                  <div className="text-[13px] font-semibold">Create repository</div>
                  <div className="mt-0.5 text-[11.5px] text-[var(--text-secondary)]">
                    Public or private with README, .gitignore, and license.
                  </div>
                </button>
                <button
                  type="button"
                  onClick={() => {
                    setSection("repositories");
                    setPublishOpen(true);
                  }}
                  className="border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 text-left transition-colors hover:border-[var(--accent)] cursor-pointer"
                >
                  <Upload className="mb-2 h-4 w-4 text-[var(--accent)]" />
                  <div className="text-[13px] font-semibold">Publish local project</div>
                  <div className="mt-0.5 text-[11.5px] text-[var(--text-secondary)]">
                    Auto-initialize Git, connect origin, and push to GitHub.
                  </div>
                </button>
                <button
                  type="button"
                  onClick={() => setSection("changes")}
                  className="border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 text-left transition-colors hover:border-[var(--accent)] cursor-pointer"
                >
                  <GitBranch className="mb-2 h-4 w-4 text-[var(--accent)]" />
                  <div className="text-[13px] font-semibold">Review local changes</div>
                  <div className="mt-0.5 text-[11.5px] text-[var(--text-secondary)]">
                    {gitStatus?.is_git_repo
                      ? `${gitStatus.branch} · ${gitStatus.files.length} changed file${gitStatus.files.length === 1 ? "" : "s"}`
                      : "Stage, diff, commit, sync, and manage branches."}
                  </div>
                </button>
              </div>
            </div>
          )}

          {/* REPOSITORIES */}
          {section === "repositories" && (
            <div className="space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="swiss-input flex h-8 flex-1 min-w-[220px] items-center gap-2 px-2.5">
                  <Search className="h-3.5 w-3.5 text-[var(--text-secondary)]" />
                  <input
                    value={repoSearch}
                    onChange={(e) => setRepoSearch(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") void loadRepos(repoSearch);
                    }}
                    placeholder="Filter repositories…"
                    className="w-full bg-transparent text-[12.5px] focus:outline-none"
                  />
                </div>
                <button type="button" onClick={() => void loadRepos(repoSearch)} className="btn-secondary btn-sm">
                  Search
                </button>
                <button type="button" onClick={() => setPublishOpen(true)} className="btn-secondary btn-sm gap-1">
                  <Upload className="h-3.5 w-3.5" /> Publish Local
                </button>
                <button type="button" onClick={() => setCreateRepoOpen(true)} className="btn-primary btn-sm gap-1">
                  <Plus className="h-3.5 w-3.5" /> Create Repo
                </button>
              </div>

              {createRepoOpen && (
                <div className="space-y-3 border border-[var(--accent)]/40 bg-[var(--bg-surface)] p-4">
                  <div className="flex items-center justify-between">
                    <span className="text-[13px] font-semibold">Create GitHub Repository</span>
                    <button type="button" onClick={() => setCreateRepoOpen(false)} className="text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer">
                      <X className="h-4 w-4" />
                    </button>
                  </div>
                  <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                    <input value={newRepoName} onChange={(e) => setNewRepoName(e.target.value)} placeholder="Repository name" className="swiss-input h-8.5 px-2.5 text-[12.5px]" />
                    <input value={newRepoDesc} onChange={(e) => setNewRepoDesc(e.target.value)} placeholder="Description (optional)" className="swiss-input h-8.5 px-2.5 text-[12.5px]" />
                    <input value={newRepoGitignore} onChange={(e) => setNewRepoGitignore(e.target.value)} placeholder=".gitignore template (e.g. Node, Rust)" className="swiss-input h-8.5 px-2.5 text-[12px]" />
                    <input value={newRepoLicense} onChange={(e) => setNewRepoLicense(e.target.value)} placeholder="License (e.g. mit, apache-2.0)" className="swiss-input h-8.5 px-2.5 text-[12px]" />
                  </div>
                  <div className="flex flex-wrap items-center gap-4 text-[12px]">
                    <label className="flex items-center gap-1.5 cursor-pointer">
                      <input type="checkbox" checked={newRepoPrivate} onChange={(e) => setNewRepoPrivate(e.target.checked)} />
                      Private repository
                    </label>
                    <label className="flex items-center gap-1.5 cursor-pointer">
                      <input type="checkbox" checked={newRepoReadme} onChange={(e) => setNewRepoReadme(e.target.checked)} />
                      Initialize with README
                    </label>
                  </div>
                  <div className="flex justify-end gap-2">
                    <button type="button" onClick={() => setCreateRepoOpen(false)} className="btn-secondary btn-sm">Cancel</button>
                    <button type="button" disabled={repoBusy || !newRepoName.trim()} onClick={() => void handleCreateRepo()} className="btn-primary btn-sm">
                      {repoBusy ? "Creating…" : "Create on GitHub"}
                    </button>
                  </div>
                </div>
              )}

              {publishOpen && (
                <div className="space-y-3 border border-[var(--accent)]/40 bg-[var(--bg-surface)] p-4">
                  <div className="flex items-center justify-between">
                    <span className="text-[13px] font-semibold">Publish Local Project to GitHub</span>
                    <button type="button" onClick={() => setPublishOpen(false)} className="text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer">
                      <X className="h-4 w-4" />
                    </button>
                  </div>
                  <div className="flex gap-2">
                    <input value={publishPath} onChange={(e) => setPublishPath(e.target.value)} placeholder="Local folder path" className="swiss-input h-8.5 flex-1 px-2.5 font-mono text-[11.5px]" />
                    <button type="button" onClick={() => void handlePickLocalFolder((p) => setPublishPath(p))} className="btn-secondary btn-sm">Browse…</button>
                  </div>
                  <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                    <input value={publishName} onChange={(e) => setPublishName(e.target.value)} placeholder="GitHub repo name" className="swiss-input h-8.5 px-2.5 text-[12.5px]" />
                    <input value={publishDesc} onChange={(e) => setPublishDesc(e.target.value)} placeholder="Description (optional)" className="swiss-input h-8.5 px-2.5 text-[12.5px]" />
                  </div>
                  <label className="flex items-center gap-1.5 text-[12px] cursor-pointer">
                    <input type="checkbox" checked={publishPrivate} onChange={(e) => setPublishPrivate(e.target.checked)} />
                    Private repository
                  </label>
                  <div className="flex justify-end gap-2">
                    <button type="button" onClick={() => setPublishOpen(false)} className="btn-secondary btn-sm">Cancel</button>
                    <button type="button" disabled={repoBusy || !publishPath.trim() || !publishName.trim()} onClick={() => void handlePublishLocal()} className="btn-primary btn-sm">
                      {repoBusy ? "Publishing…" : "Init & Publish"}
                    </button>
                  </div>
                </div>
              )}

              {!auth?.authenticated ? (
                <div className="border border-dashed border-[var(--border-subtle)] p-8 text-center text-[12.5px] text-[var(--text-secondary)]">
                  Sign in with GitHub on the Overview tab to browse, create, clone, or publish repositories.
                </div>
              ) : reposLoading ? (
                <div className="flex items-center gap-2 py-8 text-[12.5px] text-[var(--text-secondary)]">
                  <Loader2 className="h-4 w-4 animate-spin text-[var(--accent)]" /> Loading repositories…
                </div>
              ) : repos.length === 0 ? (
                <div className="border border-dashed border-[var(--border-subtle)] p-8 text-center text-[12.5px] text-[var(--text-secondary)]">
                  No matching repositories found.
                </div>
              ) : (
                <div className="divide-y divide-[var(--border-subtle)] border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
                  {repos.map((r) => (
                    <div key={r.name_with_owner} className="flex flex-wrap items-center justify-between gap-3 px-4 py-3">
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2">
                          <button
                            type="button"
                            onClick={() => setSelectedRepo(r.name_with_owner)}
                            className={cn(
                              "truncate text-left font-mono text-[12.5px] font-semibold cursor-pointer hover:text-[var(--accent)]",
                              selectedRepo === r.name_with_owner && "text-[var(--accent)]"
                            )}
                          >
                            {r.name_with_owner}
                          </button>
                          <span className="inline-flex items-center gap-1 border border-[var(--border-subtle)] px-1.5 py-0.5 font-mono text-[9.5px] uppercase text-[var(--text-secondary)]">
                            {r.is_private ? <Lock className="h-2.5 w-2.5" /> : <Globe className="h-2.5 w-2.5" />}
                            {r.is_private ? "Private" : "Public"}
                          </span>
                          {r.default_branch && (
                            <span className="font-mono text-[10px] text-[var(--text-secondary)]">{r.default_branch}</span>
                          )}
                        </div>
                        {r.description && (
                          <div className="mt-0.5 truncate text-[12px] text-[var(--text-secondary)]">{r.description}</div>
                        )}
                      </div>
                      <div className="flex shrink-0 items-center gap-1.5">
                        <button type="button" disabled={repoBusy} onClick={() => void handleCloneRepo(r)} className="btn-secondary btn-sm gap-1">
                          <Download className="h-3 w-3" /> Clone
                        </button>
                        <a
                          href={r.url}
                          target="_blank"
                          rel="noreferrer"
                          className="btn-tertiary btn-sm gap-1"
                        >
                          <ExternalLink className="h-3 w-3" /> GitHub
                        </a>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}

          {/* LOCAL GIT CHANGES + BRANCHES */}
          {section === "changes" && (
            <div className="space-y-4">
              {!localRepoPath.trim() ? (
                <div className="border border-dashed border-[var(--border-subtle)] p-8 text-center">
                  <div className="text-[13px] font-semibold">No local repository selected</div>
                  <p className="mt-1 text-[12px] text-[var(--text-secondary)]">
                    Select an active project or browse any folder on disk to review Git changes.
                  </p>
                  <button
                    type="button"
                    onClick={() => void handlePickLocalFolder((p) => setLocalRepoPath(p))}
                    className="btn-primary btn-sm mt-3"
                  >
                    Select Local Folder…
                  </button>
                </div>
              ) : gitError ? (
                <div className="flex items-center gap-2 border border-[var(--error)]/40 bg-[var(--error)]/10 p-3 text-[12px] text-[var(--error)]">
                  <AlertCircle className="h-4 w-4 shrink-0" />
                  <span>{gitError}</span>
                </div>
              ) : gitStatus && !gitStatus.is_git_repo ? (
                <div className="border border-dashed border-[var(--border-subtle)] p-8 text-center">
                  <div className="text-[13px] font-semibold">Folder is not a Git repository</div>
                  <p className="mt-1 font-mono text-[11px] text-[var(--text-secondary)]">{localRepoPath}</p>
                  <div className="mt-3 flex justify-center gap-2">
                    <button
                      type="button"
                      disabled={Boolean(gitBusy)}
                      onClick={() => void runGitAction("Initialize Git", () => alphaIpc.gitWsInit(localRepoPath))}
                      className="btn-primary btn-sm"
                    >
                      Initialize Git Repository
                    </button>
                    <button
                      type="button"
                      onClick={() => {
                        setPublishPath(localRepoPath);
                        setSection("repositories");
                        setPublishOpen(true);
                      }}
                      className="btn-secondary btn-sm"
                    >
                      Publish to GitHub
                    </button>
                  </div>
                </div>
              ) : gitStatus ? (
                <>
                  {/* Branch & Remote Sync Bar */}
                  <div className="flex flex-wrap items-center justify-between gap-2 border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-2.5">
                    <div className="flex flex-wrap items-center gap-2 font-mono text-[11.5px]">
                      <button
                        type="button"
                        onClick={() => setBranchesOpen((v) => !v)}
                        className="inline-flex items-center gap-1.5 border border-[var(--border-strong)] bg-[var(--bg-canvas)] px-2 py-1 font-semibold text-[var(--text-primary)] hover:border-[var(--accent)] cursor-pointer"
                      >
                        <GitBranch className="h-3.5 w-3.5 text-[var(--accent)]" />
                        <span>{gitStatus.branch || "HEAD"}</span>
                      </button>
                      {gitStatus.upstream ? (
                        <span className="text-[var(--text-secondary)]">→ {gitStatus.upstream}</span>
                      ) : (
                        <span className="text-[var(--warning)]">No upstream</span>
                      )}
                      {(gitStatus.ahead > 0 || gitStatus.behind > 0) && (
                        <span className="inline-flex items-center gap-1.5 text-[11px]">
                          {gitStatus.ahead > 0 && (
                            <span className="inline-flex items-center text-[var(--accent)]">
                              <ArrowUp className="h-3 w-3" />
                              {gitStatus.ahead}
                            </span>
                          )}
                          {gitStatus.behind > 0 && (
                            <span className="inline-flex items-center text-[var(--warning)]">
                              <ArrowDown className="h-3 w-3" />
                              {gitStatus.behind}
                            </span>
                          )}
                        </span>
                      )}
                    </div>

                    <div className="flex flex-wrap items-center gap-1.5">
                      <button
                        type="button"
                        disabled={Boolean(gitBusy)}
                        onClick={() => void runGitAction("Fetch", () => alphaIpc.gitWsRemoteOp(localRepoPath, "fetch"))}
                        className="btn-secondary btn-sm"
                      >
                        Fetch
                      </button>
                      <button
                        type="button"
                        disabled={Boolean(gitBusy)}
                        onClick={() => void runGitAction("Pull", () => alphaIpc.gitWsRemoteOp(localRepoPath, "pull"))}
                        className="btn-secondary btn-sm"
                      >
                        Pull
                      </button>
                      <button
                        type="button"
                        disabled={Boolean(gitBusy)}
                        onClick={() =>
                          void runGitAction(
                            "Push",
                            () => alphaIpc.gitWsRemoteOp(localRepoPath, gitStatus.upstream ? "push" : "push_upstream")
                          )
                        }
                        className="btn-secondary btn-sm"
                      >
                        Push
                      </button>
                      <button
                        type="button"
                        disabled={Boolean(gitBusy)}
                        onClick={() => void runGitAction("Sync", () => alphaIpc.gitWsRemoteOp(localRepoPath, "sync"))}
                        className="btn-primary btn-sm"
                      >
                        {gitBusy === "Sync" ? "Syncing…" : "Sync"}
                      </button>
                    </div>
                  </div>

                  {/* Branch Manager Panel */}
                  {branchesOpen && (
                    <div className="space-y-3 border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                      <div className="flex flex-wrap items-center gap-2">
                        <input
                          value={newBranchName}
                          onChange={(e) => setNewBranchName(e.target.value)}
                          placeholder="New branch name…"
                          className="swiss-input h-8 flex-1 min-w-[180px] px-2.5 font-mono text-[11.5px]"
                        />
                        <button
                          type="button"
                          disabled={!newBranchName.trim() || Boolean(gitBusy)}
                          onClick={() =>
                            void runGitAction("Create Branch", async () => {
                              const res = await alphaIpc.gitWsCreateBranch(localRepoPath, newBranchName.trim(), true);
                              setNewBranchName("");
                              return res;
                            })
                          }
                          className="btn-primary btn-sm"
                        >
                          Create & Switch
                        </button>
                      </div>

                      <div className="divide-y divide-[var(--border-subtle)] border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
                        {branches.filter((b) => !b.is_remote).map((b) => (
                          <div key={b.name} className="flex flex-wrap items-center justify-between gap-2 px-3 py-2 text-[12px]">
                            {renameTarget?.old === b.name ? (
                              <div className="flex flex-1 items-center gap-2">
                                <input
                                  value={renameTarget.draft}
                                  onChange={(e) => setRenameTarget({ old: b.name, draft: e.target.value })}
                                  className="swiss-input h-7 flex-1 px-2 font-mono text-[11.5px]"
                                />
                                <button
                                  type="button"
                                  onClick={() =>
                                    void runGitAction("Rename Branch", async () => {
                                      await alphaIpc.gitWsRenameBranch(localRepoPath, b.name, renameTarget.draft.trim());
                                      setRenameTarget(null);
                                    })
                                  }
                                  className="btn-primary btn-sm"
                                >
                                  Save
                                </button>
                                <button type="button" onClick={() => setRenameTarget(null)} className="btn-tertiary btn-sm">
                                  Cancel
                                </button>
                              </div>
                            ) : (
                              <>
                                <div className="flex items-center gap-2 font-mono text-[11.5px]">
                                  {b.is_current && <Check className="h-3.5 w-3.5 text-[var(--accent)]" />}
                                  <span className={cn(b.is_current && "font-semibold text-[var(--accent)]")}>{b.name}</span>
                                  {b.upstream && <span className="text-[10px] text-[var(--text-secondary)]">({b.upstream})</span>}
                                </div>
                                <div className="flex items-center gap-1">
                                  {!b.is_current && (
                                    <>
                                      <button
                                        type="button"
                                        onClick={() => void runGitAction("Switch Branch", () => alphaIpc.gitWsSwitchBranch(localRepoPath, b.name))}
                                        className="btn-tertiary btn-sm text-[11px]"
                                      >
                                        Switch
                                      </button>
                                      <button
                                        type="button"
                                        onClick={() => void runGitAction("Merge Branch", () => alphaIpc.gitWsMergeBranch(localRepoPath, b.name))}
                                        className="btn-tertiary btn-sm text-[11px]"
                                      >
                                        Merge into current
                                      </button>
                                    </>
                                  )}
                                  <button
                                    type="button"
                                    onClick={() => setRenameTarget({ old: b.name, draft: b.name })}
                                    className="btn-tertiary btn-sm text-[11px]"
                                  >
                                    Rename
                                  </button>
                                  {!b.is_current && (
                                    <button
                                      type="button"
                                      onClick={() =>
                                        askConfirm({
                                          title: `Delete branch "${b.name}"?`,
                                          description: "Deletes this local branch (safe -d check prevents deleting unmerged commits unless already merged).",
                                          confirmLabel: "Delete",
                                          danger: true,
                                          onConfirm: async () => {
                                            await runGitAction("Delete Branch", () =>
                                              alphaIpc.gitWsDeleteBranch(localRepoPath, b.name, true)
                                            );
                                          },
                                        })
                                      }
                                      className="p-1 text-[var(--text-secondary)] hover:text-[var(--error)] cursor-pointer"
                                      aria-label={`Delete branch ${b.name}`}
                                    >
                                      <Trash2 className="h-3.5 w-3.5" />
                                    </button>
                                  )}
                                </div>
                              </>
                            )}
                          </div>
                        ))}
                      </div>

                      {/* Compare Diff */}
                      {branches.length >= 2 && (
                        <div className="space-y-2 border-t border-[var(--border-subtle)] pt-2">
                          <div className="flex flex-wrap items-center gap-2 text-[11.5px]">
                            <span className="font-mono text-[10.5px] uppercase text-[var(--text-secondary)]">Compare</span>
                            <select value={compareBase} onChange={(e) => setCompareBase(e.target.value)} className="swiss-input h-7 px-2 font-mono text-[11px]">
                              {branches.map((b) => (
                                <option key={`base-${b.name}`} value={b.name}>{b.name}</option>
                              ))}
                            </select>
                            <span>…</span>
                            <select value={compareHead} onChange={(e) => setCompareHead(e.target.value)} className="swiss-input h-7 px-2 font-mono text-[11px]">
                              {branches.map((b) => (
                                <option key={`head-${b.name}`} value={b.name}>{b.name}</option>
                              ))}
                            </select>
                            <button
                              type="button"
                              onClick={async () => {
                                const d = await alphaIpc.gitWsBranchDiff(localRepoPath, compareBase, compareHead).catch((e) => String(e));
                                setBranchDiffText(d);
                              }}
                              className="btn-secondary btn-sm"
                            >
                              Show Diff
                            </button>
                          </div>
                          {branchDiffText !== null && <DiffView diff={branchDiffText} />}
                        </div>
                      )}
                    </div>
                  )}

                  {/* Split File Lists + Diff */}
                  <div className="grid grid-cols-1 gap-4 lg:grid-cols-[320px_minmax(0,1fr)]">
                    <div className="space-y-3">
                      {/* Commit Box */}
                      <div className="space-y-2 border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
                        <textarea
                          value={commitMessage}
                          onChange={(e) => setCommitMessage(e.target.value)}
                          placeholder="Commit message…"
                          rows={2}
                          className="swiss-input w-full resize-none px-2.5 py-2 text-[12px]"
                        />
                        <div className="flex gap-1.5">
                          <button
                            type="button"
                            disabled={!commitMessage.trim() || stagedFiles.length === 0 || Boolean(gitBusy)}
                            onClick={() => void handleCommit(false)}
                            className="btn-secondary btn-sm flex-1"
                          >
                            Commit ({stagedFiles.length})
                          </button>
                          <button
                            type="button"
                            disabled={!commitMessage.trim() || stagedFiles.length === 0 || Boolean(gitBusy)}
                            onClick={() => void handleCommit(true)}
                            className="btn-primary btn-sm flex-1"
                          >
                            Commit & Push
                          </button>
                        </div>
                      </div>

                      {/* Staged */}
                      <div className="border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
                        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-3 py-1.5">
                          <span className="font-mono text-[10px] font-semibold uppercase tracking-[0.06em] text-[var(--text-secondary)]">
                            Staged ({stagedFiles.length})
                          </span>
                          {stagedFiles.length > 0 && (
                            <button
                              type="button"
                              onClick={() =>
                                void runGitAction("Unstage All", () =>
                                  alphaIpc.gitWsStage(localRepoPath, stagedFiles.map((f) => f.path), true)
                                )
                              }
                              className="font-mono text-[10px] text-[var(--accent)] hover:underline cursor-pointer"
                            >
                              Unstage all
                            </button>
                          )}
                        </div>
                        <div className="divide-y divide-[var(--border-subtle)]">
                          {stagedFiles.length === 0 ? (
                            <div className="px-3 py-3 text-[11.5px] text-[var(--text-secondary)]">Nothing staged.</div>
                          ) : (
                            stagedFiles.map((f) => {
                              const badge = fileStatusBadge(f.kind);
                              return (
                                <div key={`st-${f.path}`} className="flex items-center justify-between gap-1.5 px-3 py-1.5 text-[11.5px]">
                                  <button
                                    type="button"
                                    onClick={() => setSelectedDiffFile({ path: f.path, staged: true })}
                                    className="min-w-0 flex-1 truncate text-left font-mono hover:text-[var(--accent)] cursor-pointer"
                                  >
                                    <span className={cn("mr-1.5 font-semibold", badge.cls)}>{badge.short}</span>
                                    {f.path}
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() => void runGitAction("Unstage", () => alphaIpc.gitWsStage(localRepoPath, [f.path], true))}
                                    className="shrink-0 font-mono text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                                  >
                                    −
                                  </button>
                                </div>
                              );
                            })
                          )}
                        </div>
                      </div>

                      {/* Unstaged */}
                      <div className="border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
                        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-3 py-1.5">
                          <span className="font-mono text-[10px] font-semibold uppercase tracking-[0.06em] text-[var(--text-secondary)]">
                            Changes ({unstagedFiles.length})
                          </span>
                          {unstagedFiles.length > 0 && (
                            <button
                              type="button"
                              onClick={() =>
                                void runGitAction("Stage All", () =>
                                  alphaIpc.gitWsStage(localRepoPath, unstagedFiles.map((f) => f.path), false)
                                )
                              }
                              className="font-mono text-[10px] text-[var(--accent)] hover:underline cursor-pointer"
                            >
                              Stage all
                            </button>
                          )}
                        </div>
                        <div className="divide-y divide-[var(--border-subtle)]">
                          {unstagedFiles.length === 0 ? (
                            <div className="px-3 py-3 text-[11.5px] text-[var(--text-secondary)]">Working tree clean.</div>
                          ) : (
                            unstagedFiles.map((f) => {
                              const badge = fileStatusBadge(f.kind);
                              return (
                                <div key={`un-${f.path}`} className="flex items-center justify-between gap-1.5 px-3 py-1.5 text-[11.5px]">
                                  <button
                                    type="button"
                                    onClick={() => setSelectedDiffFile({ path: f.path, staged: false })}
                                    className="min-w-0 flex-1 truncate text-left font-mono hover:text-[var(--accent)] cursor-pointer"
                                  >
                                    <span className={cn("mr-1.5 font-semibold", badge.cls)}>{badge.short}</span>
                                    {f.path}
                                  </button>
                                  <button
                                    type="button"
                                    title="Discard file changes"
                                    onClick={() => handleDiscardFile(f)}
                                    className="shrink-0 p-0.5 text-[var(--text-secondary)] hover:text-[var(--error)] cursor-pointer"
                                  >
                                    <RotateCcw className="h-3 w-3" />
                                  </button>
                                  <button
                                    type="button"
                                    title="Stage file"
                                    onClick={() => void runGitAction("Stage", () => alphaIpc.gitWsStage(localRepoPath, [f.path], false))}
                                    className="shrink-0 font-mono text-[11px] font-semibold text-[var(--accent)] hover:underline cursor-pointer"
                                  >
                                    +
                                  </button>
                                </div>
                              );
                            })
                          )}
                        </div>
                      </div>
                    </div>

                    <div className="space-y-2">
                      <div className="flex items-center justify-between">
                        <span className="font-mono text-[11px] font-semibold text-[var(--text-primary)]">
                          {selectedDiffFile
                            ? `${selectedDiffFile.path} (${selectedDiffFile.staged ? "staged" : "unstaged"})`
                            : "All unstaged changes"}
                        </span>
                        {selectedDiffFile && (
                          <button
                            type="button"
                            onClick={() => setSelectedDiffFile(null)}
                            className="font-mono text-[10.5px] text-[var(--accent)] hover:underline cursor-pointer"
                          >
                            Show all
                          </button>
                        )}
                      </div>
                      <DiffView diff={diffText} />
                    </div>
                  </div>
                </>
              ) : null}
            </div>
          )}

          {/* COMMITS */}
          {section === "commits" && (
            <div className="space-y-3">
              <div className="flex gap-1 border-b border-[var(--border-subtle)] pb-2">
                {(["local", "remote"] as const).map((src) => (
                  <button
                    key={src}
                    type="button"
                    onClick={() => setCommitsSource(src)}
                    className={cn(
                      "px-3 py-1 font-mono text-[11px] uppercase cursor-pointer",
                      commitsSource === src
                        ? "bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                        : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                    )}
                  >
                    {src === "local" ? "Local History" : "GitHub Remote"}
                  </button>
                ))}
              </div>
              {commitsSource === "local" ? (
                <div className="divide-y divide-[var(--border-subtle)] border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
                  {localCommits.length === 0 ? (
                    <div className="px-4 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                      No local commits found.
                    </div>
                  ) : (
                    localCommits.map((c) => (
                      <div key={c.sha} className="flex items-start justify-between gap-3 px-4 py-2.5">
                        <div className="min-w-0">
                          <div className="truncate text-[12.5px] font-medium text-[var(--text-primary)]">{c.message}</div>
                          <div className="mt-0.5 font-mono text-[10.5px] text-[var(--text-secondary)]">
                            {c.author} · {c.date}
                          </div>
                        </div>
                        <span className="shrink-0 font-mono text-[11px] text-[var(--accent)]">{c.sha.slice(0, 8)}</span>
                      </div>
                    ))
                  )}
                </div>
              ) : (
                <div className="divide-y divide-[var(--border-subtle)] border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
                  {remoteCommits.length === 0 ? (
                    <div className="px-4 py-8 text-center text-[12px] text-[var(--text-secondary)]">
                      Select a GitHub repository to view remote commits.
                    </div>
                  ) : (
                    remoteCommits.map((c, i) => (
                      <div key={String(c.sha ?? i)} className="flex items-start justify-between gap-3 px-4 py-2.5">
                        <div className="min-w-0">
                          <div className="truncate text-[12.5px] font-medium text-[var(--text-primary)]">
                            {String(c.message ?? "").split("\n")[0]}
                          </div>
                          <div className="mt-0.5 font-mono text-[10.5px] text-[var(--text-secondary)]">
                            {String(c.author ?? "")} · {String(c.date ?? "")}
                          </div>
                        </div>
                        <span className="shrink-0 font-mono text-[11px] text-[var(--accent)]">
                          {String(c.sha ?? "").slice(0, 8)}
                        </span>
                      </div>
                    ))
                  )}
                </div>
              )}
            </div>
          )}

          {/* PULL REQUESTS */}
          {section === "prs" && (
            <div className="space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex gap-1">
                  {(["open", "closed", "all"] as const).map((st) => (
                    <button
                      key={st}
                      type="button"
                      onClick={() => setPrStateFilter(st)}
                      className={cn(
                        "px-2.5 py-1 font-mono text-[11px] uppercase cursor-pointer",
                        prStateFilter === st
                          ? "bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                          : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                      )}
                    >
                      {st}
                    </button>
                  ))}
                </div>
                <button type="button" onClick={() => setCreatePrOpen(true)} className="btn-primary btn-sm gap-1">
                  <Plus className="h-3.5 w-3.5" /> Create PR
                </button>
              </div>

              {createPrOpen && (
                <div className="space-y-2.5 border border-[var(--accent)]/40 bg-[var(--bg-surface)] p-4">
                  <div className="flex items-center justify-between">
                    <span className="text-[13px] font-semibold">Create Pull Request (from local repo)</span>
                    <button type="button" onClick={() => setCreatePrOpen(false)} className="cursor-pointer"><X className="h-4 w-4" /></button>
                  </div>
                  <input value={prTitle} onChange={(e) => setPrTitle(e.target.value)} placeholder="PR title" className="swiss-input h-8.5 w-full px-2.5 text-[12.5px]" />
                  <input value={prBase} onChange={(e) => setPrBase(e.target.value)} placeholder="Base branch (e.g. main)" className="swiss-input h-8.5 w-full px-2.5 font-mono text-[12px]" />
                  <textarea value={prBody} onChange={(e) => setPrBody(e.target.value)} placeholder="Describe your changes…" rows={3} className="swiss-input w-full px-2.5 py-2 text-[12px]" />
                  <label className="flex items-center gap-2 text-[12px] cursor-pointer">
                    <input type="checkbox" checked={prConfirmed} onChange={(e) => setPrConfirmed(e.target.checked)} />
                    Confirm opening this pull request on GitHub
                  </label>
                  <div className="flex justify-end gap-2">
                    <button type="button" onClick={() => setCreatePrOpen(false)} className="btn-secondary btn-sm">Cancel</button>
                    <button type="button" disabled={!prConfirmed || !prTitle.trim() || !localRepoPath.trim()} onClick={() => void handleCreatePr()} className="btn-primary btn-sm">
                      Open PR
                    </button>
                  </div>
                </div>
              )}

              {prLoading ? (
                <div className="flex items-center gap-2 py-6 text-[12px] text-[var(--text-secondary)]">
                  <Loader2 className="h-4 w-4 animate-spin text-[var(--accent)]" /> Loading pull requests…
                </div>
              ) : prs.length === 0 ? (
                <div className="border border-dashed border-[var(--border-subtle)] p-8 text-center text-[12px] text-[var(--text-secondary)]">
                  No {prStateFilter} pull requests found.
                </div>
              ) : (
                <div className="grid grid-cols-1 gap-3 lg:grid-cols-[minmax(0,1fr)_360px]">
                  <div className="divide-y divide-[var(--border-subtle)] border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
                    {prs.map((pr, idx) => (
                      <button
                        key={String(pr.number ?? idx)}
                        type="button"
                        onClick={() => void handleSelectPr(pr)}
                        className={cn(
                          "flex w-full items-start justify-between gap-3 px-4 py-3 text-left hover:bg-[var(--bg-hover)] cursor-pointer",
                          selectedPr?.number === pr.number && "bg-[var(--accent-soft)]"
                        )}
                      >
                        <div className="min-w-0">
                          <div className="truncate text-[13px] font-medium">
                            #{String(pr.number)} {String(pr.title ?? "")}
                          </div>
                          <div className="mt-0.5 font-mono text-[10.5px] text-[var(--text-secondary)]">
                            {String(pr.headRefName ?? pr.head ?? "")} → {String(pr.baseRefName ?? pr.base ?? "")} · {String(pr.state ?? "")}
                          </div>
                        </div>
                      </button>
                    ))}
                  </div>
                  {selectedPr && (
                    <div className="space-y-3 border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                      <div className="text-[13px] font-semibold">
                        #{String(selectedPr.number)} {String(selectedPr.title ?? "")}
                      </div>
                      <div className="flex flex-wrap gap-1.5">
                        {String(selectedPr.state ?? "").toUpperCase() === "OPEN" && (
                          <button
                            type="button"
                            onClick={() => handleMergePr(selectedPr, "squash")}
                            className="btn-primary btn-sm gap-1"
                          >
                            <GitMerge className="h-3 w-3" /> Squash & Merge
                          </button>
                        )}
                        {Boolean(selectedPr.url) && (
                          <a href={String(selectedPr.url)} target="_blank" rel="noreferrer" className="btn-secondary btn-sm gap-1">
                            <ExternalLink className="h-3 w-3" /> Open on GitHub
                          </a>
                        )}
                      </div>
                      <div>
                        <div className="mb-1.5 font-mono text-[10px] font-semibold uppercase text-[var(--text-secondary)]">
                          Changed Files ({prFiles.length})
                        </div>
                        <div className="max-h-60 divide-y divide-[var(--border-subtle)] overflow-y-auto border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
                          {prFiles.length === 0 ? (
                            <div className="px-3 py-2 text-[11.5px] text-[var(--text-secondary)]">No file list loaded.</div>
                          ) : (
                            prFiles.map((f, i) => (
                              <div key={i} className="flex items-center justify-between gap-2 px-2.5 py-1.5 font-mono text-[11px]">
                                <span className="truncate">{String(f.path ?? f.filename ?? "")}</span>
                                <span className="shrink-0">
                                  <span className="text-[var(--success)]">+{String(f.additions ?? 0)}</span>{" "}
                                  <span className="text-[var(--error)]">-{String(f.deletions ?? 0)}</span>
                                </span>
                              </div>
                            ))
                          )}
                        </div>
                      </div>
                    </div>
                  )}
                </div>
              )}
            </div>
          )}

          {/* ISSUES */}
          {section === "issues" && (
            <div className="space-y-4">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex gap-1">
                  {(["open", "closed", "all"] as const).map((st) => (
                    <button
                      key={st}
                      type="button"
                      onClick={() => setIssueStateFilter(st)}
                      className={cn(
                        "px-2.5 py-1 font-mono text-[11px] uppercase cursor-pointer",
                        issueStateFilter === st
                          ? "bg-[var(--accent-soft)] font-semibold text-[var(--accent)]"
                          : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)]"
                      )}
                    >
                      {st}
                    </button>
                  ))}
                </div>
                <button type="button" onClick={() => setCreateIssueOpen(true)} className="btn-primary btn-sm gap-1">
                  <Plus className="h-3.5 w-3.5" /> New Issue
                </button>
              </div>

              {createIssueOpen && (
                <div className="space-y-2.5 border border-[var(--accent)]/40 bg-[var(--bg-surface)] p-4">
                  <div className="flex items-center justify-between">
                    <span className="text-[13px] font-semibold">Create Issue</span>
                    <button type="button" onClick={() => setCreateIssueOpen(false)} className="cursor-pointer"><X className="h-4 w-4" /></button>
                  </div>
                  <input value={issueTitle} onChange={(e) => setIssueTitle(e.target.value)} placeholder="Issue title" className="swiss-input h-8.5 w-full px-2.5 text-[12.5px]" />
                  <textarea value={issueBody} onChange={(e) => setIssueBody(e.target.value)} placeholder="Description…" rows={3} className="swiss-input w-full px-2.5 py-2 text-[12px]" />
                  <input value={issueLabels} onChange={(e) => setIssueLabels(e.target.value)} placeholder="Labels (comma-separated)" className="swiss-input h-8.5 w-full px-2.5 text-[12px]" />
                  <div className="flex justify-end gap-2">
                    <button type="button" onClick={() => setCreateIssueOpen(false)} className="btn-secondary btn-sm">Cancel</button>
                    <button type="button" disabled={!issueTitle.trim() || !selectedRepo} onClick={() => void handleCreateIssue()} className="btn-primary btn-sm">
                      Create Issue
                    </button>
                  </div>
                </div>
              )}

              {editingIssue && (
                <div className="space-y-2.5 border border-[var(--accent)]/40 bg-[var(--bg-surface)] p-4">
                  <div className="flex items-center justify-between">
                    <span className="text-[13px] font-semibold">Edit Issue #{editingIssue.number}</span>
                    <button type="button" onClick={() => setEditingIssue(null)} className="cursor-pointer"><X className="h-4 w-4" /></button>
                  </div>
                  <input value={editingIssue.title} onChange={(e) => setEditingIssue({ ...editingIssue, title: e.target.value })} className="swiss-input h-8.5 w-full px-2.5 text-[12.5px]" />
                  <textarea value={editingIssue.body} onChange={(e) => setEditingIssue({ ...editingIssue, body: e.target.value })} rows={3} className="swiss-input w-full px-2.5 py-2 text-[12px]" />
                  <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                    <input value={editingIssue.addLabels} onChange={(e) => setEditingIssue({ ...editingIssue, addLabels: e.target.value })} placeholder="Add labels (comma-separated)" className="swiss-input h-8.5 px-2.5 text-[12px]" />
                    <input value={editingIssue.assignees} onChange={(e) => setEditingIssue({ ...editingIssue, assignees: e.target.value })} placeholder="Add assignees (comma-separated)" className="swiss-input h-8.5 px-2.5 text-[12px]" />
                  </div>
                  <div className="flex justify-end gap-2">
                    <button type="button" onClick={() => setEditingIssue(null)} className="btn-secondary btn-sm">Cancel</button>
                    <button type="button" onClick={() => void handleSaveIssueEdit()} className="btn-primary btn-sm">Save Changes</button>
                  </div>
                </div>
              )}

              {issueLoading ? (
                <div className="flex items-center gap-2 py-6 text-[12px] text-[var(--text-secondary)]">
                  <Loader2 className="h-4 w-4 animate-spin text-[var(--accent)]" /> Loading issues…
                </div>
              ) : issues.length === 0 ? (
                <div className="border border-dashed border-[var(--border-subtle)] p-8 text-center text-[12px] text-[var(--text-secondary)]">
                  No {issueStateFilter} issues found.
                </div>
              ) : (
                <div className="divide-y divide-[var(--border-subtle)] border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
                  {issues.map((iss, idx) => {
                    const closed = String(iss.state ?? "").toUpperCase() === "CLOSED";
                    const num = Number(iss.number);
                    return (
                      <div key={String(iss.number ?? idx)} className="flex flex-wrap items-center justify-between gap-3 px-4 py-3">
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-2">
                            <span className={cn("font-mono text-[10px] uppercase", closed ? "text-[var(--text-secondary)]" : "text-[var(--success)]")}>
                              {closed ? "Closed" : "Open"}
                            </span>
                            <span className="truncate text-[13px] font-medium">
                              #{num} {String(iss.title ?? "")}
                            </span>
                          </div>
                          {Array.isArray(iss.labels) && iss.labels.length > 0 && (
                            <div className="mt-1 flex flex-wrap gap-1">
                              {iss.labels.map((lb, li) => (
                                <span key={li} className="border border-[var(--border-subtle)] px-1.5 py-0.5 font-mono text-[9.5px] text-[var(--text-secondary)]">
                                  {typeof lb === "string" ? lb : String((lb as Record<string, unknown>)?.name ?? "")}
                                </span>
                              ))}
                            </div>
                          )}
                        </div>
                        <div className="flex shrink-0 items-center gap-1.5">
                          <button
                            type="button"
                            onClick={() =>
                              setEditingIssue({
                                number: num,
                                title: String(iss.title ?? ""),
                                body: String(iss.body ?? ""),
                                addLabels: "",
                                assignees: "",
                              })
                            }
                            className="btn-secondary btn-sm"
                          >
                            Edit
                          </button>
                          <button type="button" onClick={() => void handleToggleIssueState(iss)} className="btn-secondary btn-sm">
                            {closed ? "Reopen" : "Close"}
                          </button>
                          {Boolean(iss.url) && (
                            <a href={String(iss.url)} target="_blank" rel="noreferrer" className="btn-tertiary btn-sm">
                              <ExternalLink className="h-3 w-3" />
                            </a>
                          )}
                        </div>
                      </div>
                    );
                  })}
                </div>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
