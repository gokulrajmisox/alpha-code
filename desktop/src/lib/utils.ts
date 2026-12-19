import { clsx, type ClassValue } from "clsx";
import { twMerge } from "tailwind-merge";
import type { AgentStatus, ProjectStatus } from "./types";

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

export function friendlyProjectStatus(status: ProjectStatus): {
  label: string;
  tone: "neutral" | "accent" | "success" | "warning" | "error";
} {
  switch (status) {
    case "working":
      return { label: "Agents are working", tone: "accent" };
    case "review":
      return { label: "Ready for review", tone: "success" };
    case "error":
      return { label: "Needs attention", tone: "error" };
    case "archived":
      return { label: "Archived", tone: "neutral" };
    case "idle":
    default:
      return { label: "Ready", tone: "neutral" };
  }
}

export function friendlyAgentStatus(status: AgentStatus): {
  label: string;
  tone: "neutral" | "accent" | "success" | "warning" | "error";
} {
  switch (status) {
    case "working":
      return { label: "Agents are working", tone: "accent" };
    case "waiting_approval":
      return { label: "Waiting for approval", tone: "warning" };
    case "paused":
      return { label: "Paused", tone: "warning" };
    case "completed":
      return { label: "Ready for review", tone: "success" };
    case "failed":
      return { label: "Could not complete this task", tone: "error" };
    case "stopped":
      return { label: "Stopped", tone: "neutral" };
    case "idle":
    default:
      return { label: "Standing by", tone: "neutral" };
  }
}

export function friendlyVisionState(state: string): {
  label: string;
  tone: "neutral" | "accent" | "success" | "warning" | "error";
} {
  const s = state.toUpperCase();
  if (s === "OBSERVING") return { label: "Looking at your screen", tone: "accent" };
  if (s === "EXECUTING") return { label: "Performing an action", tone: "accent" };
  if (s === "VERIFYING") return { label: "Checking the result", tone: "success" };
  if (s === "REVIEWING") return { label: "Waiting for approval", tone: "warning" };
  if (s === "PAUSED") return { label: "Paused — you have control", tone: "warning" };
  if (s === "STOPPED") return { label: "Emergency stop active", tone: "error" };
  if (s === "FAILED") return { label: "Could not complete this action", tone: "error" };
  if (s === "DISCONNECTED" || s === "OFFLINE") return { label: "Not connected", tone: "neutral" };
  return { label: "Ready", tone: "neutral" };
}

export function formatRelativeTime(iso: string | null | undefined): string {
  if (!iso) return "No recent activity";
  const ts = Date.parse(iso);
  if (Number.isNaN(ts)) return iso;
  const diffSec = Math.max(0, Math.floor((Date.now() - ts) / 1000));
  if (diffSec < 60) return "Just now";
  const min = Math.floor(diffSec / 60);
  if (min < 60) return `${min}m ago`;
  const hrs = Math.floor(min / 60);
  if (hrs < 24) return `${hrs}h ago`;
  const days = Math.floor(hrs / 24);
  if (days < 30) return `${days}d ago`;
  return new Date(ts).toLocaleDateString();
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export function formatNumber(value: number): string {
  return new Intl.NumberFormat().format(value);
}
