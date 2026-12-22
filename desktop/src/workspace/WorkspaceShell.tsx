import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion, useReducedMotion } from "framer-motion";
import { X } from "lucide-react";
import { AlphaVisionWorkspace } from "../components/vision/AlphaVisionWorkspace";
import { useAppStore } from "../lib/app-store";
import { useDaemonStore } from "../lib/daemon-store";
import { useLayout } from "../lib/layout-store";
import { LeftWorkspaceRail } from "./LeftWorkspaceRail";
import { MainWorkspace } from "./MainWorkspace";
import { AgentsWorkspace } from "./modes/AgentsWorkspace";
import { GitHubWorkspace } from "./modes/GitHubWorkspace";
import { ProjectWorkspace } from "./modes/ProjectWorkspace";
import { WorkflowWorkspace } from "./modes/WorkflowWorkspace";
import { RightContextPanel } from "./RightContextPanel";
import { SessionHeader } from "./SessionHeader";

export function WorkspaceShell() {
  const { setCommandPaletteOpen, createNewChat, activeProjectId } = useAppStore();
  const daemon = useDaemonStore();
  const reduced = useReducedMotion();
  const {
    leftWidth,
    rightWidth,
    leftCollapsed,
    rightCollapsed,
    swappedSides,
    workspaceMode,
    setWorkspaceMode,
    setLeftWidth,
    setRightWidth,
    toggleLeftCollapsed,
    toggleRightCollapsed,
    setRightCollapsed,
    openSettings,
    closeSettings,
    settingsOpen,
  } = useLayout();

  const [dragging, setDragging] = useState<"left" | "right" | null>(null);
  const [viewportWidth, setViewportWidth] = useState(() =>
    typeof window !== "undefined" ? window.innerWidth : 1440
  );
  const [mobileSidebarOpen, setMobileSidebarOpen] = useState(false);

  useEffect(() => {
    const onResize = () => setViewportWidth(window.innerWidth);
    const onOpenVision = () => setWorkspaceMode("vision");
    window.addEventListener("resize", onResize);
    window.addEventListener("alpha-open-vision", onOpenVision);
    let unlisten: (() => void) | null = null;
    void listen("alpha://open-vision", onOpenVision)
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {});
    return () => {
      window.removeEventListener("resize", onResize);
      window.removeEventListener("alpha-open-vision", onOpenVision);
      unlisten?.();
    };
  }, [setWorkspaceMode]);

  const rightAsDrawer = viewportWidth < 1140;
  const leftAsDrawer = viewportWidth < 900;

  // Optional right panel stays hidden by default until user opens a file, diff, or panel toggle.

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      const mod = e.ctrlKey || e.metaKey;
      if (mod && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setCommandPaletteOpen(true);
      } else if (mod && e.key.toLowerCase() === "b") {
        e.preventDefault();
        if (leftAsDrawer) setMobileSidebarOpen((v) => !v);
        else toggleLeftCollapsed();
      } else if (mod && e.key.toLowerCase() === "i") {
        e.preventDefault();
        toggleRightCollapsed();
      } else if (mod && e.key.toLowerCase() === "n") {
        e.preventDefault();
        setWorkspaceMode("chat");
        if (daemon.daemonReady) {
          void daemon.attachSession({ autoStart: true });
        } else {
          void createNewChat({ projectId: activeProjectId });
        }
      } else if (mod && e.key === ",") {
        e.preventDefault();
        openSettings("appearance");
      } else if (e.key === "Escape") {
        if (settingsOpen) closeSettings();
        else if (mobileSidebarOpen) setMobileSidebarOpen(false);
        else if (rightAsDrawer && !rightCollapsed) setRightCollapsed(true);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    setCommandPaletteOpen,
    toggleLeftCollapsed,
    toggleRightCollapsed,
    setRightCollapsed,
    setWorkspaceMode,
    daemon,
    createNewChat,
    activeProjectId,
    openSettings,
    closeSettings,
    settingsOpen,
    leftAsDrawer,
    mobileSidebarOpen,
    rightAsDrawer,
    rightCollapsed,
  ]);

  const startResize = useCallback(
    (panel: "left" | "right", startX: number, initialWidth: number, growDirection: 1 | -1) => {
      setDragging(panel);
      const onMove = (ev: PointerEvent) => {
        const delta = (ev.clientX - startX) * growDirection;
        if (panel === "left") setLeftWidth(initialWidth + delta);
        else setRightWidth(initialWidth + delta);
      };
      const onUp = () => {
        setDragging(null);
        window.removeEventListener("pointermove", onMove);
        window.removeEventListener("pointerup", onUp);
      };
      window.addEventListener("pointermove", onMove);
      window.addEventListener("pointerup", onUp);
    },
    [setLeftWidth, setRightWidth]
  );

  const showInlineLeft = !leftAsDrawer && !leftCollapsed;
  const showInlineRight = !rightAsDrawer && !rightCollapsed;

  // Architectural CSS Grid column template
  const gridColumns = (() => {
    const leftTrack = showInlineLeft ? `${leftWidth}px auto` : "";
    const rightTrack = showInlineRight ? `auto ${rightWidth}px` : "";
    if (swappedSides) {
      return [rightTrack, "minmax(0, 1fr)", leftTrack].filter(Boolean).join(" ");
    }
    return [leftTrack, "minmax(0, 1fr)", rightTrack].filter(Boolean).join(" ");
  })();

  const railNode = showInlineLeft && (
    <div className="h-full min-h-0 overflow-hidden">
      <LeftWorkspaceRail onOpenCommandPalette={() => setCommandPaletteOpen(true)} />
    </div>
  );

  const rightNode = showInlineRight && (
    <div className="h-full min-h-0 overflow-hidden">
      <RightContextPanel />
    </div>
  );

  const leftHandle = showInlineLeft && (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label="Resize workspace sidebar"
      data-dragging={dragging === "left"}
      className="resize-handle"
      onPointerDown={(e) => startResize("left", e.clientX, leftWidth, swappedSides ? -1 : 1)}
    />
  );

  const rightHandle = showInlineRight && (
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label="Resize inspector panel"
      data-dragging={dragging === "right"}
      className="resize-handle"
      onPointerDown={(e) => startResize("right", e.clientX, rightWidth, swappedSides ? 1 : -1)}
    />
  );

  return (
    <div className="swiss-canvas relative h-screen w-screen overflow-hidden">
      <div
        className="relative z-10 grid h-full w-full min-w-0"
        style={{ gridTemplateColumns: gridColumns }}
      >
        {swappedSides ? (
          <>
            {rightNode}
            {rightHandle}
          </>
        ) : (
          <>
            {railNode}
            {leftHandle}
          </>
        )}

        <div className="flex h-full min-h-0 min-w-0 flex-col overflow-hidden">
          <SessionHeader
            compactNav={leftAsDrawer}
            onOpenMobileSidebar={() => setMobileSidebarOpen(true)}
          />

          <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
            {workspaceMode === "chat" && <MainWorkspace />}
            {workspaceMode === "swarm" && <AgentsWorkspace multiAgent />}
            {workspaceMode === "workflow" && <WorkflowWorkspace />}
            {workspaceMode === "github" && <GitHubWorkspace />}
            {workspaceMode === "project" && <ProjectWorkspace />}
            {workspaceMode === "vision" && (
              <div className="swiss-surface flex min-h-0 flex-1 flex-col overflow-hidden">
                <div className="flex h-11 shrink-0 items-center justify-between border-b border-[var(--border-subtle)] px-5">
                  <span className="type-eyebrow">Alpha Vision — Desktop Intelligence</span>
                  <button
                    type="button"
                    onClick={() => setWorkspaceMode("chat")}
                    className="btn-secondary btn-sm"
                  >
                    <X className="h-3.5 w-3.5" />
                    Return to Chat
                  </button>
                </div>
                <div className="min-h-0 flex-1 overflow-y-auto">
                  <AlphaVisionWorkspace />
                </div>
              </div>
            )}
          </div>
        </div>

        {swappedSides ? (
          <>
            {leftHandle}
            {railNode}
          </>
        ) : (
          <>
            {rightHandle}
            {rightNode}
          </>
        )}
      </div>

      {/* Narrow-viewport left sidebar drawer */}
      <AnimatePresence>
        {leftAsDrawer && mobileSidebarOpen && (
          <motion.div
            initial={reduced ? false : { opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={reduced ? undefined : { opacity: 0 }}
            transition={{ duration: 0.14 }}
            onMouseDown={(e) => {
              if (e.target === e.currentTarget) setMobileSidebarOpen(false);
            }}
            className="fixed inset-0 z-40 flex bg-black/35"
          >
            <motion.div
              initial={reduced ? false : { x: -24 }}
              animate={{ x: 0 }}
              exit={reduced ? undefined : { x: -24 }}
              transition={{ duration: 0.16, ease: [0.2, 0.8, 0.2, 1] }}
              className="h-full w-[min(290px,84vw)] border-r border-[var(--border-strong)]"
            >
              <LeftWorkspaceRail
                onOpenCommandPalette={() => {
                  setMobileSidebarOpen(false);
                  setCommandPaletteOpen(true);
                }}
                onCloseMobileDrawer={() => setMobileSidebarOpen(false)}
              />
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Narrow-viewport right inspector drawer */}
      <AnimatePresence>
        {rightAsDrawer && !rightCollapsed && (
          <motion.div
            initial={reduced ? false : { opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={reduced ? undefined : { opacity: 0 }}
            transition={{ duration: 0.14 }}
            onMouseDown={(e) => {
              if (e.target === e.currentTarget) setRightCollapsed(true);
            }}
            className="fixed inset-0 z-40 flex justify-end bg-black/35"
          >
            <motion.div
              initial={reduced ? false : { x: 24 }}
              animate={{ x: 0 }}
              exit={reduced ? undefined : { x: 24 }}
              transition={{ duration: 0.16, ease: [0.2, 0.8, 0.2, 1] }}
              className="h-full w-[min(390px,90vw)] border-l border-[var(--border-strong)]"
            >
              <RightContextPanel isDrawer />
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
