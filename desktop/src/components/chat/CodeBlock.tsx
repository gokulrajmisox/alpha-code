import { useState } from "react";
import { Check, Copy } from "lucide-react";

export interface CodeBlockProps {
  language?: string;
  code: string;
}

/**
 * Monochrome Kibo-style code surface with copy confirmation and crisp border contrast.
 */
export function CodeBlock({ language = "code", code }: CodeBlockProps) {
  const [copied, setCopied] = useState(false);

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      // clipboard unavailable
    }
  };

  return (
    <div className="my-2.5 overflow-hidden rounded-[var(--radius-md)] border border-[var(--border)] bg-[var(--bg-surface)]">
      <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-3 py-1.5">
        <span className="font-mono text-[10px] uppercase tracking-[0.06em] text-[var(--text-tertiary)]">
          {language}
        </span>
        <button
          type="button"
          onClick={() => void handleCopy()}
          aria-label={`Copy ${language} code block`}
          className="inline-flex items-center gap-1 rounded-[var(--radius-xs)] px-1.5 py-0.5 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer transition-colors"
        >
          {copied ? (
            <Check className="h-3 w-3 text-[var(--text-primary)]" aria-hidden="true" />
          ) : (
            <Copy className="h-3 w-3" aria-hidden="true" />
          )}
          <span>{copied ? "Copied" : "Copy"}</span>
        </button>
      </div>
      <pre className="overflow-x-auto px-3.5 py-3 font-mono text-[12px] leading-[1.6] text-[var(--text-primary)]">
        <code>{code}</code>
      </pre>
    </div>
  );
}
