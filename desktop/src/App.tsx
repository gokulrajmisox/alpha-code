import { lazy, Suspense, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { motion, useReducedMotion } from "framer-motion";
import { AppShell } from "./components/shell/AppShell";
import { CommandPalette } from "./components/shell/CommandPalette";
import { FloatingCommandBar } from "./components/shell/FloatingCommandBar";
import { ConfirmDialog, ToastViewport } from "./components/shell/Overlays";
import { OnboardingModal } from "./onboarding/OnboardingModal";
import { useAppStore } from "./lib/app-store";
import { isTauriRuntime } from "./lib/ipc";
import type { AppRoute } from "./lib/types";
import { Skeleton } from "./components/ui";

const HomePage = lazy(() => import("./pages/HomePage"));
const ProjectsPage = lazy(() => import("./pages/ProjectsPage"));
const WorkspacePage = lazy(() => import("./pages/WorkspacePage"));
const AgentsPage = lazy(() => import("./pages/AgentsPage"));
const VisionPage = lazy(() => import("./pages/VisionPage"));
const MemoryPage = lazy(() => import("./pages/MemoryPage"));
const ProductPage = lazy(() => import("./pages/ProductPage"));
const ActivityPage = lazy(() => import("./pages/ActivityPage"));
const SettingsPage = lazy(() => import("./pages/SettingsPage"));

function PageFallback() {
  return (
    <div className="mx-auto max-w-[1040px] space-y-5 px-8 py-10">
      <Skeleton className="h-3 w-24" />
      <Skeleton className="h-8 w-56" />
      <div className="space-y-2 border-t border-[var(--border-subtle)] pt-6">
        <Skeleton className="h-12 w-full" />
        <Skeleton className="h-12 w-full" />
        <Skeleton className="h-12 w-full" />
      </div>
    </div>
  );
}

export default function App() {
  const { route, setRoute, settings, commandBarOpen, setCommandBarOpen } = useAppStore();
  const reduced = useReducedMotion();
  const [standaloneBar, setStandaloneBar] = useState(
    () => typeof window !== "undefined" && window.location.hash === "#command-bar"
  );

  useEffect(() => {
    const sync = () => {
      const isBar = window.location.hash === "#command-bar";
      setStandaloneBar(isBar);
      if (isBar) {
        document.documentElement.setAttribute("data-standalone-window", "true");
      } else {
        document.documentElement.removeAttribute("data-standalone-window");
      }
    };
    sync();
    window.addEventListener("hashchange", sync);
    return () => window.removeEventListener("hashchange", sync);
  }, []);

  useEffect(() => {
    if (standaloneBar || !isTauriRuntime()) return;
    let unlisten: (() => void) | null = null;
    void listen<{ route?: AppRoute }>("alpha://open-route", (ev) => {
      if (ev.payload?.route) setRoute(ev.payload.route);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [standaloneBar, setRoute]);

  if (standaloneBar) {
    return <FloatingCommandBar standalone defaultModel={settings?.default_model} />;
  }

  return (
    <>
      <AppShell>
        <Suspense fallback={<PageFallback />}>
          <motion.div
            key={route}
            initial={reduced ? false : { opacity: 0, y: 4 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
            className="h-full"
          >
            {route === "home" && <HomePage />}
            {route === "projects" && <ProjectsPage />}
            {route === "workspace" && <WorkspacePage />}
            {route === "agents" && <AgentsPage />}
            {route === "vision" && <VisionPage />}
            {route === "memory" && <MemoryPage />}
            {route === "product" && <ProductPage />}
            {route === "activity" && <ActivityPage />}
            {route === "settings" && <SettingsPage />}
          </motion.div>
        </Suspense>
      </AppShell>
      <FloatingCommandBar
        open={commandBarOpen}
        onClose={() => setCommandBarOpen(false)}
        onExpandToDesktop={() => setRoute("vision")}
        defaultModel={settings?.default_model}
      />
      <CommandPalette />
      <OnboardingModal />
      <ConfirmDialog />
      <ToastViewport />
    </>
  );
}
