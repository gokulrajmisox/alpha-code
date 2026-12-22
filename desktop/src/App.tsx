import { useEffect, useState } from "react";
import { DesktopCompanionApp } from "./components/companion/DesktopCompanionApp";
import { FloatingCommandBar } from "./components/shell/FloatingCommandBar";
import { VisionHudOverlay } from "./components/vision/VisionHudOverlay";
import { ConfirmDialog, ToastViewport } from "./components/shell/Overlays";
import { useAppStore } from "./lib/app-store";
import { ChatModelProvider } from "./lib/chat-model-store";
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
  const [standaloneCompanion, setStandaloneCompanion] = useState(
    () => typeof window !== "undefined" && window.location.hash === "#companion"
  );
  const [standaloneHud, setStandaloneHud] = useState(
    () => typeof window !== "undefined" && window.location.hash === "#vision-hud"
  );

  useEffect(() => {
    const sync = () => {
      const hash = window.location.hash;
      const isBar = hash === "#command-bar";
      const isComp = hash === "#companion";
      const isHud = hash === "#vision-hud";
      setStandaloneBar(isBar);
      setStandaloneCompanion(isComp);
      setStandaloneHud(isHud);
      if (isBar || isComp || isHud) {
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

  if (standaloneCompanion) {
    return <DesktopCompanionApp standalone defaultModel={settings?.default_model} />;
  }

  if (standaloneHud) {
    return <VisionHudOverlay />;
  }

  return (
    <PermissionsProvider>
      <ChatModelProvider>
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
      </ChatModelProvider>
    </PermissionsProvider>
  );
}
