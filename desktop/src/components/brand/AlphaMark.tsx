interface BrandMarkProps {
  size?: number;
  className?: string;
}

/**
 * ALPHA CODE — Geometric architectural apex mark representing engineering & orchestration.
 * Pure monochrome (inherits theme tokens), crisp from 14px to 64px.
 */
export function AlphaMark({ size = 20, className }: BrandMarkProps) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 32 32"
      width={size}
      height={size}
      className={className}
      fill="none"
      aria-hidden="true"
    >
      <path d="M16 4L5.5 27H10.5L16 14.5L21.5 27H26.5L16 4Z" fill="currentColor" />
      <rect x="11.5" y="20.5" width="9" height="3.2" rx="0.8" fill="currentColor" opacity="0.55" />
    </svg>
  );
}

/**
 * ALPHA VISION — Distinct optical aperture / focus-frame mark representing desktop perception.
 * Shares stroke weight and geometric grid with AlphaMark without duplicating it.
 */
export function AlphaVisionMark({ size = 20, className }: BrandMarkProps) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      viewBox="0 0 32 32"
      width={size}
      height={size}
      className={className}
      fill="none"
      aria-hidden="true"
    >
      <path d="M6 12V7.5C6 6.67 6.67 6 7.5 6H12" stroke="currentColor" strokeWidth="2.4" strokeLinecap="square" />
      <path d="M20 6H24.5C25.33 6 26 6.67 26 7.5V12" stroke="currentColor" strokeWidth="2.4" strokeLinecap="square" />
      <path d="M26 20V24.5C26 25.33 25.33 26 24.5 26H20" stroke="currentColor" strokeWidth="2.4" strokeLinecap="square" />
      <path d="M12 26H7.5C6.67 26 6 25.33 6 24.5V20" stroke="currentColor" strokeWidth="2.4" strokeLinecap="square" />
      <circle cx="16" cy="16" r="4.5" stroke="currentColor" strokeWidth="2.2" />
      <circle cx="16" cy="16" r="1.6" fill="currentColor" />
    </svg>
  );
}

export function AlphaWordmark({
  collapsed = false,
  compact = false,
}: {
  collapsed?: boolean;
  compact?: boolean;
}) {
  return (
    <span className="inline-flex items-center gap-2 select-none">
      <span className="flex h-5 w-5 shrink-0 items-center justify-center">
        <AlphaMark size={compact ? 16 : 18} />
      </span>
      {!collapsed && (
        <span
          className="text-[11.5px] font-semibold tracking-[0.16em] whitespace-nowrap"
          style={{ fontFamily: "var(--font-display)" }}
        >
          ALPHA <span className="font-normal opacity-70">CODE</span>
        </span>
      )}
    </span>
  );
}

export function AlphaVisionWordmark({
  collapsed = false,
  compact = false,
}: {
  collapsed?: boolean;
  compact?: boolean;
}) {
  return (
    <span className="inline-flex items-center gap-2 select-none">
      <span className="flex h-5 w-5 shrink-0 items-center justify-center">
        <AlphaVisionMark size={compact ? 16 : 18} />
      </span>
      {!collapsed && (
        <span
          className="text-[11.5px] font-semibold tracking-[0.16em] whitespace-nowrap"
          style={{ fontFamily: "var(--font-display)" }}
        >
          ALPHA <span className="font-normal opacity-70">VISION</span>
        </span>
      )}
    </span>
  );
}
