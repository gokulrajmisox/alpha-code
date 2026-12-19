import { lazy, Suspense } from "react";
import { AppShell } from "./components/shell/AppShell";
import { CommandPalette } from "./components/shell/CommandPalette";
import { ConfirmDialog, ToastViewport } from "./components/shell/Overlays";
import { OnboardingModal } from "./onboarding/OnboardingModal";
import { useAppStore } from "./lib/app-store";
import { Skeleton } from "./components/ui";

const HomePage = lazy(() => import("./pages/HomePage"));
const ProjectsPage = lazy(() => import("./pages/ProjectsPage"));
const WorkspacePage = lazy(() => import("./pages/WorkspacePage"));
const AgentsPage = lazy(() => import("./pages/AgentsPage"));
const VisionPage = lazy(() => import("./pages/VisionPage"));
const ActivityPage = lazy(() => import("./pages/ActivityPage"));
const SettingsPage = lazy(() => import("./pages/SettingsPage"));

function PageFallback() {
  return (
    <div className="mx-auto max-w-6xl space-y-4 p-8">
      <Skeleton className="h-8 w-56" />
      <Skeleton className="h-4 w-80" />
      <div className="grid grid-cols-1 gap-4 pt-4 md:grid-cols-3">
        <Skeleton className="h-28 w-full" />
        <Skeleton className="h-28 w-full" />
        <Skeleton className="h-28 w-full" />
      </div>
    </div>
  );
}

export default function App() {
  const { route } = useAppStore();

  return (
    <>
      <AppShell>
        <Suspense fallback={<PageFallback />}>
          {route === "home" && <HomePage />}
          {route === "projects" && <ProjectsPage />}
          {route === "workspace" && <WorkspacePage />}
          {route === "agents" && <AgentsPage />}
          {route === "vision" && <VisionPage />}
          {route === "activity" && <ActivityPage />}
          {route === "settings" && <SettingsPage />}
        </Suspense>
      </AppShell>
      <CommandPalette />
      <OnboardingModal />
      <ConfirmDialog />
      <ToastViewport />
    </>
  );
}
