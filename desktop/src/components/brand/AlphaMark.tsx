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
    <span className="inline-flex items-center gap-2 select-none">
      <span className="flex h-6 w-6 shrink-0 items-center justify-center">
        <AlphaMark size={18} />
      </span>
      {!collapsed && (
        <span
          className="text-[12px] font-medium tracking-[0.18em] text-[var(--text-primary)] whitespace-nowrap"
          style={{ fontFamily: "var(--font-display)" }}
        >
          ALPHA
        </span>
      )}
    </span>
  );
}
