import React from "react";
import { FileCode2 } from "lucide-react";
import { CodeBlock } from "./CodeBlock";

interface MarkdownContentProps {
  content: string;
  onOpenFile?: (relativePath: string) => void;
}

const FILE_REF_RE = /^(?:\.\/)?(?:[A-Za-z0-9_.-]+\/)+[A-Za-z0-9_.-]+\.[A-Za-z0-9]{1,8}(?::\d+(?:-\d+)?)?$|^[A-Za-z0-9_.-]+\.(?:ts|tsx|js|jsx|mjs|cjs|rs|py|go|java|json|toml|yaml|yml|css|scss|html|md|sql|sh|ps1)$/i;

function normalizeFilePath(raw: string): string {
  return raw.replace(/^\.\//, "").replace(/:\d+(?:-\d+)?$/, "");
}

function renderInline(
  text: string,
  keyPrefix: string,
  onOpenFile?: (path: string) => void
): React.ReactNode[] {
  const parts: React.ReactNode[] = [];
  const pattern = /(`[^`]+`|\*\*[^*]+\*\*|\*[^*\n]+\*|\[[^\]]+\]\([^)]+\))/g;
  let last = 0;
  let m: RegExpExecArray | null;
  let idx = 0;

  while ((m = pattern.exec(text)) !== null) {
    if (m.index > last) {
      parts.push(text.slice(last, m.index));
    }
    const token = m[0];
    const key = `${keyPrefix}-${idx++}`;

    if (token.startsWith("`") && token.endsWith("`")) {
      const inner = token.slice(1, -1);
      if (onOpenFile && FILE_REF_RE.test(inner.trim())) {
        const path = normalizeFilePath(inner.trim());
        parts.push(
          <button
            key={key}
            type="button"
            onClick={() => onOpenFile(path)}
            title={`Open ${path}`}
            className="mx-0.5 inline-flex items-center gap-1 border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-1.5 py-0 font-mono text-[12px] text-[var(--accent)] transition-colors hover:border-[var(--accent)] hover:bg-[var(--accent-soft)] cursor-pointer align-baseline"
          >
            <FileCode2 className="h-3 w-3 shrink-0" />
            <span>{inner}</span>
          </button>
        );
      } else {
        parts.push(
          <code
            key={key}
            className="border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-1 py-0 font-mono text-[12px] text-[var(--text-primary)]"
          >
            {inner}
          </code>
        );
      }
    } else if (token.startsWith("**") && token.endsWith("**")) {
      parts.push(
        <strong key={key} className="font-semibold text-[var(--text-primary)]">
          {token.slice(2, -2)}
        </strong>
      );
    } else if (token.startsWith("*") && token.endsWith("*")) {
      parts.push(
        <em key={key} className="italic">
          {token.slice(1, -1)}
        </em>
      );
    } else if (token.startsWith("[")) {
      const lm = /^\[([^\]]+)\]\(([^)]+)\)$/.exec(token);
      if (lm) {
        const label = lm[1];
        const href = lm[2];
        const safeHttp = /^https?:\/\//i.test(href);
        if (safeHttp) {
          parts.push(
            <a
              key={key}
              href={href}
              target="_blank"
              rel="noreferrer"
              className="underline decoration-[var(--accent)] underline-offset-2 hover:text-[var(--accent)]"
            >
              {label}
            </a>
          );
        } else if (onOpenFile && FILE_REF_RE.test(href.trim())) {
          parts.push(
            <button
              key={key}
              type="button"
              onClick={() => onOpenFile(normalizeFilePath(href.trim()))}
              className="underline decoration-[var(--accent)] underline-offset-2 hover:text-[var(--accent)] cursor-pointer"
            >
              {label}
            </button>
          );
        } else {
          parts.push(label);
        }
      }
    }
    last = m.index + token.length;
  }

  if (last < text.length) {
    parts.push(text.slice(last));
  }
  return parts;
}

function renderProseBlock(
  block: string,
  blockKey: string,
  onOpenFile?: (path: string) => void
): React.ReactNode {
  const lines = block.split("\n");
  const elements: React.ReactNode[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) {
      i += 1;
      continue;
    }

    // Horizontal rule
    if (/^---+$/.test(line.trim())) {
      elements.push(<hr key={`${blockKey}-${i}`} className="my-3 border-[var(--border-subtle)]" />);
      i += 1;
      continue;
    }

    // Headings
    const hm = /^(#{1,3})\s+(.*)$/.exec(line);
    if (hm) {
      const level = hm[1].length;
      const cls =
        level === 1
          ? "mt-4 mb-2 text-[18px] font-semibold tracking-[-0.02em] text-[var(--text-primary)]"
          : level === 2
            ? "mt-3.5 mb-1.5 text-[15.5px] font-semibold tracking-[-0.015em] text-[var(--text-primary)]"
            : "mt-3 mb-1 text-[13.5px] font-semibold text-[var(--text-primary)]";
      elements.push(
        <div key={`${blockKey}-${i}`} className={cls}>
          {renderInline(hm[2], `${blockKey}-h-${i}`, onOpenFile)}
        </div>
      );
      i += 1;
      continue;
    }

    // Blockquote
    if (line.startsWith("> ")) {
      const qLines: string[] = [];
      while (i < lines.length && lines[i].startsWith("> ")) {
        qLines.push(lines[i].slice(2));
        i += 1;
      }
      elements.push(
        <blockquote
          key={`${blockKey}-q-${i}`}
          className="my-2 border-l-2 border-[var(--accent)] pl-3 text-[13.5px] text-[var(--text-secondary)]"
        >
          {qLines.map((ql, qi) => (
            <p key={qi} className="leading-[1.6]">
              {renderInline(ql, `${blockKey}-ql-${i}-${qi}`, onOpenFile)}
            </p>
          ))}
        </blockquote>
      );
      continue;
    }

    // Unordered list
    if (/^\s*[-*]\s+/.test(line)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*[-*]\s+/.test(lines[i])) {
        items.push(lines[i].replace(/^\s*[-*]\s+/, ""));
        i += 1;
      }
      elements.push(
        <ul key={`${blockKey}-ul-${i}`} className="my-2 list-disc space-y-1 pl-5 text-[14px] leading-[1.6]">
          {items.map((it, ii) => (
            <li key={ii}>{renderInline(it, `${blockKey}-li-${i}-${ii}`, onOpenFile)}</li>
          ))}
        </ul>
      );
      continue;
    }

    // Ordered list
    if (/^\s*\d+\.\s+/.test(line)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*\d+\.\s+/.test(lines[i])) {
        items.push(lines[i].replace(/^\s*\d+\.\s+/, ""));
        i += 1;
      }
      elements.push(
        <ol key={`${blockKey}-ol-${i}`} className="my-2 list-decimal space-y-1 pl-5 text-[14px] leading-[1.6]">
          {items.map((it, ii) => (
            <li key={ii}>{renderInline(it, `${blockKey}-oli-${i}-${ii}`, onOpenFile)}</li>
          ))}
        </ol>
      );
      continue;
    }

    // Regular paragraph
    const pLines: string[] = [];
    while (
      i < lines.length &&
      lines[i].trim() &&
      !/^(#{1,3})\s+/.test(lines[i]) &&
      !lines[i].startsWith("> ") &&
      !/^\s*[-*]\s+/.test(lines[i]) &&
      !/^\s*\d+\.\s+/.test(lines[i]) &&
      !/^---+$/.test(lines[i].trim())
    ) {
      pLines.push(lines[i]);
      i += 1;
    }
    elements.push(
      <p key={`${blockKey}-p-${i}`} className="my-1.5 whitespace-pre-wrap break-words text-[14px] leading-[1.68]">
        {renderInline(pLines.join("\n"), `${blockKey}-pi-${i}`, onOpenFile)}
      </p>
    );
  }

  return elements;
}

export function MarkdownContent({ content, onOpenFile }: MarkdownContentProps) {
  const parts = content.split(/(```[\s\S]*?```)/g);
  return (
    <div className="space-y-1">
      {parts.map((part, i) => {
        if (part.startsWith("```") && part.endsWith("```")) {
          const inner = part.slice(3, -3);
          const newlineIdx = inner.indexOf("\n");
          const lang = newlineIdx >= 0 ? inner.slice(0, newlineIdx).trim() : "";
          const code = newlineIdx >= 0 ? inner.slice(newlineIdx + 1) : inner;
          return <CodeBlock key={`cb-${i}`} code={code} language={lang || "text"} />;
        }
        if (!part.trim()) return null;
        return <div key={`pr-${i}`}>{renderProseBlock(part, `b-${i}`, onOpenFile)}</div>;
      })}
    </div>
  );
}
