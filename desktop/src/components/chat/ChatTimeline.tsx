import type { ConversationMessageRecord, ExecutionRecord } from "../../lib/types";
import { ExecutionPanel } from "../shell/ExecutionPanel";

export interface ChatTimelineProps {
  conversationId: string | null;
  loading: boolean;
  orphanMessages: ConversationMessageRecord[];
  executions: ExecutionRecord[];
  onStop: (id: string) => void;
  onRetry: (id: string) => void;
  onContinue: (id: string) => void;
  onViewActivity: (id: string) => void;
}

/**
 * Clean readable chat timeline pairing persisted SQLite messages with live ExecutionPanel cards.
 */
export function ChatTimeline({
  conversationId,
  loading,
  orphanMessages,
  executions,
  onStop,
  onRetry,
  onContinue,
  onViewActivity,
}: ChatTimelineProps) {
  return (
    <div className="space-y-2">
      {loading && executions.length === 0 && (
        <p className="mt-3 font-mono text-[11px] text-[var(--text-tertiary)]">
          Loading conversation messages…
        </p>
      )}
      {orphanMessages.length > 0 && (
        <div className="mt-3 space-y-2 border-y border-[var(--border-subtle)] py-3">
          {orphanMessages.map((m) => (
            <div key={m.id} className="space-y-1 text-[13px]">
              <div className="flex items-center gap-2 font-mono text-[10.5px] text-[var(--text-tertiary)]">
                <span className="uppercase">{m.role}</span>
                {m.model_id && <span>· {m.model_id}</span>}
                <span>· {m.status}</span>
              </div>
              <p className="whitespace-pre-wrap leading-[1.55] text-[var(--text-body)]">
                {m.content || m.error_message || ""}
              </p>
            </div>
          ))}
        </div>
      )}
      <ExecutionPanel
        key={conversationId || "empty"}
        executions={executions}
        onStop={onStop}
        onRetry={onRetry}
        onContinue={onContinue}
        onViewActivity={onViewActivity}
      />
    </div>
  );
}
