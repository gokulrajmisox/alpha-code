import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import {
  Database,
  FolderSearch,
  GitBranch,
  HardDrive,
  Lock,
  RefreshCw,
  Search,
  Shield,
  Square,
  Trash2,
} from "lucide-react";
import { AnimatedContent } from "../components/alpha-motion";
import { Button, EmptyState, Input, PageHeader, StatusBadge } from "../components/ui";
import { useAppStore } from "../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import type {
  MemoryCategory,
  MemoryCollection,
  MemoryExclusionRule,
  MemoryGraphSnapshot,
  MemoryPrivacySettings,
  MemoryProjectIndex,
  MemorySearchMode,
  MemorySearchResponse,
  MemoryStorageStats,
} from "../lib/types";
import { cn } from "../lib/utils";

type MemoryTab = "overview" | "search" | "graph" | "privacy";

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export default function MemoryPage() {
  const { projects, pushToast, askConfirm } = useAppStore();
  const [tab, setTab] = useState<MemoryTab>("overview");
  const [stats, setStats] = useState<MemoryStorageStats | null>(null);
  const [indexedProjects, setIndexedProjects] = useState<MemoryProjectIndex[]>([]);
  const [collections, setCollections] = useState<MemoryCollection[]>([]);
  const [exclusions, setExclusions] = useState<MemoryExclusionRule[]>([]);
  const [privacy, setPrivacy] = useState<MemoryPrivacySettings | null>(null);
  const [selectedProjectId, setSelectedProjectId] = useState<string>("");
  const [loading, setLoading] = useState(true);
  const [indexing, setIndexing] = useState(false);
  const [progressText, setProgressText] = useState<string | null>(null);

  // Ingestion form
  const [ingestPath, setIngestPath] = useState("");
  const [embProvider, setEmbProvider] = useState("lexical_only");
  const [embModel, setEmbModel] = useState("");
  const [embEndpoint, setEmbEndpoint] = useState("");

  // Search playground
  const [query, setQuery] = useState("");
  const [mode, setMode] = useState<MemorySearchMode>("hybrid");
  const [categoryFilter, setCategoryFilter] = useState<string>("");
  const [pathFilter, setPathFilter] = useState("");
  const [symbolFilter, setSymbolFilter] = useState("");
  const [searching, setSearching] = useState(false);
  const [searchResult, setSearchResult] = useState<MemorySearchResponse | null>(null);

  // Knowledge graph
  const [graph, setGraph] = useState<MemoryGraphSnapshot | null>(null);
  const [graphSearch, setGraphSearch] = useState("");

  // Exclusion form & backup path
  const [newPattern, setNewPattern] = useState("");
  const [newReason, setNewReason] = useState("");
  const [backupDest, setBackupDest] = useState("");

  const refresh = useCallback(async () => {
    setLoading(true);
    try {
      const [st, projs, cols, excls, priv] = await Promise.all([
        alphaIpc.memoryGetStats(),
        alphaIpc.memoryListProjects(),
        alphaIpc.memoryListCollections(),
        alphaIpc.memoryListExclusions(),
        alphaIpc.memoryGetPrivacy(),
      ]);
      setStats(st);
      setIndexedProjects(projs);
      setCollections(cols);
      setExclusions(excls);
      setPrivacy(priv);
      if (!selectedProjectId && projs.length > 0) {
        setSelectedProjectId(projs[0].id);
      }
      if (!ingestPath && projects.length > 0) {
        setIngestPath(projects[0].path);
      }
    } catch (err) {
      pushToast({ title: "Failed to load ALPHA MEMORY", description: String(err), tone: "error" });
    } finally {
      setLoading(false);
    }
  }, [ingestPath, projects, pushToast, selectedProjectId]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let unlisten: (() => void) | undefined;
    void listen<{ processed_files: number; total_files: number; chunks_written: number; current_file: string }>(
      "alpha://memory-progress",
      (ev) => {
        const p = ev.payload;
        setProgressText(
          `${p.processed_files}/${p.total_files} files · ${p.chunks_written} chunks · ${p.current_file}`
        );
      }
    ).then((fn) => {
      unlisten = fn;
    });
    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  const handleIngest = async (forceReindex = false) => {
    if (!ingestPath.trim()) return;
    setIndexing(true);
    setProgressText("Starting incremental scan…");
    try {
      const rep = await alphaIpc.memoryIngestProject(
        ingestPath.trim(),
        undefined,
        forceReindex,
        embProvider,
        embModel.trim() || undefined,
        embEndpoint.trim() || undefined
      );
      pushToast({
        title: rep.status === "cancelled" ? "Indexing cancelled" : "Repository indexed",
        description: `${rep.files_indexed} updated, ${rep.files_unchanged} unchanged, ${rep.chunks_written} chunks, ${rep.vectors_written} vectors`,
        tone: rep.status === "cancelled" ? "warning" : "success",
      });
      await refresh();
    } catch (err) {
      pushToast({ title: "Indexing failed", description: String(err), tone: "error" });
    } finally {
      setIndexing(false);
      setProgressText(null);
    }
  };

  const handleSearch = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!query.trim()) return;
    setSearching(true);
    try {
      const res = await alphaIpc.memorySearch(
        {
          query: query.trim(),
          mode,
          project_id: selectedProjectId || null,
          categories: categoryFilter ? [categoryFilter as MemoryCategory] : [],
          scopes: [],
          path_prefix: pathFilter.trim() || null,
          symbol_filter: symbolFilter.trim() || null,
          limit: 20,
        },
        embProvider,
        embModel.trim() || undefined,
        embEndpoint.trim() || undefined
      );
      setSearchResult(res);
    } catch (err) {
      pushToast({ title: "Search failed", description: String(err), tone: "error" });
    } finally {
      setSearching(false);
    }
  };

  const handleLoadGraph = async () => {
    if (!selectedProjectId) return;
    try {
      const snap = await alphaIpc.memoryQueryGraph(selectedProjectId, graphSearch.trim() || undefined);
      setGraph(snap);
    } catch (err) {
      pushToast({ title: "Knowledge graph query failed", description: String(err), tone: "error" });
    }
  };

  const handleSavePrivacy = async (patch: Partial<MemoryPrivacySettings>) => {
    if (!privacy) return;
    try {
      const updated = await alphaIpc.memoryUpdatePrivacy({ ...privacy, ...patch });
      setPrivacy(updated);
      pushToast({ title: "Memory privacy settings saved", tone: "success" });
    } catch (err) {
      pushToast({ title: "Could not save privacy settings", description: String(err), tone: "error" });
    }
  };

  const handleAddExclusion = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!newPattern.trim()) return;
    try {
      await alphaIpc.memoryAddExclusion(newPattern.trim(), newReason.trim() || "Custom exclusion");
      setNewPattern("");
      setNewReason("");
      await refresh();
      pushToast({ title: "Exclusion rule added", tone: "success" });
    } catch (err) {
      pushToast({ title: "Failed to add exclusion", description: String(err), tone: "error" });
    }
  };

  const handleBackup = async () => {
    if (!backupDest.trim()) return;
    try {
      const rep = await alphaIpc.memoryCreateBackup(backupDest.trim());
      pushToast({
        title: "Database backup verified",
        description: `Saved to ${String(rep.backup_path)} (${formatBytes(Number(rep.bytes ?? 0))})`,
        tone: "success",
      });
    } catch (err) {
      pushToast({ title: "Backup failed", description: String(err), tone: "error" });
    }
  };

  return (
    <div className="mx-auto max-w-[1140px] px-6 py-9 md:px-10">
      <PageHeader
        eyebrow="ALPHA MEMORY"
        title="Memory"
        description="Local-first SQLite FTS5 + exact vector intelligence, project knowledge graph, and grounded retrieval."
        actions={
          <div className="flex items-center gap-2">
            {stats ? (
              <StatusBadge tone={stats.integrity_ok ? "success" : "error"}>
                {stats.integrity_ok ? `v${stats.schema_version} · FTS5` : "integrity check failed"}
              </StatusBadge>
            ) : (
              <StatusBadge tone="neutral">{isTauriRuntime() ? "Initializing" : "Offline preview"}</StatusBadge>
            )}
            <Button variant="secondary" size="sm" onClick={() => void refresh()} disabled={loading}>
              <RefreshCw className={cn("h-3 w-3", loading && "animate-spin")} aria-hidden="true" />
              Refresh
            </Button>
          </div>
        }
      />

      {/* Tabs */}
      <div className="mb-6 flex flex-wrap gap-1 border-b border-[var(--border-subtle)] pb-2" role="tablist" aria-label="Memory workspace sections">
        {(
          [
            { id: "overview", label: "Collections & Index", icon: Database },
            { id: "search", label: "Search Playground", icon: Search },
            { id: "graph", label: "Knowledge Graph", icon: GitBranch },
            { id: "privacy", label: "Privacy & Backup", icon: Shield },
          ] as const
        ).map((t) => {
          const Icon = t.icon;
          const active = tab === t.id;
          return (
            <button
              key={t.id}
              type="button"
              role="tab"
              aria-selected={active}
              onClick={() => setTab(t.id)}
              className={cn(
                "inline-flex h-8 items-center gap-1.5 rounded-[var(--radius-sm)] px-3 text-[12.5px] transition-colors cursor-pointer",
                active
                  ? "bg-[var(--bg-elevated)] font-medium text-[var(--text-primary)]"
                  : "text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)]"
              )}
            >
              <Icon className="h-3.5 w-3.5" aria-hidden="true" />
              {t.label}
            </button>
          );
        })}
      </div>

      {!isTauriRuntime() && (
        <div className="mb-6 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] px-4 py-3 text-[12.5px] text-[var(--text-secondary)]">
          Browser preview cannot access the local SQLite database (`alpha-memory.db`). Launch inside the Tauri desktop app to index repositories, search real chunks, and inspect backups.
        </div>
      )}

      {tab === "overview" && (
        <AnimatedContent className="space-y-6">
          {/* Storage summary strip */}
          <div className="grid grid-cols-2 gap-4 sm:grid-cols-4">
            <div className="rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
              <p className="type-eyebrow">Active chunks</p>
              <p className="mt-1 font-mono text-[20px] font-medium text-[var(--text-primary)]">
                {stats?.active_items ?? 0}
              </p>
            </div>
            <div className="rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
              <p className="type-eyebrow">Stored vectors</p>
              <p className="mt-1 font-mono text-[20px] font-medium text-[var(--text-primary)]">
                {stats?.total_vectors ?? 0}
              </p>
            </div>
            <div className="rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
              <p className="type-eyebrow">Graph nodes / edges</p>
              <p className="mt-1 font-mono text-[20px] font-medium text-[var(--text-primary)]">
                {stats ? `${stats.total_graph_nodes} / ${stats.total_graph_edges}` : "0 / 0"}
              </p>
            </div>
            <div className="rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
              <p className="type-eyebrow">Storage usage</p>
              <p className="mt-1 font-mono text-[20px] font-medium text-[var(--text-primary)]">
                {stats ? formatBytes(stats.db_size_bytes + stats.wal_size_bytes) : "0 B"}
              </p>
            </div>
          </div>

          {/* Index repository bar */}
          <div className="rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-5 space-y-3">
            <h2 className="text-[13px] font-medium text-[var(--text-primary)]">Ingest repository</h2>
            <div className="grid grid-cols-1 gap-3 md:grid-cols-2">
              <Input
                value={ingestPath}
                onChange={(e) => setIngestPath(e.target.value)}
                placeholder="Absolute local repository path…"
                disabled={!isTauriRuntime() || indexing}
              />
              <div className="flex gap-2">
                <select
                  aria-label="Embedding provider"
                  value={embProvider}
                  onChange={(e) => setEmbProvider(e.target.value)}
                  className="h-9 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-app)] px-2.5 text-[12.5px] text-[var(--text-primary)]"
                >
                  <option value="lexical_only">Lexical only (FTS5 offline)</option>
                  <option value="ollama">Ollama (local)</option>
                  <option value="lm_studio">LM Studio (local)</option>
                  <option value="openai">OpenAI embeddings</option>
                </select>
                <Input
                  value={embModel}
                  onChange={(e) => setEmbModel(e.target.value)}
                  placeholder={embProvider === "lexical_only" ? "No model needed" : "Embedding model id…"}
                  disabled={embProvider === "lexical_only" || indexing}
                />
              </div>
            </div>
            {embProvider !== "lexical_only" && (
              <Input
                value={embEndpoint}
                onChange={(e) => setEmbEndpoint(e.target.value)}
                placeholder="Optional custom endpoint URL (leave blank for provider default)"
                disabled={indexing}
              />
            )}
            <div className="flex flex-wrap items-center justify-between gap-2">
              <p className="font-mono text-[11px] text-[var(--text-tertiary)]">
                {progressText ?? "Respects .gitignore, excludes .env / keys / binaries, and redacts secret patterns before storage."}
              </p>
              <div className="flex gap-2">
                {indexing ? (
                  <Button variant="danger" size="sm" onClick={() => void alphaIpc.memoryCancelIngest()}>
                    <Square className="h-3 w-3" aria-hidden="true" />
                    Cancel
                  </Button>
                ) : (
                  <>
                    <Button variant="secondary" size="sm" disabled={!isTauriRuntime() || !ingestPath.trim()} onClick={() => void handleIngest(true)}>
                      Full reindex
                    </Button>
                    <Button variant="primary" size="sm" disabled={!isTauriRuntime() || !ingestPath.trim()} onClick={() => void handleIngest(false)}>
                      <FolderSearch className="h-3 w-3" aria-hidden="true" />
                      Incremental index
                    </Button>
                  </>
                )}
              </div>
            </div>
          </div>

          {/* Indexed projects */}
          <div>
            <h2 className="type-eyebrow mb-3">Indexed projects</h2>
            {indexedProjects.length === 0 ? (
              <EmptyState
                icon={<Database className="h-4 w-4" aria-hidden="true" />}
                title="No repositories indexed yet"
                description="Enter a local repository path above to discover languages, build semantic chunks, extract the knowledge graph, and store searchable memory locally."
              />
            ) : (
              <div className="divide-y divide-[var(--border-subtle)] rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)]">
                {indexedProjects.map((p) => (
                  <div key={p.id} className="flex flex-wrap items-center justify-between gap-4 px-4 py-3.5">
                    <div className="min-w-0">
                      <p className="truncate text-[13px] font-medium text-[var(--text-primary)]">{p.name}</p>
                      <p className="truncate font-mono text-[11px] text-[var(--text-tertiary)]">
                        {p.root_path} {p.repo_revision ? `@ ${p.repo_revision}` : ""}
                      </p>
                      <p className="mt-1 text-[11.5px] text-[var(--text-secondary)]">
                        {p.indexed_files} files · {p.chunk_count} chunks · {p.vector_count} vectors · {p.graph_node_count} nodes · {p.languages.join(", ") || "unknown"}
                      </p>
                    </div>
                    <div className="flex items-center gap-2">
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={() => {
                          setSelectedProjectId(p.id);
                          setIngestPath(p.root_path);
                          setTab("search");
                        }}
                      >
                        Search
                      </Button>
                      <Button
                        variant="danger"
                        size="sm"
                        onClick={() =>
                          askConfirm({
                            title: `Delete indexed memory for ${p.name}?`,
                            description: "This removes stored chunks, vectors, and graph entries from alpha-memory.db. Your repository files on disk are untouched.",
                            confirmLabel: "Delete memory",
                            danger: true,
                            onConfirm: async () => {
                              await alphaIpc.memoryDeleteProject(p.id);
                              await refresh();
                              pushToast({ title: `Deleted memory for ${p.name}`, tone: "info" });
                            },
                          })
                        }
                      >
                        <Trash2 className="h-3 w-3" aria-hidden="true" />
                      </Button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </div>

          {/* Collections table */}
          {collections.length > 0 && (
            <div>
              <h2 className="type-eyebrow mb-3">Collections & embedding spaces</h2>
              <div className="overflow-x-auto rounded-[var(--radius-md)] border border-[var(--border)]">
                <table className="w-full text-left text-[12px]">
                  <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)]">
                    <tr>
                      <th className="px-4 py-2 font-medium">Name</th>
                      <th className="px-4 py-2 font-medium">Category</th>
                      <th className="px-4 py-2 font-medium">Embedding model</th>
                      <th className="px-4 py-2 font-medium">Dims</th>
                      <th className="px-4 py-2 font-medium">Chunks / Vectors</th>
                    </tr>
                  </thead>
                  <tbody className="divide-y divide-[var(--border-subtle)]">
                    {collections.map((c) => (
                      <tr key={c.id}>
                        <td className="px-4 py-2 font-mono text-[var(--text-primary)]">{c.name}</td>
                        <td className="px-4 py-2 text-[var(--text-secondary)]">{c.category}</td>
                        <td className="px-4 py-2 font-mono text-[var(--text-secondary)]">{c.embedding_model}</td>
                        <td className="px-4 py-2 font-mono text-[var(--text-secondary)]">{c.embedding_dims ?? "—"}</td>
                        <td className="px-4 py-2 font-mono text-[var(--text-secondary)]">
                          {c.chunk_count} / {c.vector_count}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </AnimatedContent>
      )}

      {tab === "search" && (
        <AnimatedContent className="space-y-5">
          <form onSubmit={handleSearch} className="rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-5 space-y-3">
            <div className="flex flex-wrap gap-2">
              <Input
                className="min-w-[220px] flex-1"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                placeholder="Search code symbols, architecture decisions, or failure patterns…"
                disabled={!isTauriRuntime()}
              />
              <select
                aria-label="Search mode"
                value={mode}
                onChange={(e) => setMode(e.target.value as MemorySearchMode)}
                className="h-9 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-app)] px-2.5 text-[12.5px] text-[var(--text-primary)]"
              >
                <option value="hybrid">Hybrid (RRF)</option>
                <option value="keyword">Keyword (FTS5)</option>
                <option value="vector">Vector only</option>
                <option value="graph">Knowledge graph</option>
              </select>
              <Button type="submit" variant="primary" size="sm" disabled={!isTauriRuntime() || searching || !query.trim()}>
                <Search className="h-3 w-3" aria-hidden="true" />
                {searching ? "Searching…" : "Search"}
              </Button>
            </div>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
              <select
                aria-label="Category filter"
                value={categoryFilter}
                onChange={(e) => setCategoryFilter(e.target.value)}
                className="h-8 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-app)] px-2 text-[12px] text-[var(--text-primary)]"
              >
                <option value="">All categories</option>
                <option value="project">Project</option>
                <option value="semantic">Semantic</option>
                <option value="episodic">Episodic</option>
                <option value="agent">Agent</option>
                <option value="preference">Preference</option>
              </select>
              <Input value={pathFilter} onChange={(e) => setPathFilter(e.target.value)} placeholder="Path filter (e.g. src/auth)" className="h-8 text-[12px]" />
              <Input value={symbolFilter} onChange={(e) => setSymbolFilter(e.target.value)} placeholder="Symbol filter…" className="h-8 text-[12px]" />
            </div>
          </form>

          {searchResult && (
            <div className="space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2 text-[12px] text-[var(--text-secondary)]">
                <span>
                  {searchResult.hits.length} grounded hit(s) in {searchResult.elapsed_ms} ms (mode: <code className="font-mono">{searchResult.mode_used}</code>)
                </span>
                {searchResult.skipped_dimension_mismatches > 0 && (
                  <StatusBadge tone="warning">
                    {searchResult.skipped_dimension_mismatches} dim mismatch skipped
                  </StatusBadge>
                )}
              </div>
              {searchResult.warnings.map((w, i) => (
                <p key={i} className="border-l-2 border-[var(--warning)] pl-2.5 text-[12px] text-[var(--text-secondary)]">
                  {w}
                </p>
              ))}
              {searchResult.hits.length === 0 ? (
                <EmptyState
                  icon={<Search className="h-4 w-4" aria-hidden="true" />}
                  title="No matching evidence found"
                  description="Try relaxing filters or indexing the repository first. ALPHA MEMORY never fabricates citations."
                />
              ) : (
                <div className="space-y-3">
                  {searchResult.hits.map((hit) => (
                    <article
                      key={hit.item.id}
                      className="rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-4"
                    >
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <p className="font-mono text-[12px] font-medium text-[var(--text-primary)]">
                          {hit.citation.source_path ?? hit.item.title}
                          {hit.citation.line_start ? `:${hit.citation.line_start}-${hit.citation.line_end}` : ""}
                        </p>
                        <div className="flex items-center gap-2 font-mono text-[11px] text-[var(--text-tertiary)]">
                          <span>{hit.match_source}</span>
                          <span>score {hit.score.toFixed(4)}</span>
                        </div>
                      </div>
                      <pre className="mt-2 overflow-x-auto rounded-[var(--radius-xs)] bg-[var(--bg-app)] p-3 font-mono text-[11.5px] text-[var(--text-body)]">
                        {hit.citation.excerpt}
                      </pre>
                    </article>
                  ))}
                </div>
              )}
            </div>
          )}
        </AnimatedContent>
      )}

      {tab === "graph" && (
        <AnimatedContent className="space-y-4">
          <div className="flex flex-wrap gap-2">
            <select
              aria-label="Graph project"
              value={selectedProjectId}
              onChange={(e) => setSelectedProjectId(e.target.value)}
              className="h-9 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-app)] px-2.5 text-[12.5px] text-[var(--text-primary)]"
            >
              <option value="">Select indexed project…</option>
              {indexedProjects.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
            <Input
              className="max-w-xs"
              value={graphSearch}
              onChange={(e) => setGraphSearch(e.target.value)}
              placeholder="Filter node name or path…"
            />
            <Button variant="primary" size="sm" disabled={!isTauriRuntime() || !selectedProjectId} onClick={() => void handleLoadGraph()}>
              Load graph
            </Button>
          </div>
          {!graph ? (
            <EmptyState
              icon={<GitBranch className="h-4 w-4" aria-hidden="true" />}
              title="No knowledge graph loaded"
              description="Select an indexed project and click Load graph to inspect real module, symbol, import, API, and task relationships."
            />
          ) : (
            <div className="grid grid-cols-1 gap-4 lg:grid-cols-2">
              <div className="rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-4">
                <h3 className="type-eyebrow mb-2">Nodes ({graph.nodes.length})</h3>
                <ul className="max-h-96 divide-y divide-[var(--border-subtle)] overflow-y-auto text-[12px]">
                  {graph.nodes.map((n) => (
                    <li key={n.id} className="flex items-center justify-between gap-2 py-1.5">
                      <span className="truncate font-mono text-[var(--text-primary)]">{n.name}</span>
                      <StatusBadge tone="neutral">{n.kind}</StatusBadge>
                    </li>
                  ))}
                </ul>
              </div>
              <div className="rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-4">
                <h3 className="type-eyebrow mb-2">Edges ({graph.edges.length})</h3>
                <ul className="max-h-96 divide-y divide-[var(--border-subtle)] overflow-y-auto text-[12px]">
                  {graph.edges.map((e) => (
                    <li key={e.id} className="py-1.5 font-mono text-[11px] text-[var(--text-secondary)]">
                      {e.from_node.split("::").pop()} <span className="text-[var(--accent)]">--{e.relation}--&gt;</span> {e.to_node.split("::").pop()}
                    </li>
                  ))}
                </ul>
              </div>
            </div>
          )}
        </AnimatedContent>
      )}

      {tab === "privacy" && (
        <AnimatedContent className="space-y-6">
          {privacy && (
            <div className="rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-5 space-y-3">
              <h2 className="flex items-center gap-2 text-[13px] font-medium text-[var(--text-primary)]">
                <Lock className="h-3.5 w-3.5" aria-hidden="true" />
                Local-first privacy policy
              </h2>
              {(
                [
                  ["local_only", "Local-only mode (blocks non-loopback embedding endpoints)"],
                  ["allow_remote_embeddings", "Allow remote embedding APIs when local-only is disabled"],
                  ["store_episodic", "Persist episodic execution history and failure patterns"],
                  ["store_preferences_explicit_only", "Require explicit user approval for preference memories"],
                  ["redact_secrets", "Redact secret tokens and private keys before chunking/storage"],
                ] as const
              ).map(([key, label]) => (
                <label key={key} className="flex items-center gap-2.5 text-[12.5px] text-[var(--text-body)] cursor-pointer">
                  <input
                    type="checkbox"
                    checked={Boolean(privacy[key])}
                    onChange={(e) => void handleSavePrivacy({ [key]: e.target.checked })}
                  />
                  <span>{label}</span>
                </label>
              ))}
            </div>
          )}

          <div className="rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-5 space-y-3">
            <h2 className="flex items-center gap-2 text-[13px] font-medium text-[var(--text-primary)]">
              <HardDrive className="h-3.5 w-3.5" aria-hidden="true" />
              Backup & recovery
            </h2>
            <p className="text-[12px] text-[var(--text-secondary)]">
              Database path: <code className="font-mono">{stats?.db_path ?? "~/.alpha/memory/alpha-memory.db"}</code>
            </p>
            <div className="flex flex-wrap gap-2">
              <Input
                className="min-w-[260px] flex-1"
                value={backupDest}
                onChange={(e) => setBackupDest(e.target.value)}
                placeholder="Destination backup file path (e.g. D:/backups/alpha-memory.db)"
                disabled={!isTauriRuntime()}
              />
              <Button variant="secondary" size="sm" disabled={!isTauriRuntime() || !backupDest.trim()} onClick={() => void handleBackup()}>
                Create verified backup
              </Button>
            </div>
          </div>

          <div className="rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-5 space-y-3">
            <h2 className="text-[13px] font-medium text-[var(--text-primary)]">Exclusion rules</h2>
            <form onSubmit={handleAddExclusion} className="flex flex-wrap gap-2">
              <Input value={newPattern} onChange={(e) => setNewPattern(e.target.value)} placeholder="Glob pattern (e.g. *.secrets)" disabled={!isTauriRuntime()} />
              <Input value={newReason} onChange={(e) => setNewReason(e.target.value)} placeholder="Reason…" disabled={!isTauriRuntime()} />
              <Button type="submit" variant="secondary" size="sm" disabled={!isTauriRuntime() || !newPattern.trim()}>
                Add rule
              </Button>
            </form>
            <ul className="max-h-64 divide-y divide-[var(--border-subtle)] overflow-y-auto text-[12px]">
              {exclusions.map((r) => (
                <li key={r.id} className="flex items-center justify-between gap-2 py-1.5">
                  <div>
                    <code className="font-mono text-[var(--text-primary)]">{r.pattern}</code>
                    <span className="ml-2 text-[var(--text-tertiary)]">{r.reason}</span>
                  </div>
                  {r.built_in ? (
                    <StatusBadge tone="neutral">built-in</StatusBadge>
                  ) : (
                    <Button variant="ghost" size="sm" onClick={() => void alphaIpc.memoryRemoveExclusion(r.id).then(() => refresh())}>
                      Remove
                    </Button>
                  )}
                </li>
              ))}
            </ul>
          </div>
        </AnimatedContent>
      )}
    </div>
  );
}
