import { useMemo, useState } from "react";
import { Check, Copy } from "lucide-react";

export interface CodeBlockProps {
  language?: string;
  code: string;
}

type TokenKind = "plain" | "comment" | "string" | "keyword" | "number";

const KEYWORDS = new Set([
  "const", "let", "var", "function", "return", "if", "else", "for", "while", "switch", "case",
  "break", "continue", "import", "export", "from", "default", "type", "interface", "enum",
  "class", "extends", "implements", "new", "try", "catch", "finally", "throw", "async", "await",
  "true", "false", "null", "undefined", "fn", "pub", "struct", "impl", "match", "mod", "use",
  "crate", "mut", "ref", "where", "trait", "Self", "self", "Some", "None", "Ok", "Err", "def",
  "class", "lambda", "with", "as", "in", "not", "and", "or", "pass", "yield", "elif", "SELECT",
  "FROM", "WHERE", "INSERT", "UPDATE", "DELETE", "CREATE", "TABLE",
]);

function highlightLine(line: string, lang: string): { text: string; kind: TokenKind }[] {
  const lower = lang.toLowerCase();
  const isHashComment = lower === "py" || lower === "python" || lower === "sh" || lower === "bash" || lower === "toml" || lower === "yaml" || lower === "yml";
  const tokens: { text: string; kind: TokenKind }[] = [];
  let i = 0;

  while (i < line.length) {
    // Line comments
    if (
      (line[i] === "/" && line[i + 1] === "/") ||
      (isHashComment && line[i] === "#")
    ) {
      tokens.push({ text: line.slice(i), kind: "comment" });
      break;
    }

    // Strings
    if (line[i] === '"' || line[i] === "'" || line[i] === "`") {
      const quote = line[i];
      let j = i + 1;
      while (j < line.length) {
        if (line[j] === "\\") {
          j += 2;
          continue;
        }
        if (line[j] === quote) {
          j += 1;
          break;
        }
        j += 1;
      }
      tokens.push({ text: line.slice(i, j), kind: "string" });
      i = j;
      continue;
    }

    // Identifiers / keywords
    if (/[A-Za-z_$]/.test(line[i])) {
      let j = i + 1;
      while (j < line.length && /[A-Za-z0-9_$]/.test(line[j])) j += 1;
      const word = line.slice(i, j);
      tokens.push({ text: word, kind: KEYWORDS.has(word) ? "keyword" : "plain" });
      i = j;
      continue;
    }

    // Numbers
    if (/[0-9]/.test(line[i])) {
      let j = i + 1;
      while (j < line.length && /[0-9._xXa-fA-F]/.test(line[j])) j += 1;
      tokens.push({ text: line.slice(i, j), kind: "number" });
      i = j;
      continue;
    }

    // Plain char run
    let j = i + 1;
    while (j < line.length && !/[A-Za-z0-9_$'"`/#]/.test(line[j])) j += 1;
    tokens.push({ text: line.slice(i, j), kind: "plain" });
    i = j;
  }

  return tokens;
}

const TOKEN_CLASS: Record<TokenKind, string> = {
  plain: "text-[var(--text-primary)]",
  comment: "text-[var(--text-secondary)] italic",
  string: "text-[var(--success)]",
  keyword: "text-[var(--accent)] font-medium",
  number: "text-[var(--warning)]",
};

/**
 * Flat Swiss Editorial code block with lightweight syntax highlighting,
 * language badge, and instant copy confirmation.
 */
export function CodeBlock({ language = "text", code }: CodeBlockProps) {
  const [copied, setCopied] = useState(false);

  const lines = useMemo(() => {
    const raw = code.replace(/\n$/, "").split("\n");
    const lang = language.toLowerCase();
    const shouldHighlight = lang !== "text" && lang !== "plain" && lang !== "output" && raw.length <= 260;
    return raw.map((l) => (shouldHighlight ? highlightLine(l, lang) : [{ text: l, kind: "plain" as TokenKind }]));
  }, [code, language]);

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
    <div className="my-3 overflow-hidden rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] shadow-[0_1px_2px_rgba(17,17,17,0.03)]">
      <div className="flex items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-1.5">
        <span className="font-mono text-[10px] font-semibold uppercase tracking-[0.08em] text-[var(--text-secondary)]">
          {language || "text"}
        </span>
        <button
          type="button"
          onClick={() => void handleCopy()}
          aria-label={`Copy ${language} code block`}
          className="inline-flex items-center gap-1 px-1.5 py-0.5 font-mono text-[10.5px] text-[var(--text-secondary)] transition-colors hover:bg-[var(--bg-hover)] hover:text-[var(--text-primary)] cursor-pointer"
        >
          {copied ? (
            <Check className="h-3 w-3 text-[var(--success)]" aria-hidden="true" />
          ) : (
            <Copy className="h-3 w-3" aria-hidden="true" />
          )}
          <span>{copied ? "Copied" : "Copy"}</span>
        </button>
      </div>
      <pre className="overflow-x-auto px-3.5 py-3 font-mono text-[12px] leading-[1.6]">
        <code>
          {lines.map((toks, idx) => (
            <div key={idx} className="min-h-[1.2em] whitespace-pre">
              {toks.map((t, ti) => (
                <span key={ti} className={TOKEN_CLASS[t.kind]}>
                  {t.text}
                </span>
              ))}
            </div>
          ))}
        </code>
      </pre>
    </div>
  );
}
