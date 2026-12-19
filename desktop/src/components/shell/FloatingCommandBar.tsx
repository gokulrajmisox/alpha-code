import { useCallback, useEffect, useState } from "react";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { alphaIpc, isTauriRuntime } from "../../lib/ipc";
import type { JarvisSnapshot } from "../../lib/types";
import { JarvisCircle } from "../vision/JarvisCircle";
import { JarvisPanel } from "../vision/JarvisPanel";

interface FloatingCommandBarProps {
  standalone?: boolean;
  open?: boolean;
  onClose?: () => void;
  onExpandToDesktop?: () => void;
  defaultModel?: string;
}

/**
 * Hosts the persistent floating circular ALPHA assistant (`#command-bar` native transparent window)
 * and expands seamlessly into the compact unified Voice + Text `JarvisPanel`.
 */
export function FloatingCommandBar({
  standalone = false,
  open = true,
  onClose,
  onExpandToDesktop,
  defaultModel,
}: FloatingCommandBarProps) {
  const [expanded, setExpanded] = useState(false);
  const [snap, setSnap] = useState<JarvisSnapshot | null>(null);
  const [micLevel, setMicLevel] = useState(0);

  const toggleExpand = useCallback(
    async (next: boolean) => {
      setExpanded(next);
      if (standalone && isTauriRuntime()) {
        await alphaIpc.setCommandBarExpanded(next).catch(() => {});
      }
    },
    [standalone]
  );

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let active = true;
    void alphaIpc.jarvisGetState().then((s) => {
      if (active && s) setSnap(s);
    }).catch(() => {});

    const unlisteners: (() => void)[] = [];
    void listen<JarvisSnapshot>("alpha://jarvis-event", (ev) => {
      if (active && ev.payload) setSnap(ev.payload);
    }).then((fn) => unlisteners.push(fn));

    void listen<{ level?: number }>("alpha://voice-event", (ev) => {
      if (active && typeof ev.payload?.level === "number") setMicLevel(ev.payload.level);
    }).then((fn) => unlisteners.push(fn));

    void listen<{ expanded?: boolean }>("alpha://command-bar-expanded", (ev) => {
      if (active && typeof ev.payload?.expanded === "boolean") {
        setExpanded(ev.payload.expanded);
      }
    }).then((fn) => unlisteners.push(fn));

    void listen("alpha://voice-ptt-triggered", () => {
      if (active && standalone) {
        void toggleExpand(true);
      }
    }).then((fn) => unlisteners.push(fn));

    return () => {
      active = false;
      for (const fn of unlisteners) fn();
    };
  }, [standalone, toggleExpand]);

  const handleOpenMain = useCallback(async () => {
    if (standalone && isTauriRuntime()) {
      await emit("alpha://open-route", { route: "vision" }).catch(() => {});
      await getCurrentWindow().hide().catch(() => {});
      return;
    }
    onExpandToDesktop?.();
    onClose?.();
  }, [standalone, onExpandToDesktop, onClose]);

  if (!standalone && !open) return null;

  // Standalone native transparent window (`88x88` circle <-> `400x560` panel)
  if (standalone) {
    return (
      <div className="flex h-full w-full items-center justify-center bg-transparent">
        {!expanded ? (
          <JarvisCircle
            standalone
            state={snap?.state ?? "IDLE"}
            micLevel={micLevel}
            speaking={snap?.state === "SPEAKING"}
            expanded={false}
            onClick={() => void toggleExpand(true)}
          />
        ) : (
          <div className="h-full w-full p-1">
            <JarvisPanel
              standalone
              defaultModel={defaultModel}
              onMinimize={() => void toggleExpand(false)}
              onOpenApp={() => void handleOpenMain()}
            />
          </div>
        )}
      </div>
    );
  }

  // In-app fallback preview (anchored bottom-right when toggled without native popout)
  return (
    <div className="fixed bottom-6 right-6 z-[70] flex flex-col items-end gap-3">
      {expanded && (
        <div className="h-[520px] w-[390px] max-w-[calc(100vw-32px)] max-h-[calc(100vh-140px)] shadow-2xl">
          <JarvisPanel
            defaultModel={defaultModel}
            onMinimize={() => setExpanded(false)}
            onOpenApp={() => void handleOpenMain()}
          />
        </div>
      )}
      <JarvisCircle
        state={snap?.state ?? "IDLE"}
        micLevel={micLevel}
        speaking={snap?.state === "SPEAKING"}
        expanded={expanded}
        onClick={() => setExpanded((v) => !v)}
      />
    </div>
  );
}
