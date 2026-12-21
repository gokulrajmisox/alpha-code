import { useEffect, useState } from "react";
import { FloatingCommandBar } from "./components/shell/FloatingCommandBar";
import { ConfirmDialog, ToastViewport } from "./components/shell/Overlays";
import { useAppStore } from "./lib/app-store";
import { LayoutProvider } from "./lib/layout-store";
import { PermissionsProvider } from "./lib/permissions-store";
import { CommandPalette } from "./workspace/CommandPalette";
import { SettingsModal } from "./workspace/SettingsModal";
import { WorkspaceShell } from "./workspace/WorkspaceShell";

export default function App() {
  const { settings, commandBarOpen, setCommandBarOpen } = useAppStore();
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

  if (standaloneBar) {
    return <FloatingCommandBar standalone defaultModel={settings?.default_model} />;
  }

  return (
    <PermissionsProvider>
      <LayoutProvider>
        <WorkspaceShell />
        <CommandPalette />
        <SettingsModal />
        <FloatingCommandBar
          open={commandBarOpen}
          onClose={() => setCommandBarOpen(false)}
          defaultModel={settings?.default_model}
        />
        <ConfirmDialog />
        <ToastViewport />
      </LayoutProvider>
    </PermissionsProvider>
  );
}
