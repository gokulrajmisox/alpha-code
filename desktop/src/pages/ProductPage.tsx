import { useCallback, useEffect, useState } from "react";
import {
  CheckCircle2,
  FileText,
  Layers,
  Package,
  RefreshCw,
  ShieldCheck,
  Sparkles,
} from "lucide-react";
import { AnimatedContent } from "../components/alpha-motion";
import { Button, EmptyState, Input, PageHeader, StatusBadge } from "../components/ui";
import { useAppStore } from "../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../lib/ipc";
import type { IntakeMode, ProductWorkspaceState, QualityGateKind, QualityGateState } from "../lib/types";
import { cn } from "../lib/utils";

type ProductTab = "overview" | "roadmap" | "docs" | "release";

export default function ProductPage() {
  const { projects, pushToast } = useAppStore();
  const [tab, setTab] = useState<ProductTab>("overview");
  const [workspaces, setWorkspaces] = useState<ProductWorkspaceState[]>([]);
  const [selectedId, setSelectedId] = useState<string>("");
  const [intakePath, setIntakePath] = useState("");
  const [intakeMode, setIntakeMode] = useState<IntakeMode>("existing_repository");
  const [ideaSummary, setIdeaSummary] = useState("");
  const [busy, setBusy] = useState(false);
  const [docPreview, setDocPreview] = useState<{ name: string; content: string } | null>(null);

  const active = workspaces.find((w) => w.project_id === selectedId) ?? workspaces[0] ?? null;

  const refresh = useCallback(async () => {
    try {
      const list = await alphaIpc.productListWorkspaces();
      setWorkspaces(list);
      if (!selectedId && list.length > 0) {
        setSelectedId(list[0].project_id);
      }
      if (!intakePath && projects.length > 0) {
        setIntakePath(projects[0].path);
      }
    } catch (err) {
      pushToast({ title: "Could not load product workspaces", description: String(err), tone: "error" });
    }
  }, [intakePath, projects, pushToast, selectedId]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const handleAnalyze = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!intakePath.trim()) return;
    setBusy(true);
    try {
      const res = await alphaIpc.productAnalyzeRepository(
        intakePath.trim(),
        intakeMode,
        ideaSummary.trim() || undefined
      );
      setSelectedId(res.project_id);
      await refresh();
      pushToast({
        title: "Project analyzed & indexed",
        description: `${res.product_state.discovery.source_file_count} files scanned across ${res.product_state.discovery.languages.join(", ")}`,
        tone: "success",
      });
    } catch (err) {
      pushToast({ title: "Project discovery failed", description: String(err), tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  const handleToggleApprove = async (itemId: string, approved: boolean) => {
    if (!active) return;
    try {
      await alphaIpc.productApproveRoadmapItem(active.project_id, itemId, approved);
      await refresh();
      pushToast({ title: approved ? "Roadmap item approved" : "Roadmap item returned to proposed", tone: "info" });
    } catch (err) {
      pushToast({ title: "Approval update failed", description: String(err), tone: "error" });
    }
  };

  const handleGate = async (itemId: string, gate: QualityGateKind, state: QualityGateState) => {
    if (!active) return;
    try {
      const evidence =
        state === "passed" ? window.prompt(`Evidence required to mark ${gate} as PASSED:`) : undefined;
      if (state === "passed" && (!evidence || !evidence.trim())) return;
      await alphaIpc.productUpdateQualityGate(active.project_id, itemId, gate, state, evidence ?? undefined);
      await refresh();
      pushToast({ title: `Updated ${gate} -> ${state}`, tone: state === "failed" ? "warning" : "success" });
    } catch (err) {
      pushToast({ title: "Gate update rejected", description: String(err), tone: "error" });
    }
  };

  const handleGenDoc = async (kind: string) => {
    if (!active) return;
    try {
      const [, content] = await alphaIpc.productGenerateDoc(active.project_id, kind);
      setDocPreview({ name: `${kind}.draft.md`, content });
      await refresh();
      pushToast({ title: `Generated grounded ${kind} draft`, tone: "success" });
    } catch (err) {
      pushToast({ title: "Doc generation failed", description: String(err), tone: "error" });
    }
  };

  const handleExportPlan = async () => {
    if (!active) return;
    try {
      const plan = await alphaIpc.productExportPlan(active.project_id);
      pushToast({
        title: "Execution DAG validated",
        description: `Exported ${String(plan.item_count ?? 0)} approved task(s) into VersionedPlan format.`,
        tone: "success",
      });
    } catch (err) {
      pushToast({ title: "Plan export blocked", description: String(err), tone: "warning" });
    }
  };

  return (
    <div className="mx-auto max-w-[1140px] px-6 py-9 md:px-10">
      <PageHeader
        eyebrow="PROJECT → PRODUCT"
        title="Product Engine"
        description="Grounded project discovery, architecture analysis, dependency-aware roadmaps, 10-gate QA, docs, and human-approved release checks."
        actions={
          <div className="flex items-center gap-2">
            {workspaces.length > 0 && (
              <select
                aria-label="Select product workspace"
                value={active?.project_id ?? ""}
                onChange={(e) => setSelectedId(e.target.value)}
                className="h-8 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-app)] px-2 text-[12px] text-[var(--text-primary)]"
              >
                {workspaces.map((w) => (
                  <option key={w.project_id} value={w.project_id}>
                    {w.discovery.project_name}
                  </option>
                ))}
              </select>
            )}
            <Button variant="secondary" size="sm" onClick={() => void refresh()}>
              <RefreshCw className="h-3 w-3" aria-hidden="true" />
              Refresh
            </Button>
          </div>
        }
      />

      {/* Intake form */}
      <form onSubmit={handleAnalyze} className="mb-6 rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-5 space-y-3">
        <div className="grid grid-cols-1 gap-3 md:grid-cols-[minmax(0,1fr)_220px]">
          <Input
            value={intakePath}
            onChange={(e) => setIntakePath(e.target.value)}
            placeholder="Local repository or project directory path…"
            disabled={!isTauriRuntime() || busy}
          />
          <select
            aria-label="Intake mode"
            value={intakeMode}
            onChange={(e) => setIntakeMode(e.target.value as IntakeMode)}
            className="h-9 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-app)] px-2.5 text-[12.5px] text-[var(--text-primary)]"
          >
            <option value="existing_repository">Existing repository</option>
            <option value="existing_local_project">Existing local project</option>
            <option value="new_product_idea">New product idea</option>
            <option value="modernization">Modernization</option>
          </select>
        </div>
        <div className="flex flex-wrap gap-2">
          <Input
            className="min-w-[260px] flex-1"
            value={ideaSummary}
            onChange={(e) => setIdeaSummary(e.target.value)}
            placeholder="Optional product objective or modernization goal…"
            disabled={!isTauriRuntime() || busy}
          />
          <Button type="submit" variant="primary" size="sm" disabled={!isTauriRuntime() || busy || !intakePath.trim()}>
            <Sparkles className="h-3 w-3" aria-hidden="true" />
            {busy ? "Analyzing…" : "Run Scenario A Discovery"}
          </Button>
        </div>
      </form>

      {!active ? (
        <EmptyState
          icon={<Layers className="h-4 w-4" aria-hidden="true" />}
          title="No product workspace analyzed yet"
          description="Provide a repository path above to run real project discovery, ALPHA MEMORY indexing, grounded architecture analysis, and roadmap generation."
        />
      ) : (
        <>
          <div className="mb-6 flex flex-wrap gap-1 border-b border-[var(--border-subtle)] pb-2" role="tablist">
            {(
              [
                { id: "overview", label: "Health & Discovery", icon: Layers },
                { id: "roadmap", label: "Roadmap & 10 Gates", icon: CheckCircle2 },
                { id: "docs", label: "Documentation", icon: FileText },
                { id: "release", label: "Release Readiness", icon: Package },
              ] as const
            ).map((t) => {
              const Icon = t.icon;
              return (
                <button
                  key={t.id}
                  type="button"
                  role="tab"
                  aria-selected={tab === t.id}
                  onClick={() => setTab(t.id)}
                  className={cn(
                    "inline-flex h-8 items-center gap-1.5 rounded-[var(--radius-sm)] px-3 text-[12.5px] cursor-pointer",
                    tab === t.id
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

          {tab === "overview" && (
            <AnimatedContent className="space-y-6">
              <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
                {active.health.metrics.map((m) => (
                  <div key={m.name} className="rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4">
                    <div className="flex items-center justify-between gap-2">
                      <p className="text-[12.5px] font-medium text-[var(--text-primary)]">{m.name}</p>
                      <StatusBadge tone={m.status === "healthy" ? "success" : m.status === "partial" ? "warning" : "neutral"}>
                        {m.score_pct != null ? `${m.score_pct.toFixed(0)}%` : "n/a"}
                      </StatusBadge>
                    </div>
                    <p className="mt-1 font-mono text-[11px] text-[var(--text-tertiary)]">
                      {m.numerator} / {m.denominator}
                    </p>
                    <p className="mt-1.5 text-[11px] leading-snug text-[var(--text-secondary)]">
                      {m.formula_explanation}
                    </p>
                  </div>
                ))}
              </div>
              <p className="text-[12px] text-[var(--text-tertiary)]">{active.health.overall_note}</p>

              <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
                <div className="rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-5 space-y-2.5">
                  <h2 className="type-eyebrow">Discovery findings</h2>
                  <p className="text-[12.5px] text-[var(--text-primary)]">
                    <strong>{active.discovery.project_name}</strong> ({active.discovery.detected_version ?? "unversioned"}) · {active.discovery.languages.join(", ")}
                  </p>
                  <ul className="space-y-1 text-[12px] text-[var(--text-secondary)]">
                    {active.discovery.exists_summary.map((s, i) => <li key={`e-${i}`}>• {s}</li>)}
                    {active.discovery.incomplete_summary.map((s, i) => <li key={`i-${i}`} className="text-[var(--warning)]">! {s}</li>)}
                    {active.discovery.missing_summary.map((s, i) => <li key={`m-${i}`} className="text-[var(--text-tertiary)]">- {s}</li>)}
                  </ul>
                </div>

                <div className="rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-5 space-y-2.5">
                  <h2 className="type-eyebrow">Architecture & product provenance</h2>
                  <p className="text-[12.5px] text-[var(--text-body)]">{active.architecture.system_overview.statement}</p>
                  <ul className="space-y-1.5 text-[12px]">
                    {[...active.definition.main_capabilities, ...active.architecture.architectural_debt].slice(0, 6).map((item, idx) => (
                      <li key={idx} className="flex items-start gap-2">
                        <StatusBadge tone={item.source.kind === "repository_fact" ? "success" : "neutral"}>
                          {item.source.kind === "repository_fact" ? "fact" : "proposed"}
                        </StatusBadge>
                        <span className="text-[var(--text-secondary)]">{item.statement}</span>
                      </li>
                    ))}
                  </ul>
                </div>
              </div>
            </AnimatedContent>
          )}

          {tab === "roadmap" && (
            <AnimatedContent className="space-y-4">
              <div className="flex items-center justify-between">
                <p className="text-[12px] text-[var(--text-secondary)]">
                  Features cannot be marked completed until all 10 quality gates pass with recorded evidence. No invented delivery dates.
                </p>
                <Button variant="secondary" size="sm" onClick={() => void handleExportPlan()}>
                  Export DAG to VersionedPlan
                </Button>
              </div>
              {active.roadmap.items.map((item) => (
                <article key={item.id} className="rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-4 space-y-3">
                  <div className="flex flex-wrap items-center justify-between gap-3">
                    <div>
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="text-[13px] font-medium text-[var(--text-primary)]">{item.title}</span>
                        <StatusBadge tone={item.status === "completed" ? "success" : item.status === "blocked" ? "error" : "neutral"}>
                          {item.status}
                        </StatusBadge>
                        <span className="font-mono text-[10.5px] text-[var(--text-tertiary)]">
                          P{item.priority} · {item.track} · {item.owner_role} · {item.complexity}
                        </span>
                      </div>
                      <p className="mt-1 text-[12px] text-[var(--text-secondary)]">{item.objective}</p>
                    </div>
                    <Button
                      variant={item.approved ? "secondary" : "primary"}
                      size="sm"
                      onClick={() => void handleToggleApprove(item.id, !item.approved)}
                    >
                      {item.approved ? "Revoke approval" : "Approve item"}
                    </Button>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {item.quality_gates.map((g) => (
                      <button
                        key={g.kind}
                        type="button"
                        onClick={() =>
                          void handleGate(
                            item.id,
                            g.kind,
                            g.state === "passed" ? "pending" : "passed"
                          )
                        }
                        className={cn(
                          "rounded-[var(--radius-xs)] border px-2 py-0.5 font-mono text-[10.5px] cursor-pointer transition-colors",
                          g.state === "passed"
                            ? "border-[var(--success)] text-[var(--success)]"
                            : g.state === "failed"
                              ? "border-[var(--error)] text-[var(--error)]"
                              : "border-[var(--border-subtle)] text-[var(--text-tertiary)] hover:border-[var(--border)]"
                        )}
                      >
                        {g.kind}: {g.state}
                      </button>
                    ))}
                  </div>
                </article>
              ))}
            </AnimatedContent>
          )}

          {tab === "docs" && (
            <AnimatedContent className="space-y-4">
              <div className="flex flex-wrap gap-2">
                {["readme", "architecture", "quick_start", "api_reference", "security_policy", "release_notes"].map((kind) => (
                  <Button key={kind} variant="secondary" size="sm" onClick={() => void handleGenDoc(kind)}>
                    <FileText className="h-3 w-3" aria-hidden="true" />
                    Generate {kind}
                  </Button>
                ))}
              </div>
              {docPreview ? (
                <div className="rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-4">
                  <p className="mb-2 font-mono text-[12px] font-medium text-[var(--text-primary)]">{docPreview.name}</p>
                  <pre className="max-h-[420px] overflow-auto whitespace-pre-wrap rounded-[var(--radius-xs)] bg-[var(--bg-app)] p-4 font-mono text-[11.5px] text-[var(--text-body)]">
                    {docPreview.content}
                  </pre>
                </div>
              ) : (
                <EmptyState
                  icon={<FileText className="h-4 w-4" aria-hidden="true" />}
                  title="Select a documentation artifact to draft"
                  description="Generated drafts cite real repository files and preserve existing license notices without inventing features."
                />
              )}
            </AnimatedContent>
          )}

          {tab === "release" && (
            <AnimatedContent className="space-y-4">
              <div className="rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)] p-5 space-y-3">
                <div className="flex items-center justify-between">
                  <h2 className="flex items-center gap-2 text-[13px] font-medium text-[var(--text-primary)]">
                    <ShieldCheck className="h-4 w-4" aria-hidden="true" />
                    Release readiness (human approval always required)
                  </h2>
                  <StatusBadge tone={active.release.ready_for_human_signoff ? "success" : "warning"}>
                    {active.release.ready_for_human_signoff ? "ready for human sign-off" : `${active.release.blockers.length} blocker(s)`}
                  </StatusBadge>
                </div>
                <p className="text-[12px] text-[var(--text-secondary)]">
                  Version: <code className="font-mono">{active.release.version_detected ?? "unversioned"}</code> · Features completed: {active.release.completed_features}/{active.release.total_features}
                </p>
                <div className="space-y-1 text-[12px] text-[var(--text-secondary)]">
                  {active.release.blockers.length === 0 ? (
                    <p className="text-[var(--success)]">All automated readiness checks passed. Human signing and publish approval required.</p>
                  ) : (
                    active.release.blockers.map((b, i) => <p key={i}>• {b}</p>)
                  )}
                </div>
              </div>
            </AnimatedContent>
          )}
        </>
      )}
    </div>
  );
}
