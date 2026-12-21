import { useMemo, useState } from "react";
import {
  AlertTriangle,
  CheckCircle2,
  Clock,
  GitBranch,
  Loader2,
  Play,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Sparkles,
  XCircle,
} from "lucide-react";
import { useAppStore } from "../../lib/app-store";
import { useDaemonStore } from "../../lib/daemon-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import { useLayout } from "../../lib/layout-store";

interface DagNode {
  id: string;
  title: string;
  status: string;
  owner: string | null;
  deps: string[];
  detail: string;
  lane: number;
  order: number;
}

const WORKFLOW_TEMPLATES = [
  { cmd: "/plan", label: "Plan Workflow", desc: "Decompose an engineering goal into a task DAG" },
  { cmd: "/improve", label: "Improve Loop", desc: "Autonomous iterative quality improvement" },
  { cmd: "/refactor", label: "Refactor Plan", desc: "Structured architecture & code cleanup" },
  { cmd: "/test", label: "Verification Suite", desc: "Run tests, diagnose & repair regressions" },
  { cmd: "/triage", label: "Issue Triage", desc: "Investigate & prioritize open defects" },
  { cmd: "/loop 1", label: "Timed Loop", desc: "Bounded autonomous execution window" },
];

export function WorkflowWorkspace() {
  const { agents, refreshAgents, activeProjectId, pushToast } = useAppStore();
  const daemon = useDaemonStore();
  const { setWorkspaceMode } = useLayout();

  const [goalInput, setGoalInput] = useState("");
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
  const [launching, setLaunching] = useState(false);

  // Extract real DAG nodes from daemon swarm_plan, daemon todos, and agents.tasks
  const nodes = useMemo<DagNode[]>(() => {
    const out: DagNode[] = [];
    const seen = new Set<string>();

    // 1. Daemon swarm_plan items
    const planRaw = daemon.snapshot?.swarm_plan;
    const planTasks = Array.isArray(planRaw?.items)
      ? planRaw.items
      : Array.isArray(planRaw?.tasks)
        ? planRaw.tasks
        : [];
    planTasks.forEach((raw, idx) => {
      if (!raw || typeof raw !== "object") return;
      const r = raw as Record<string, unknown>;
      const id = String(r.id ?? `plan-${idx}`);
      if (seen.has(id)) return;
      seen.add(id);
      const deps = Array.isArray(r.blocked_by)
        ? r.blocked_by.map(String)
        : Array.isArray(r.depends_on)
          ? r.depends_on.map(String)
          : [];
      out.push({
        id,
        title: String(r.subject ?? r.title ?? r.content ?? `Step ${idx + 1}`),
        status: String(r.status ?? "pending").toLowerCase(),
        owner: r.assigned_to ? String(r.assigned_to) : r.owner ? String(r.owner) : null,
        deps,
        detail: String(r.description ?? r.detail ?? ""),
        lane: deps.length,
        order: idx,
      });
    });

    // 2. Daemon live todos
    const todosRaw = daemon.snapshot?.todos;
    const todoArr = Array.isArray(todosRaw?.items)
      ? todosRaw.items
      : Array.isArray(todosRaw?.todos)
        ? todosRaw.todos
        : [];
    todoArr.forEach((raw, idx) => {
      if (!raw || typeof raw !== "object") return;
      const r = raw as Record<string, unknown>;
      const id = String(r.id ?? `todo-${idx}`);
      if (seen.has(id)) return;
      seen.add(id);
      const deps = Array.isArray(r.blocked_by) ? r.blocked_by.map(String) : [];
      out.push({
        id,
        title: String(r.content ?? r.title ?? `Task ${idx + 1}`),
        status: String(r.status ?? (r.done ? "completed" : "pending")).toLowerCase(),
        owner: r.owner ? String(r.owner) : null,
        deps,
        detail: String(r.active_form ?? r.notes ?? ""),
        lane: deps.length,
        order: out.length,
      });
    });

    // 3. Agents snapshot tasks
    (agents?.tasks ?? []).forEach((t, idx) => {
      if (seen.has(t.id)) return;
      seen.add(t.id);
      out.push({
        id: t.id,
        title: t.content || `Task ${idx + 1}`,
        status: t.status.toLowerCase(),
        owner: t.assigned_to,
        deps: t.blocked_by ?? [],
        detail: t.priority ? `Priority: ${t.priority}` : "",
        lane: (t.blocked_by ?? []).length,
        order: out.length,
      });
    });

    return out;
  }, [daemon.snapshot?.swarm_plan, daemon.snapshot?.todos, agents?.tasks]);

  // Compute clean DAG layout coordinates (columns by dependency depth, rows by index)
  const positioned = useMemo(() => {
    const depthMap = new Map<string, number>();
    const nodeById = new Map(nodes.map((n) => [n.id, n]));
    const getDepth = (id: string, guard = 0): number => {
      if (guard > 12) return 0;
      const cached = depthMap.get(id);
      if (cached != null) return cached;
      const n = nodeById.get(id);
      if (!n || n.deps.length === 0) {
        depthMap.set(id, 0);
        return 0;
      }
      const d = 1 + Math.max(...n.deps.map((dep) => (nodeById.has(dep) ? getDepth(dep, guard + 1) : 0)));
      depthMap.set(id, d);
      return d;
    };

    const colCounts = new Map<number, number>();
    return nodes.map((n) => {
      const col = getDepth(n.id);
      const row = colCounts.get(col) ?? 0;
      colCounts.set(col, row + 1);
      return {
        ...n,
        x: 24 + col * 244,
        y: 24 + row * 94,
      };
    });
  }, [nodes]);

  const posById = useMemo(() => new Map(positioned.map((p) => [p.id, p])), [positioned]);
  const selectedNode = positioned.find((p) => p.id === selectedNodeId) ?? positioned[0] ?? null;

  const canvasW = Math.max(660, ...positioned.map((p) => p.x + 230));
  const canvasH = Math.max(260, ...positioned.map((p) => p.y + 98));

  const launchWorkflow = async (cmdPrefix: string) => {
    if (!isTauriRuntime()) {
      pushToast({ tone: "info", title: "Launch desktop app to execute live workflows." });
      return;
    }
    setLaunching(true);
    try {
      const fullCmd = goalInput.trim() ? `${cmdPrefix} ${goalInput.trim()}` : cmdPrefix;
      const res = await daemon.runSlash(fullCmd, activeProjectId);
      if (res?.ok) {
        pushToast({ tone: "success", title: `Started ${cmdPrefix}` });
        setGoalInput("");
        setWorkspaceMode("chat");
      } else if (res) {
        pushToast({ tone: "error", title: res.title || "Workflow failed", description: res.message });
      }
    } finally {
      setLaunching(false);
    }
  };

  const handleTaskAction = async (node: DagNode, action: "start" | "retry" | "resume") => {
    if (!node.owner) {
      pushToast({ tone: "info", title: "Task has no assigned daemon worker yet." });
      return;
    }
    try {
      const res = await alphaIpc.controlAgent(node.owner, action, undefined, node.id);
      pushToast({
        tone: res.ok ? "success" : "error",
        title: `${action} task`,
        description: res.message,
      });
      await refreshAgents();
    } catch (err) {
      pushToast({ tone: "error", title: `Task ${action} failed`, description: String(err) });
    }
  };

  const pendingProposal =
    daemon.snapshot?.swarm_plan &&
    typeof daemon.snapshot.swarm_plan.proposer_session === "string"
      ? String(daemon.snapshot.swarm_plan.proposer_session)
      : null;

  return (
    <div className="flex h-full flex-1 flex-col overflow-y-auto px-4 py-3 space-y-4">
      {/* Header & Workflow Launch Bar */}
      <div className="swiss-panel rounded-[var(--radius-md)] p-4 space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <div className="type-eyebrow">Workflow DAG & Task Scheduler</div>
            <h2 className="mt-0.5 text-[18px] font-semibold tracking-[-0.02em] text-[var(--text-primary)]">
              {positioned.length} Active Tasks & Checkpoints
            </h2>
          </div>
          <div className="flex items-center gap-1.5">
            {pendingProposal && daemon.activeDaemonSessionId && (
              <>
                <button
                  type="button"
                  onClick={() =>
                    void alphaIpc.daemonCommPlanDecision(
                      daemon.activeDaemonSessionId!,
                      pendingProposal,
                      true
                    )
                  }
                  className="btn-primary inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-3 py-1.5 text-[11.5px] font-semibold cursor-pointer"
                >
                  <ShieldCheck className="h-3.5 w-3.5" /> Approve Plan
                </button>
                <button
                  type="button"
                  onClick={() =>
                    void alphaIpc.daemonCommPlanDecision(
                      daemon.activeDaemonSessionId!,
                      pendingProposal,
                      false,
                      "Rejected from Desktop"
                    )
                  }
                  className="btn-secondary inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-3 py-1.5 text-[11.5px] font-medium text-[var(--error)] cursor-pointer"
                >
                  <XCircle className="h-3.5 w-3.5" /> Reject
                </button>
              </>
            )}
            <button
              type="button"
              onClick={() => void refreshAgents()}
              className="btn-secondary inline-flex items-center gap-1.5 rounded-[var(--radius-sm)] px-3 py-1.5 text-[11.5px] font-medium cursor-pointer"
            >
              <RefreshCw className="h-3.5 w-3.5" /> Sync DAG
            </button>
          </div>
        </div>

        <div className="flex flex-wrap gap-2">
          <input
            value={goalInput}
            onChange={(e) => setGoalInput(e.target.value)}
            placeholder="Describe a workflow goal (optional) then click a workflow below…"
            className="h-9 flex-1 min-w-[220px] rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--glass-bg-elevated)] px-3.5 text-[12.5px] outline-none focus:border-[var(--accent)]"
          />
          <button
            type="button"
            disabled={launching}
            onClick={() => void launchWorkflow("/plan")}
            className="btn-primary inline-flex h-9 items-center gap-1.5 rounded-[var(--radius-sm)] px-4 text-[12px] font-semibold cursor-pointer"
          >
            <Play className="h-3.5 w-3.5 fill-current" /> Run Plan DAG
          </button>
        </div>

        <div className="grid grid-cols-2 gap-2 sm:grid-cols-3 lg:grid-cols-6">
          {WORKFLOW_TEMPLATES.map((wf) => (
            <button
              key={wf.cmd}
              type="button"
              disabled={launching}
              onClick={() => void launchWorkflow(wf.cmd)}
              title={wf.desc}
              className="btn-secondary rounded-[var(--radius-sm)] px-3 py-2 text-left hover:border-[var(--accent-border)] cursor-pointer"
            >
              <div className="font-mono text-[11px] font-semibold text-[var(--accent)]">{wf.cmd}</div>
              <div className="truncate text-[11.5px] font-medium text-[var(--text-primary)]">
                {wf.label}
              </div>
            </button>
          ))}
        </div>
      </div>

      {/* Interactive SVG DAG Canvas */}
      <div className="swiss-panel overflow-hidden rounded-[var(--radius-md)]">
        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-4 py-2.5">
          <span className="flex items-center gap-2 text-[12.5px] font-semibold text-[var(--text-primary)]">
            <GitBranch className="h-4 w-4 text-[var(--accent)]" />
            Interactive Dependency Canvas
          </span>
          <span className="font-mono text-[10.5px] text-[var(--text-secondary)]">
            Click any node to inspect or retry
          </span>
        </div>

        {positioned.length === 0 ? (
          <div className="flex flex-col items-center justify-center px-6 py-14 text-center">
            <Sparkles className="mb-3 h-7 w-7 text-[var(--accent)]/80" />
            <div className="text-[14px] font-semibold text-[var(--text-primary)]">
              No active workflow graph yet
            </div>
            <div className="mt-1 max-w-[40ch] text-[12px] text-[var(--text-secondary)]">
              Launch <code>/plan</code>, <code>/improve</code>, or <code>/refactor</code> above to
              visualize live task dependencies, parallel lanes, and execution checkpoints.
            </div>
          </div>
        ) : (
          <div className="overflow-auto p-2">
            <svg width={canvasW} height={canvasH} className="block">
              {/* Dependency edges */}
              {positioned.flatMap((node) =>
                node.deps.map((depId) => {
                  const src = posById.get(depId);
                  if (!src) return null;
                  const x1 = src.x + 206;
                  const y1 = src.y + 34;
                  const x2 = node.x;
                  const y2 = node.y + 34;
                  const mx = (x1 + x2) / 2;
                  return (
                    <path
                      key={`${depId}->${node.id}`}
                      d={`M ${x1} ${y1} C ${mx} ${y1}, ${mx} ${y2}, ${x2} ${y2}`}
                      fill="none"
                      stroke="var(--accent)"
                      strokeOpacity="0.48"
                      strokeWidth="2"
                    />
                  );
                })
              )}

              {/* DAG Nodes */}
              {positioned.map((node) => {
                const isSel = selectedNode?.id === node.id;
                const isDone = node.status === "completed" || node.status === "done";
                const isRun = node.status === "running" || node.status === "in_progress";
                const isErr = node.status === "failed" || node.status === "error";
                return (
                  <g
                    key={node.id}
                    transform={`translate(${node.x}, ${node.y})`}
                    onClick={() => setSelectedNodeId(node.id)}
                    className="cursor-pointer"
                  >
                    <rect
                      width="206"
                      height="68"
                      rx="13"
                      fill="var(--glass-bg-elevated)"
                      stroke={
                        isSel
                          ? "var(--accent)"
                          : isErr
                            ? "var(--error)"
                            : isDone
                              ? "var(--success)"
                              : "var(--border-strong)"
                      }
                      strokeWidth={isSel ? 2 : 1.2}
                    />
                    <circle
                      cx="18"
                      cy="24"
                      r="5"
                      fill={
                        isDone
                          ? "var(--success)"
                          : isRun
                            ? "var(--accent)"
                            : isErr
                              ? "var(--error)"
                              : "var(--warning)"
                      }
                    />
                    <text
                      x="32"
                      y="28"
                      fill="var(--text-primary)"
                      fontSize="12"
                      fontWeight="600"
                    >
                      {node.title.length > 22 ? `${node.title.slice(0, 21)}…` : node.title}
                    </text>
                    <text
                      x="14"
                      y="50"
                      fill="var(--text-secondary)"
                      fontSize="10"
                      fontFamily="var(--font-mono)"
                    >
                      {node.status}
                      {node.owner ? ` · ${node.owner.slice(0, 10)}` : ""}
                    </text>
                  </g>
                );
              })}
            </svg>
          </div>
        )}
      </div>

      {/* Selected Node Inspector */}
      {selectedNode && (
        <div className="swiss-panel flex flex-wrap items-center justify-between gap-3 rounded-[var(--radius-md)] p-4">
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2">
              {selectedNode.status === "completed" ? (
                <CheckCircle2 className="h-4 w-4 text-[var(--success)]" />
              ) : selectedNode.status === "running" || selectedNode.status === "in_progress" ? (
                <Loader2 className="h-4 w-4 animate-spin text-[var(--accent)]" />
              ) : selectedNode.status === "failed" ? (
                <AlertTriangle className="h-4 w-4 text-[var(--error)]" />
              ) : (
                <Clock className="h-4 w-4 text-[var(--warning)]" />
              )}
              <span className="truncate text-[14px] font-semibold text-[var(--text-primary)]">
                {selectedNode.title}
              </span>
            </div>
            <div className="mt-1 font-mono text-[11px] text-[var(--text-secondary)]">
              Status: {selectedNode.status}
              {selectedNode.owner ? ` · Owner: ${selectedNode.owner}` : ""}
              {selectedNode.deps.length > 0 ? ` · Blocked by: ${selectedNode.deps.join(", ")}` : ""}
            </div>
            {selectedNode.detail && (
              <p className="mt-1.5 text-[12px] text-[var(--text-secondary)]">{selectedNode.detail}</p>
            )}
          </div>

          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => void handleTaskAction(selectedNode, "start")}
              className="btn-secondary inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-3 py-1.5 text-[11.5px] font-medium cursor-pointer"
            >
              <Play className="h-3 w-3 text-[var(--accent)]" /> Start
            </button>
            <button
              type="button"
              onClick={() => void handleTaskAction(selectedNode, "retry")}
              className="btn-secondary inline-flex items-center gap-1 rounded-[var(--radius-sm)] px-3 py-1.5 text-[11.5px] font-medium cursor-pointer"
            >
              <RotateCcw className="h-3 w-3" /> Retry
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
