import { useState } from "react";
import { Check, Copy } from "lucide-react";

function CodeBlock({ lang, code }: { lang: string; code: string }) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(code);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      // ignore clipboard errors
    }
  };
  return (
    <div className="my-1.5 overflow-hidden rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-app)]">
      <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-2.5 py-1">
        <span className="font-mono text-[10px] uppercase tracking-[0.08em] text-[var(--text-tertiary)]">
          {lang || "code"}
        </span>
        <button
          type="button"
          onClick={() => void copy()}
          aria-label="Copy code block"
          className="inline-flex items-center gap-1 font-mono text-[10px] text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
        >
          {copied ? <Check className="h-2.5 w-2.5" aria-hidden="true" /> : <Copy className="h-2.5 w-2.5" aria-hidden="true" />}
          {copied ? "Copied" : "Copy"}
        </button>
      </div>
      <pre className="overflow-x-auto p-2.5 font-mono text-[11px] leading-[1.5] text-[var(--text-primary)]">
        <code>{code}</code>
      </pre>
    </div>
  );
}

function renderInline(text: string): React.ReactNode[] {
  const parts: React.ReactNode[] = [];
  const regex = /(`[^`]+`|\*\*[^*]+\*\*)/g;
  let last = 0;
  let match: RegExpExecArray | null;
  let idx = 0;
  while ((match = regex.exec(text)) !== null) {
    if (match.index > last) parts.push(text.slice(last, match.index));
    const token = match[0];
    if (token.startsWith("`")) {
      parts.push(
        <code
          key={idx++}
          className="rounded bg-[var(--bg-hover)] px-1 py-0.5 font-mono text-[11px] text-[var(--text-primary)]"
        >
          {token.slice(1, -1)}
        </code>
      );
    } else {
      parts.push(
        <strong key={idx++} className="font-semibold text-[var(--text-primary)]">
          {token.slice(2, -2)}
        </strong>
      );
    }
    last = match.index + token.length;
  }
  if (last < text.length) parts.push(text.slice(last));
  return parts;
}

/**
 * Lightweight zero-dependency Markdown renderer (zero dangerouslySetInnerHTML).
 * Supports fenced code blocks with 1-click Copy, inline code, bold, and lists.
 */
export function JarvisMarkdown({ content }: { content: string }) {
  if (!content) return null;
  const blocks: React.ReactNode[] = [];
  const fenceRegex = /```([\w-]*)\n([\s\S]*?)```/g;
  let last = 0;
  let match: RegExpExecArray | null;
  let key = 0;

  const pushProse = (segment: string) => {
    const lines = segment.split(/\r?\n/);
    let listItems: string[] = [];
    const flushList = () => {
      if (listItems.length === 0) return;
      blocks.push(
        <ul key={key++} className="my-1 ml-4 list-disc space-y-0.5 text-[12.5px] leading-[1.48]">
          {listItems.map((it, i) => (
            <li key={i}>{renderInline(it)}</li>
          ))}
        </ul>
      );
      listItems = [];
    };
    for (const raw of lines) {
      const trimmed = raw.trim();
      if (!trimmed) {
        flushList();
        continue;
      }
      if (/^[-*]\s+/.test(trimmed)) {
        listItems.push(trimmed.replace(/^[-*]\s+/, ""));
      } else {
        flushList();
        blocks.push(
          <p key={key++} className="my-1 text-[12.5px] leading-[1.5] whitespace-pre-wrap break-words">
            {renderInline(raw)}
          </p>
        );
      }
    }
    flushList();
  };

  while ((match = fenceRegex.exec(content)) !== null) {
    if (match.index > last) pushProse(content.slice(last, match.index));
    blocks.push(<CodeBlock key={key++} lang={match[1] ?? ""} code={(match[2] ?? "").replace(/\n$/, "")} />);
    last = match.index + match[0].length;
  }
  if (last < content.length) pushProse(content.slice(last));
  return <div className="min-w-0">{blocks}</div>;
}
