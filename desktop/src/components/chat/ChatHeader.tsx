import { Layers, Plus } from "lucide-react";
import type { ConversationRecord, ExecutionRecord } from "../../lib/types";
import { isTerminalExecutionStatus } from "../../lib/types";
import { cn } from "../../lib/utils";

export interface ChatHeaderProps {
  conversations: ConversationRecord[];
  activeConversation: ConversationRecord | null;
  activeConversationId: string | null;
  selectedProviderId: string | null;
  selectedModel: string;
  multiAgentEnabled: boolean;
  orchestratorModel: string | null;
  activeExecution: ExecutionRecord | null;
  onSelectConversation: (conversationId: string) => void;
  onNewChat: () => void;
  onOpenOrchestration?: () => void;
}

/**
 * Clean monochrome Chat workspace header.
 * Surfaces active conversation tabs, real active model/orchestrator badge, live execution status, and New chat.
 */
export function ChatHeader({
  conversations,
  activeConversation,
  activeConversationId,
  selectedProviderId,
  selectedModel,
  multiAgentEnabled,
  orchestratorModel,
  activeExecution,
  onSelectConversation,
  onNewChat,
  onOpenOrchestration,
}: ChatHeaderProps) {
  const running = Boolean(activeExecution && !isTerminalExecutionStatus(activeExecution.status));
  const shownModel =
    multiAgentEnabled && orchestratorModel
      ? `orch: ${orchestratorModel}`
      : selectedModel
        ? `${selectedProviderId ? `${selectedProviderId}/` : ""}${selectedModel}`
        : null;

  return (
    <div className="mt-5 flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] pb-2.5 text-[11.5px] text-[var(--text-secondary)]">
      <div className="flex min-w-0 flex-wrap items-center gap-1.5">
        {activeConversation &&
          !conversations.slice(0, 4).some((c) => c.id === activeConversation.id) && (
            <span className="truncate font-mono text-[10.5px] text-[var(--text-primary)] max-w-[200px] px-1">
              {activeConversation.title}
            </span>
          )}
        {conversations.slice(0, 4).map((conv) => {
          const selected = conv.id === activeConversationId;
          return (
            <button
              key={conv.id}
              type="button"
              onClick={() => onSelectConversation(conv.id)}
              aria-current={selected ? "true" : undefined}
              className={cn(
                "rounded-[var(--radius-sm)] border px-2 py-0.5 font-mono text-[10.5px] cursor-pointer transition-colors max-w-[160px] truncate",
                selected
                  ? "border-[var(--border-strong)] bg-[var(--bg-elevated)] text-[var(--text-primary)]"
                  : "border-[var(--border-subtle)] text-[var(--text-tertiary)] hover:text-[var(--text-primary)]"
              )}
            >
              {conv.title}
            </button>
          );
        })}
      </div>

      <div className="flex shrink-0 items-center gap-2">
        {shownModel && (
          <button
            type="button"
            onClick={onOpenOrchestration}
            title="Current execution model / orchestration"
            className="hidden sm:inline-flex items-center gap-1 rounded-[var(--radius-xs)] border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-0.5 font-mono text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer max-w-[200px] truncate"
          >
            {multiAgentEnabled && <Layers className="h-2.5 w-2.5 shrink-0" aria-hidden="true" />}
            <span className="truncate">{shownModel}</span>
          </button>
        )}
        {running && (
          <span className="font-mono text-[10px] text-[var(--text-primary)]">
            {activeExecution?.status}
          </span>
        )}
        <button
          type="button"
          onClick={onNewChat}
          className="inline-flex shrink-0 items-center gap-1 rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-surface)] px-2.5 py-1 text-[11.5px] text-[var(--text-primary)] hover:bg-[var(--bg-hover)] cursor-pointer transition-colors"
        >
          <Plus className="h-3 w-3" aria-hidden="true" />
          New chat
        </button>
      </div>
    </div>
  );
}
