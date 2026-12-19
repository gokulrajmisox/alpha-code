interface AlphaMarkProps {
  size?: number;
  className?: string;
}

export function AlphaMark({ size = 24, className }: AlphaMarkProps) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 128 128"
      width={size}
      height={size}
      className={className}
      aria-hidden="true"
    >
      <path d="M55 24H60V50L32 106H14Z" fill="var(--text-primary)" />
      <path d="M68 24H73L114 106H96L68 50Z" fill="var(--text-primary)" />
      <path d="M51 80H77L84 94H44Z" fill="var(--text-secondary)" />
    </svg>
  );
}

export function AlphaWordmark({ collapsed = false }: { collapsed?: boolean }) {
  return (
    <span className="inline-flex items-center gap-2.5 select-none">
      <span
        className="flex h-7 w-7 shrink-0 items-center justify-center rounded-[7px] border border-[var(--border)] bg-[var(--bg-elevated)]"
      >
        <AlphaMark size={16} />
      </span>
      {!collapsed && (
        <span
          className="text-[13px] font-semibold tracking-[0.2em] text-[var(--text-primary)] whitespace-nowrap"
          style={{ fontFamily: "var(--font-display)" }}
        >
          ALPHA CODE
        </span>
      )}
    </span>
  );
}
