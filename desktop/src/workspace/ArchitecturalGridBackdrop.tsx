import { useTheme } from "../lib/theme";

/**
 * Swiss Editorial architectural column grid lines inspired by TEAM TDA.
 * Pure CSS Grid 1px vertical hairlines — zero blur, zero canvas, zero constant animation.
 */
export function ArchitecturalGridBackdrop() {
  const { palette } = useTheme();

  if (!palette.gridLines) return null;

  return (
    <div
      aria-hidden="true"
      className="pointer-events-none fixed inset-0 z-0 grid grid-cols-4 md:grid-cols-6"
    >
      {Array.from({ length: 6 }).map((_, idx) => (
        <div
          key={idx}
          className={
            idx >= 4
              ? "hidden h-full border-r border-[var(--grid-line)] md:block"
              : "h-full border-r border-[var(--grid-line)]"
          }
        />
      ))}
    </div>
  );
}
