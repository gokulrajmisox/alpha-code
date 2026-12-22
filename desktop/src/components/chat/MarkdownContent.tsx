import React, { useState } from "react";
import { Check, ChevronDown, ChevronRight, Code2, Copy, FileCode2, PanelRightOpen } from "lucide-react";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import { CodeBlock } from "./CodeBlock";
import { FileActionMenu } from "./FileActionMenu";

interface MarkdownContentProps {
  content: string;
  projectId?: string | null;
  onOpenFile?: (relativePath: string) => void;
  onOpenSnippet?: (title: string, language: string, content: string) => void;
  onNotify?: (tone: "success" | "error" | "info", title: string, description?: string) => void;
}

const FILE_HINT_RE =
  /^(?:\/\/|#|\/\*|<!--|--)\s*(?:file:\s*)?([A-Za-z0-9_.\-/\\]+\.[A-Za-z0-9]{1,8})/i;

function extractSnippetTitle(code: string, lang: string, index: number): string {
  const firstLine = (code.split("\n")[0] || "").trim();
  const m = FILE_HINT_RE.exec(firstLine);
  if (m && m[1]) return m[1].replace(/\\/g, "/");
  const ext =
    lang === "typescript" || lang === "ts"
      ? "ts"
      : lang === "tsx"
        ? "tsx"
        : lang === "javascript" || lang === "js"
          ? "js"
          : lang === "rust" || lang === "rs"
            ? "rs"
            : lang === "python" || lang === "py"
              ? "py"
              : lang === "html"
                ? "html"
                : lang === "css"
                  ? "css"
                  : lang === "json"
                    ? "json"
                    : lang === "sql"
                      ? "sql"
                      : "txt";
  return `snippet-${index + 1}.${ext}`;
}

function CollapsibleCodeCard({
  code,
  language,
  index,
  onOpenSnippet,
}: {
  code: string;
  language: string;
  index: number;
  onOpenSnippet?: (title: string, language: string, content: string) => void;
}) {
  const [expanded, setExpanded] = useState(false);
  const [copied, setCopied] = useState(false);
  const cleanCode = code.replace(/\n$/, "");
  const lineCount = cleanCode.split("\n").length;
  const title = extractSnippetTitle(cleanCode, (language || "text").toLowerCase(), index);

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(cleanCode);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1400);
    } catch {
      // clipboard unavailable
    }
  };

  return (
    <div className="my-2.5 overflow-hidden rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-[0_1px_2px_rgba(17,17,17,0.03)]">
      <div className="flex flex-wrap items-center justify-between gap-2 px-3 py-2">
        <button
          type="button"
          onClick={() => setExpanded((v) => !v)}
          className="flex min-w-0 flex-1 items-center gap-2 text-left cursor-pointer"
        >
          {expanded ? (
            <ChevronDown className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
          ) : (
            <ChevronRight className="h-3.5 w-3.5 shrink-0 text-[var(--text-secondary)]" />
          )}
          <Code2 className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
          <span className="truncate font-mono text-[11.5px] font-semibold text-[var(--text-primary)]">
            {title}
          </span>
          <span className="shrink-0 font-mono text-[10px] uppercase tracking-[0.06em] text-[var(--text-secondary)]">
            {language || "text"} · {lineCount} {lineCount === 1 ? "line" : "lines"}
          </span>
        </button>

        <div className="flex shrink-0 items-center gap-1">
          {onOpenSnippet && (
            <button
              type="button"
              onClick={() => onOpenSnippet(title, language || "text", cleanCode)}
              className="inline-flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1 font-mono text-[10.5px] font-medium text-[var(--text-primary)] transition-colors hover:border-[var(--accent)] hover:text-[var(--accent)] cursor-pointer"
            >
              <PanelRightOpen className="h-3 w-3" />
              <span>Open in Editor</span>
            </button>
          )}
          <button
            type="button"
            onClick={() => void handleCopy()}
            aria-label={`Copy ${title}`}
            className="inline-flex items-center gap-1 px-2 py-1 font-mono text-[10.5px] text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            {copied ? (
              <Check className="h-3 w-3 text-[var(--success)]" />
            ) : (
              <Copy className="h-3 w-3" />
            )}
            <span>{copied ? "Copied" : "Copy"}</span>
          </button>
          <button
            type="button"
            onClick={() => setExpanded((v) => !v)}
            className="px-2 py-1 font-mono text-[10.5px] text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            {expanded ? "Collapse" : "Expand"}
          </button>
        </div>
      </div>

      {expanded && (
        <div className="border-t border-[var(--border-subtle)]">
          <CodeBlock code={cleanCode} language={language || "text"} />
        </div>
      )}
    </div>
  );
}

const FILE_REF_RE =
  /^(?:\.\/)?(?:[A-Za-z0-9_.\- ]+\/)+[A-Za-z0-9_.\- ]+\.[A-Za-z0-9]{1,8}(?::\d+(?:-\d+)?)?$|^[A-Za-z0-9_.\- ]+\.(?:ts|tsx|js|jsx|mjs|cjs|rs|py|go|java|json|toml|yaml|yml|css|scss|html|md|sql|sh|ps1|txt)$/i;

function normalizeFileRef(raw: string): string {
  return raw.replace(/^\.\//, "").replace(/:\d+(?:-\d+)?$/, "");
}

function isFileUri(href: string): boolean {
  return /^file:\/\/\//i.test(href.trim()) || /^file:\/\//i.test(href.trim());
}

function isWindowsAbsPath(raw: string): boolean {
  return /^[A-Za-z]:[\\/]/.test(raw.trim());
}

function renderInline(
  text: string,
  keyPrefix: string,
  handlers: {
    onOpenFileRef: (path: string) => void;
    onFileContextMenu: (e: React.MouseEvent, path: string) => void;
  }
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
      const trimmed = inner.trim();
      if (FILE_REF_RE.test(trimmed) || isFileUri(trimmed) || isWindowsAbsPath(trimmed)) {
        const target = isFileUri(trimmed) || isWindowsAbsPath(trimmed) ? trimmed : normalizeFileRef(trimmed);
        parts.push(
          <button
            key={key}
            type="button"
            onClick={() => handlers.onOpenFileRef(target)}
            onContextMenu={(e) => {
              e.preventDefault();
              handlers.onFileContextMenu(e, target);
            }}
            title={`Open ${target} (right-click for file actions)`}
            className="mx-0.5 inline-flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2 py-0.5 font-mono text-[11.5px] text-[var(--accent)] transition-colors hover:border-[var(--accent)] hover:bg-[var(--accent-soft)] cursor-pointer align-baseline"
          >
            <FileCode2 className="h-3 w-3 shrink-0" />
            <span>{inner}</span>
          </button>
        );
      } else {
        parts.push(
          <code
            key={key}
            className="rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-1.5 py-0.5 font-mono text-[12px] text-[var(--text-primary)]"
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
        const href = lm[2].trim();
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
        } else if (isFileUri(href) || isWindowsAbsPath(href) || FILE_REF_RE.test(href)) {
          const target = isFileUri(href) || isWindowsAbsPath(href) ? href : normalizeFileRef(href);
          parts.push(
            <button
              key={key}
              type="button"
              onClick={() => handlers.onOpenFileRef(target)}
              onContextMenu={(e) => {
                e.preventDefault();
                handlers.onFileContextMenu(e, target);
              }}
              title={`Open ${target} (right-click for file actions)`}
              className="mx-0.5 inline-flex items-center gap-1 underline decoration-[var(--accent)] underline-offset-2 hover:text-[var(--accent)] cursor-pointer align-baseline"
            >
              <FileCode2 className="h-3 w-3 shrink-0 text-[var(--accent)]" />
              <span>{label}</span>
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
  handlers: {
    onOpenFileRef: (path: string) => void;
    onFileContextMenu: (e: React.MouseEvent, path: string) => void;
  }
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

    if (/^---+$/.test(line.trim())) {
      elements.push(<hr key={`${blockKey}-${i}`} className="my-3 border-[var(--border-subtle)]" />);
      i += 1;
      continue;
    }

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
          {renderInline(hm[2], `${blockKey}-h-${i}`, handlers)}
        </div>
      );
      i += 1;
      continue;
    }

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
              {renderInline(ql, `${blockKey}-ql-${i}-${qi}`, handlers)}
            </p>
          ))}
        </blockquote>
      );
      continue;
    }

    if (/^\s*[-*]\s+/.test(line)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*[-*]\s+/.test(lines[i])) {
        items.push(lines[i].replace(/^\s*[-*]\s+/, ""));
        i += 1;
      }
      elements.push(
        <ul key={`${blockKey}-ul-${i}`} className="my-2 list-disc space-y-1 pl-5 text-[14px] leading-[1.6]">
          {items.map((it, ii) => (
            <li key={ii}>{renderInline(it, `${blockKey}-li-${i}-${ii}`, handlers)}</li>
          ))}
        </ul>
      );
      continue;
    }

    if (/^\s*\d+\.\s+/.test(line)) {
      const items: string[] = [];
      while (i < lines.length && /^\s*\d+\.\s+/.test(lines[i])) {
        items.push(lines[i].replace(/^\s*\d+\.\s+/, ""));
        i += 1;
      }
      elements.push(
        <ol key={`${blockKey}-ol-${i}`} className="my-2 list-decimal space-y-1 pl-5 text-[14px] leading-[1.6]">
          {items.map((it, ii) => (
            <li key={ii}>{renderInline(it, `${blockKey}-oli-${i}-${ii}`, handlers)}</li>
          ))}
        </ol>
      );
      continue;
    }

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
        {renderInline(pLines.join("\n"), `${blockKey}-pi-${i}`, handlers)}
      </p>
    );
  }

  return elements;
}

export function MarkdownContent({
  content,
  projectId = null,
  onOpenFile,
  onOpenSnippet,
  onNotify,
}: MarkdownContentProps) {
  const [menu, setMenu] = useState<{ path: string; point: { x: number; y: number } } | null>(null);

  const handleOpenFileRef = (target: string) => {
    if ((isFileUri(target) || isWindowsAbsPath(target)) && isTauriRuntime()) {
      void alphaIpc.openFileInOs(projectId, target).catch((err) => {
        onNotify?.("error", "Could not open file", String(err));
      });
      return;
    }
    if (onOpenFile) {
      onOpenFile(target);
    } else if (isTauriRuntime()) {
      void alphaIpc.openFileInOs(projectId, target).catch((err) => {
        onNotify?.("error", "Could not open file", String(err));
      });
    }
  };

  const handlers = {
    onOpenFileRef: handleOpenFileRef,
    onFileContextMenu: (e: React.MouseEvent, target: string) => {
      setMenu({ path: target, point: { x: e.clientX, y: e.clientY } });
    },
  };

  const parts = content.split(/(```[\s\S]*?```)/g);
  return (
    <div className="space-y-1">
      {parts.map((part, i) => {
        if (part.startsWith("```") && part.endsWith("```")) {
          const inner = part.slice(3, -3);
          const newlineIdx = inner.indexOf("\n");
          const lang = newlineIdx >= 0 ? inner.slice(0, newlineIdx).trim() : "";
          const code = newlineIdx >= 0 ? inner.slice(newlineIdx + 1) : inner;
          const clean = code.replace(/\n$/, "");
          const lineCount = clean.split("\n").length;
          if (lineCount > 8 || clean.length > 320) {
            return (
              <CollapsibleCodeCard
                key={`cb-${i}`}
                code={clean}
                language={lang || "text"}
                index={i}
                onOpenSnippet={onOpenSnippet}
              />
            );
          }
          return <CodeBlock key={`cb-${i}`} code={clean} language={lang || "text"} />;
        }
        if (!part.trim()) return null;
        return <div key={`pr-${i}`}>{renderProseBlock(part, `b-${i}`, handlers)}</div>;
      })}
      <FileActionMenu
        open={Boolean(menu)}
        anchorPoint={menu?.point ?? null}
        filePath={menu?.path ?? ""}
        projectId={projectId}
        onClose={() => setMenu(null)}
        onOpenFile={onOpenFile}
        onNotify={onNotify}
      />
    </div>
  );
}
