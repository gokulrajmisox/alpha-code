import { useEffect, useState } from "react";
import {
  Activity,
  AlertCircle,
  ArrowRight,
  Check,
  ChevronDown,
  ChevronRight,
  Clock,
  Copy,
  Info,
  RotateCcw,
  Square,
  Volume2,
  VolumeX,
} from "lucide-react";
import { LatticeLoader } from "../react-bits";
import { Button, StatusBadge } from "../ui";
import { useAppStore } from "../../lib/app-store";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import { humanizeEventType, humanizeToolName } from "../../lib/plain-english";
import type { ExecutionDetail, ExecutionRecord } from "../../lib/types";
import { isTerminalExecutionStatus } from "../../lib/types";
import { formatNumber } from "../../lib/utils";

function toneForStatus(status: ExecutionRecord["status"]): "neutral" | "success" | "warning" | "error" {
  switch (status) {
    case "COMPLETED":
      return "success";
    case "FAILED":
    case "TIMED_OUT":
      return "error";
    case "CANCELLED":
    case "BUDGET_EXCEEDED":
      return "warning";
    default:
      return "neutral";
  }
}

type ContentSegment =
  | { kind: "text"; text: string }
  | { kind: "code"; lang: string; code: string };

function parseMarkdownSegments(input: string): ContentSegment[] {
  const segments: ContentSegment[] = [];
  const regex = /```([a-zA-Z0-9_+-]*)\n([\s\S]*?)```/g;
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = regex.exec(input)) !== null) {
    if (match.index > lastIndex) {
      const text = input.slice(lastIndex, match.index);
      if (text.trim()) segments.push({ kind: "text", text });
    }
    segments.push({ kind: "code", lang: match[1] || "code", code: match[2].replace(/\n$/, "") });
    lastIndex = match.index + match[0].length;
  }
  if (lastIndex < input.length) {
    const rest = input.slice(lastIndex);
    if (rest.trim()) segments.push({ kind: "text", text: rest });
  }
  return segments.length > 0 ? segments : [{ kind: "text", text: input }];
}

function MonochromeCodeBlock({ lang, code }: { lang: string; code: string }) {
  const [copied, setCopied] = useState(false);
  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      // ignore
    }
  };
  return (
    <div className="my-2.5 overflow-hidden rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)]">
      <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-3 py-1.5">
        <span className="font-mono text-[10.5px] uppercase tracking-[0.06em] text-[var(--text-tertiary)]">
          {lang}
        </span>
        <button
          type="button"
          onClick={() => void handleCopy()}
          aria-label="Copy code block"
          className="inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer transition-colors"
        >
          {copied ? <Check className="h-3 w-3 text-[var(--success)]" aria-hidden="true" /> : <Copy className="h-3 w-3" aria-hidden="true" />}
          <span>{copied ? "Copied" : "Copy"}</span>
        </button>
      </div>
      <pre className="overflow-x-auto px-3.5 py-3 font-mono text-[12px] leading-[1.6] text-[var(--text-primary)]">
        <code>{code}</code>
      </pre>
    </div>
  );
}

function ElapsedTicker({ startedAt, completedAt }: { startedAt: string | null; completedAt: string | null }) {
  const [now, setNow] = useState(() => Date.now());
  const isLive = Boolean(startedAt && !completedAt);

  useEffect(() => {
    if (!isLive) return;
    const id = window.setInterval(() => setNow(Date.now()), 500);
    return () => window.clearInterval(id);
  }, [isLive]);

  if (!startedAt) return null;
  const startMs = Date.parse(startedAt);
  const endMs = completedAt ? Date.parse(completedAt) : now;
  if (Number.isNaN(startMs) || Number.isNaN(endMs)) return null;
  const secs = Math.max(0, (endMs - startMs) / 1000);
  return <span className="font-mono text-[11px] text-[var(--text-tertiary)]">{secs.toFixed(1)}s</span>;
}

interface ExecutionCardProps {
  execution: ExecutionRecord;
  onStop: (id: string) => void;
  onRetry: (id: string) => void;
  onContinue: (id: string) => void;
  onViewActivity: (id: string) => void;
}

function ExecutionItem({ execution, onStop, onRetry, onContinue, onViewActivity }: ExecutionCardProps) {
  const { executionEvents, pushToast } = useAppStore();
  const [showDetails, setShowDetails] = useState(false);
  const [detail, setDetail] = useState<ExecutionDetail | null>(null);
  const [loadingDetail, setLoadingDetail] = useState(false);
  const [speaking, setSpeaking] = useState(false);
  const [copiedAnswer, setCopiedAnswer] = useState(false);

  const terminal = isTerminalExecutionStatus(execution.status);
  const liveEvents = executionEvents[execution.id] ?? [];
  const toolEvents = liveEvents.filter((e) => e.event_type.startsWith("execution.tool."));

  const toggleDetails = async () => {
    const next = !showDetails;
    setShowDetails(next);
    if (next && isTauriRuntime()) {
      setLoadingDetail(true);
      try {
        const snap = await alphaIpc.getExecutionDetail(execution.id);
        setDetail(snap);
      } catch {
        setDetail(null);
      } finally {
        setLoadingDetail(false);
      }
    }
  };

  const handleToggleSpeak = async () => {
    if (!execution.output_text) return;
    if (speaking) {
      if (isTauriRuntime()) await alphaIpc.voiceStopSpeaking();
      setSpeaking(false);
      return;
    }
    try {
      if (isTauriRuntime()) {
        const started = await alphaIpc.voiceSpeak(execution.output_text);
        if (started) {
          setSpeaking(true);
          window.setTimeout(() => setSpeaking(false), 12000);
          return;
        }
      }
      if ("speechSynthesis" in window) {
        window.speechSynthesis.cancel();
        const utt = new SpeechSynthesisUtterance(execution.output_text.slice(0, 1200));
        utt.onend = () => setSpeaking(false);
        setSpeaking(true);
        window.speechSynthesis.speak(utt);
      } else {
        pushToast({ title: "Speech synthesis unavailable", tone: "warning" });
      }
    } catch (err) {
      pushToast({ title: "Could not speak response", description: String(err), tone: "error" });
      setSpeaking(false);
    }
  };

  const handleCopyAnswer = async () => {
    if (!execution.output_text) return;
    try {
      await navigator.clipboard.writeText(execution.output_text);
      setCopiedAnswer(true);
      window.setTimeout(() => setCopiedAnswer(false), 1400);
    } catch {
      // ignore
    }
  };

  return (
    <article
      className="py-6 space-y-4 border-b border-[var(--border-subtle)] last:border-b-0"
      aria-label={`Execution ${execution.status}`}
    >
      {/* User Prompt Bubble — clean right-aligned monochrome */}
      <div className="flex justify-end">
        <div className="max-w-[82%] rounded-[14px] border border-[var(--border)] bg-[var(--bg-elevated)] px-4 py-2.5 text-[14px] leading-[1.52] text-[var(--text-primary)] whitespace-pre-wrap break-words">
          {execution.prompt}
        </div>
      </div>

      {/* Assistant Response Column */}
      <div className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2 font-mono text-[10.5px] text-[var(--text-tertiary)]">
            <span className="font-sans text-[12px] font-medium text-[var(--text-primary)]">
              ALPHA CODE
            </span>
            {execution.model_id && <span>· {execution.model_id}</span>}
            {execution.metrics.input_tokens + execution.metrics.output_tokens > 0 && (
              <span>
                · {formatNumber(execution.metrics.input_tokens)} in / {formatNumber(execution.metrics.output_tokens)} out
              </span>
            )}
            <ElapsedTicker startedAt={execution.started_at ?? execution.created_at} completedAt={execution.completed_at} />
          </div>
          <StatusBadge tone={toneForStatus(execution.status)} dot>
            {execution.status}
          </StatusBadge>
        </div>

        {/* Live Backend-Confirmed Status */}
        {!terminal && (
          <div className="flex flex-wrap items-center gap-3">
            <LatticeLoader
              status="working"
              label={execution.stage_label || "Working…"}
              pattern="orbit"
              cellSize={4}
              gap={1.5}
              fontSize={12}
              color="var(--text-body)"
              dotColor="var(--text-primary)"
            />
            {toolEvents.length > 0 && (
              <span className="font-mono text-[11px] text-[var(--text-secondary)]">
                {humanizeToolName(String(toolEvents[toolEvents.length - 1].payload?.tool_name ?? "tool"))}
              </span>
            )}
          </div>
        )}

        {/* Warnings */}
        {execution.warnings.length > 0 && (
          <div className="space-y-1 border-l-2 border-[var(--border-strong)] pl-3 text-[12px] text-[var(--text-secondary)]">
            {execution.warnings.map((w, i) => (
              <p key={i}>{w}</p>
            ))}
          </div>
        )}

        {/* Error */}
        {execution.error_message && (
          <div
            role="alert"
            className="flex items-start gap-2 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-[12.5px] leading-[1.45] text-[var(--text-body)]"
          >
            <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0 text-[var(--error)]" aria-hidden="true" />
            <span className="whitespace-pre-wrap break-words">{execution.error_message}</span>
          </div>
        )}

        {/* Assistant Output w/ Monochrome Code Cards */}
        {execution.output_text && (
          <div className="max-w-[70ch] text-[14px] leading-[1.62] text-[var(--text-body)]">
            {parseMarkdownSegments(execution.output_text).map((seg, i) =>
              seg.kind === "code" ? (
                <MonochromeCodeBlock key={i} lang={seg.lang} code={seg.code} />
              ) : (
                <p key={i} className="whitespace-pre-wrap break-words my-1.5 first:mt-0 last:mb-0">
                  {seg.text}
                </p>
              )
            )}
          </div>
        )}

        {/* Compact Action Row */}
        <div className="flex flex-wrap items-center gap-1 pt-0.5">
          {!terminal ? (
            <Button variant="secondary" size="sm" onClick={() => onStop(execution.id)}>
              <Square className="h-2.5 w-2.5 fill-current" aria-hidden="true" />
              Stop
            </Button>
          ) : (
            <>
              <Button variant="ghost" size="sm" onClick={() => onRetry(execution.id)}>
                <RotateCcw className="h-3 w-3" aria-hidden="true" />
                Retry
              </Button>
              <Button variant="ghost" size="sm" onClick={() => onContinue(execution.id)}>
                <ArrowRight className="h-3 w-3" aria-hidden="true" />
                Continue
              </Button>
              {execution.output_text && (
                <>
                  <Button variant="ghost" size="sm" onClick={() => void handleCopyAnswer()}>
                    {copiedAnswer ? <Check className="h-3 w-3 text-[var(--success)]" aria-hidden="true" /> : <Copy className="h-3 w-3" aria-hidden="true" />}
                    {copiedAnswer ? "Copied" : "Copy"}
                  </Button>
                  <Button variant="ghost" size="sm" onClick={() => void handleToggleSpeak()}>
                    {speaking ? <VolumeX className="h-3 w-3" aria-hidden="true" /> : <Volume2 className="h-3 w-3" aria-hidden="true" />}
                    {speaking ? "Stop audio" : "Speak"}
                  </Button>
                </>
              )}
            </>
          )}
          <Button variant="ghost" size="sm" onClick={() => onViewActivity(execution.id)}>
            <Activity className="h-3 w-3" aria-hidden="true" />
            Activity
          </Button>
          <Button variant="ghost" size="sm" onClick={() => void toggleDetails()}>
            {showDetails ? (
              <ChevronDown className="h-3 w-3" aria-hidden="true" />
            ) : (
              <ChevronRight className="h-3 w-3" aria-hidden="true" />
            )}
            <Info className="h-3 w-3" aria-hidden="true" />
            Details
          </Button>
        </div>

        {/* Contextual Expandable Details */}
        {showDetails && (
          <div className="rounded-[var(--radius-sm)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 text-[11.5px]">
            <dl className="grid grid-cols-2 gap-x-6 gap-y-1.5 sm:grid-cols-4">
              <div>
                <dt className="text-[var(--text-tertiary)]">Provider</dt>
                <dd className="font-mono text-[var(--text-primary)]">{execution.provider_id ?? "—"}</dd>
              </div>
              <div>
                <dt className="text-[var(--text-tertiary)]">Model</dt>
                <dd className="font-mono text-[var(--text-primary)]">{execution.model_id ?? "—"}</dd>
              </div>
              <div>
                <dt className="text-[var(--text-tertiary)]">Iterations / Tools</dt>
                <dd className="font-mono text-[var(--text-primary)]">
                  {execution.metrics.iterations} / {execution.metrics.tool_calls}
                </dd>
              </div>
              <div>
                <dt className="text-[var(--text-tertiary)]">Duration</dt>
                <dd className="font-mono text-[var(--text-primary)] flex items-center gap-1">
                  <Clock className="h-3 w-3 text-[var(--text-tertiary)]" aria-hidden="true" />
                  {(execution.metrics.elapsed_ms / 1000).toFixed(2)}s
                </dd>
              </div>
            </dl>

            {loadingDetail && (
              <p className="mt-2 font-mono text-[11px] text-[var(--text-tertiary)]">Loading persisted events…</p>
            )}

            {detail && detail.agents.length > 0 && (
              <div className="mt-3 border-t border-[var(--border-subtle)] pt-2">
                <p className="mb-1.5 font-mono text-[10.5px] uppercase tracking-wide text-[var(--text-tertiary)]">
                  Child Agents
                </p>
                <div className="space-y-1">
                  {detail.agents.map((ag) => (
                    <div key={ag.id} className="flex items-center justify-between gap-2 font-mono text-[11px]">
                      <span className="text-[var(--text-primary)]">
                        {ag.role} · {ag.provider_id}/{ag.model_id}
                      </span>
                      <StatusBadge tone={toneForStatus(ag.status)}>{ag.status}</StatusBadge>
                    </div>
                  ))}
                </div>
              </div>
            )}

            {((detail?.events.length ?? 0) > 0 || liveEvents.length > 0) && (
              <div className="mt-3 border-t border-[var(--border-subtle)] pt-2">
                <p className="mb-1.5 font-mono text-[10.5px] uppercase tracking-wide text-[var(--text-tertiary)]">
                  Event Timeline
                </p>
                <div className="max-h-40 space-y-1 overflow-y-auto font-mono text-[10.5px] text-[var(--text-secondary)]">
                  {(detail?.events ?? liveEvents).slice(-40).map((ev) => (
                    <div key={`${ev.execution_id}-${ev.sequence_number}`} className="flex items-baseline justify-between gap-2">
                      <span className="truncate">
                        #{ev.sequence_number} {humanizeEventType(ev.event_type)}
                      </span>
                      <span className="shrink-0 text-[var(--text-tertiary)]">
                        {new Date(ev.timestamp).toLocaleTimeString()}
                      </span>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>
        )}
      </div>
    </article>
  );
}

interface ExecutionPanelProps {
  executions: ExecutionRecord[];
  onStop: (id: string) => void;
  onRetry: (id: string) => void;
  onContinue: (id: string) => void;
  onViewActivity: (id: string) => void;
}

export function ExecutionPanel({
  executions,
  onStop,
  onRetry,
  onContinue,
  onViewActivity,
}: ExecutionPanelProps) {
  if (executions.length === 0) return null;
  const ordered = executions.slice().reverse();
  return (
    <section aria-label="Conversation executions" className="mt-6">
      {ordered.map((ex) => (
        <ExecutionItem
          key={ex.id}
          execution={ex}
          onStop={onStop}
          onRetry={onRetry}
          onContinue={onContinue}
          onViewActivity={onViewActivity}
        />
      ))}
    </section>
  );
}
