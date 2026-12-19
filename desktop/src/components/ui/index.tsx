import React from "react";
import { cn } from "../../lib/utils";

export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger" | "icon";
export type ButtonSize = "sm" | "md" | "lg";

export interface ButtonProps extends React.ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: ButtonVariant;
  size?: ButtonSize;
}

export function Button({
  variant = "secondary",
  size = "md",
  className,
  type = "button",
  ...props
}: ButtonProps) {
  return (
    <button
      type={type}
      className={cn(
        "inline-flex items-center justify-center gap-1.5 rounded-[var(--radius-sm)] font-medium tracking-[-0.01em] transition-[background-color,border-color,color,transform] duration-150 active:scale-[0.98] disabled:pointer-events-none disabled:opacity-45 cursor-pointer whitespace-nowrap select-none",
        variant === "primary" &&
          "bg-[var(--accent)] text-[var(--accent-ink)] hover:bg-[var(--accent-hover)] border border-transparent disabled:bg-[var(--bg-active)] disabled:text-[var(--text-disabled)] disabled:border-[var(--border)]",
        variant === "secondary" &&
          "bg-[var(--bg-elevated)] text-[var(--text-primary)] hover:bg-[var(--bg-active)] border border-[var(--border)] disabled:text-[var(--text-disabled)]",
        variant === "ghost" &&
          "bg-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] border border-transparent disabled:text-[var(--text-disabled)]",
        variant === "icon" &&
          "bg-transparent text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-hover)] border border-transparent p-0 shrink-0",
        variant === "danger" &&
          "bg-transparent text-[var(--text-primary)] hover:bg-[var(--error)] hover:text-[var(--error-ink)] hover:border-transparent border border-[var(--error-border)] disabled:text-[var(--text-disabled)] disabled:border-[var(--border)]",
        variant !== "icon" && size === "sm" && "h-7 px-2.5 text-[12px]",
        variant !== "icon" && size === "md" && "h-8 px-3 text-[13px]",
        variant !== "icon" && size === "lg" && "h-9 px-4 text-[13.5px]",
        variant === "icon" && size === "sm" && "h-7 w-7",
        variant === "icon" && size === "md" && "h-8 w-8",
        variant === "icon" && size === "lg" && "h-9 w-9",
        className
      )}
      {...props}
    />
  );
}

export type BadgeTone = "neutral" | "accent" | "success" | "warning" | "error";

export function StatusBadge({
  tone = "neutral",
  dot = true,
  children,
  className,
}: {
  tone?: BadgeTone;
  dot?: boolean;
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <span
      className={cn(
        "inline-flex items-center gap-1.5 font-mono text-[11px] font-normal tracking-[0.01em] text-[var(--text-secondary)] whitespace-nowrap",
        className
      )}
    >
      {dot && (
        <span
          aria-hidden="true"
          className={cn(
            "h-[5px] w-[5px] rounded-full",
            tone === "neutral" && "bg-[var(--text-tertiary)]",
            tone === "accent" && "bg-[var(--accent)]",
            tone === "success" && "bg-[var(--success)]",
            tone === "warning" && "bg-[var(--warning)]",
            tone === "error" && "bg-[var(--error)]"
          )}
        />
      )}
      {children}
    </span>
  );
}

export function Panel({
  className,
  children,
  ...props
}: React.HTMLAttributes<HTMLDivElement>) {
  return (
    <div
      className={cn(
        "rounded-[var(--radius-md)] border border-[var(--border-subtle)] bg-[var(--bg-surface)]",
        className
      )}
      {...props}
    >
      {children}
    </div>
  );
}

export function PageHeader({
  eyebrow,
  title,
  description,
  actions,
}: {
  eyebrow?: string;
  title: string;
  description?: string;
  actions?: React.ReactNode;
}) {
  return (
    <header className="flex flex-wrap items-end justify-between gap-4 border-b border-[var(--border-subtle)] pb-6 mb-7">
      <div className="min-w-0">
        {eyebrow && (
          <p className="type-eyebrow mb-2">
            {eyebrow}
          </p>
        )}
        <h1 className="type-page">
          {title}
        </h1>
        {description && (
          <p className="mt-2 max-w-[60ch] text-[13.5px] leading-[1.52] text-[var(--text-secondary)]">
            {description}
          </p>
        )}
      </div>
      {actions && <div className="flex items-center gap-2 shrink-0">{actions}</div>}
    </header>
  );
}

export function EmptyState({
  icon,
  title,
  description,
  action,
  className,
}: {
  icon: React.ReactNode;
  title: string;
  description: string;
  action?: React.ReactNode;
  className?: string;
}) {
  return (
    <div
      className={cn(
        "flex flex-col items-start justify-center border-y border-[var(--border-subtle)] py-12 text-left",
        className
      )}
    >
      <div className="mb-3 flex h-8 w-8 items-center justify-center rounded-[var(--radius-xs)] border border-[var(--border)] bg-[var(--bg-surface)] text-[var(--text-secondary)]">
        {icon}
      </div>
      <h3 className="text-[15px] font-medium tracking-[-0.015em] text-[var(--text-primary)]">{title}</h3>
      <p className="mt-1 max-w-[52ch] text-[13px] leading-[1.5] text-[var(--text-secondary)]">{description}</p>
      {action && <div className="mt-4">{action}</div>}
    </div>
  );
}

export function Skeleton({ className }: { className?: string }) {
  return <div aria-hidden="true" className={cn("alpha-skeleton", className)} />;
}

export function ToggleSwitch({
  checked,
  onChange,
  label,
  description,
  disabled,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  label: string;
  description?: string;
  disabled?: boolean;
}) {
  return (
    <label className={cn("flex items-start justify-between gap-4 py-2", disabled && "opacity-50")}>
      <span className="min-w-0">
        <span className="block text-[13.5px] font-medium text-[var(--text-primary)]">{label}</span>
        {description && (
          <span className="mt-0.5 block text-[12.5px] text-[var(--text-secondary)]">
            {description}
          </span>
        )}
      </span>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        aria-label={label}
        disabled={disabled}
        onClick={() => onChange(!checked)}
        className={cn(
          "relative mt-0.5 inline-flex h-5 w-9 shrink-0 items-center rounded-full border transition-colors cursor-pointer",
          checked
            ? "border-[var(--accent)] bg-[var(--accent)]"
            : "border-[var(--border-strong)] bg-[var(--bg-elevated)]"
        )}
      >
        <span
          className={cn(
            "inline-block h-3.5 w-3.5 rounded-full transition-transform duration-150",
            checked
              ? "translate-x-[18px] bg-[var(--accent-ink)]"
              : "translate-x-[2px] bg-[var(--text-secondary)]"
          )}
        />
      </button>
    </label>
  );
}

export function Kbd({ children, className }: { children: React.ReactNode; className?: string }) {
  return (
    <kbd
      className={cn(
        "inline-flex min-w-[18px] items-center justify-center rounded-[4px] border border-[var(--border)] bg-[var(--bg-surface)] px-1.5 py-[1px] font-mono text-[10px] font-normal text-[var(--text-secondary)]",
        className
      )}
    >
      {children}
    </kbd>
  );
}

export function ProgressBar({ value, tone = "accent" }: { value: number; tone?: BadgeTone }) {
  const pct = Math.max(0, Math.min(100, value));
  return (
    <div
      className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-active)]"
      role="progressbar"
      aria-valuenow={pct}
      aria-valuemin={0}
      aria-valuemax={100}
    >
      <div
        className={cn(
          "h-full rounded-full transition-all duration-300",
          tone === "accent" && "bg-[var(--accent)]",
          tone === "success" && "bg-[var(--accent)]",
          tone === "warning" && "bg-[var(--warning)]",
          tone === "error" && "bg-[var(--error)]",
          tone === "neutral" && "bg-[var(--text-secondary)]"
        )}
        style={{ width: `${pct}%` }}
      />
    </div>
  );
}

export function Input({
  className,
  ...props
}: React.InputHTMLAttributes<HTMLInputElement>) {
  return (
    <input
      className={cn(
        "h-8 w-full rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-input)] px-2.5 text-[13px] font-normal text-[var(--text-primary)] placeholder:text-[var(--text-tertiary)] transition-colors hover:border-[var(--border-strong)] focus:border-[var(--accent)]",
        className
      )}
      style={{ backgroundColor: "var(--bg-input)", color: "var(--text-primary)" }}
      {...props}
    />
  );
}

export function Select({
  className,
  style,
  children,
  ...props
}: React.SelectHTMLAttributes<HTMLSelectElement>) {
  return (
    <select
      className={cn(
        "h-8 appearance-none rounded-[var(--radius-sm)] border border-[var(--border)] bg-[var(--bg-input)] pl-2.5 pr-7 text-[12.5px] font-normal text-[var(--text-body)] transition-colors hover:border-[var(--border-strong)] focus:border-[var(--accent)] cursor-pointer",
        className
      )}
      style={{
        appearance: "none",
        WebkitAppearance: "none",
        MozAppearance: "none",
        backgroundImage:
          "url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='12' height='12' viewBox='0 0 24 24' fill='none' stroke='%23888C94' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m6 9 6 6 6-6'/%3E%3C/svg%3E\")",
        backgroundRepeat: "no-repeat",
        backgroundPosition: "right 0.55rem center",
        backgroundSize: "11px 11px",
        ...style,
      }}
      {...props}
    >
      {children}
    </select>
  );
}
