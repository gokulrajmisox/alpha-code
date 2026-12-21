import React, { createContext, useCallback, useContext, useEffect, useMemo, useState } from "react";
import { alphaIpc, isTauriRuntime } from "./ipc";
import type { PerChatModelSelection } from "./types";

const STORAGE_KEY = "alpha-desktop-chat-models-v1";
export const DRAFT_CHAT_KEY = "__new_draft__";

interface ChatModelContextValue {
  modelsByChat: Record<string, PerChatModelSelection>;
  /** Get the stored selection for a specific chat ID (returns null if never explicitly set). */
  getChatModel: (chatId: string | null | undefined) => PerChatModelSelection | null;
  /** Update ONLY the given chat ID's model selection. Never alters other chats or global defaults. */
  setChatModel: (
    chatId: string,
    selection: Omit<PerChatModelSelection, "updated_at"> & { updated_at?: string }
  ) => Promise<PerChatModelSelection>;
  /** Copy a draft selection onto a newly created chat ID and clear the draft slot. */
  bindDraftToChat: (newChatId: string, fallback?: PerChatModelSelection | null) => Promise<void>;
  /** Remove stored model selection when a chat is deleted. */
  removeChatModel: (chatId: string) => Promise<void>;
}

const ChatModelContext = createContext<ChatModelContextValue | null>(null);

function loadLocalMap(): Record<string, PerChatModelSelection> {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" ? parsed : {};
  } catch {
    return {};
  }
}

function saveLocalMap(map: Record<string, PerChatModelSelection>) {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(map));
  } catch {
    // ignore storage quota errors
  }
}

export function ChatModelProvider({ children }: { children: React.ReactNode }) {
  const [modelsByChat, setModelsByChat] = useState<Record<string, PerChatModelSelection>>(loadLocalMap);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let alive = true;
    void alphaIpc
      .getChatModels()
      .then((remote) => {
        if (!alive || !remote || typeof remote !== "object") return;
        setModelsByChat((prev) => {
          // Merge keeping the newest updated_at entry per chat ID.
          const merged: Record<string, PerChatModelSelection> = { ...prev };
          for (const [id, rec] of Object.entries(remote)) {
            const existing = merged[id];
            if (!existing || (rec.updated_at && rec.updated_at >= (existing.updated_at || ""))) {
              merged[id] = rec;
            }
          }
          saveLocalMap(merged);
          return merged;
        });
      })
      .catch(() => {
        // fallback cleanly to localStorage map
      });
    return () => {
      alive = false;
    };
  }, []);

  const getChatModel = useCallback(
    (chatId: string | null | undefined): PerChatModelSelection | null => {
      const key = (chatId || "").trim();
      if (!key) return modelsByChat[DRAFT_CHAT_KEY] ?? null;
      return modelsByChat[key] ?? null;
    },
    [modelsByChat]
  );

  const setChatModel = useCallback(
    async (
      chatId: string,
      selection: Omit<PerChatModelSelection, "updated_at"> & { updated_at?: string }
    ): Promise<PerChatModelSelection> => {
      const key = chatId.trim() || DRAFT_CHAT_KEY;
      const entry: PerChatModelSelection = {
        ...selection,
        updated_at: selection.updated_at || new Date().toISOString(),
      };
      setModelsByChat((prev) => {
        const next = { ...prev, [key]: entry };
        saveLocalMap(next);
        return next;
      });
      if (isTauriRuntime() && key !== DRAFT_CHAT_KEY) {
        try {
          await alphaIpc.setChatModel(key, entry);
        } catch {
          // localStorage still preserves the per-chat choice
        }
      }
      return entry;
    },
    []
  );

  const bindDraftToChat = useCallback(
    async (newChatId: string, fallback?: PerChatModelSelection | null) => {
      const key = newChatId.trim();
      if (!key) return;
      const draft = modelsByChat[DRAFT_CHAT_KEY] ?? fallback ?? null;
      if (!draft) return;
      const entry: PerChatModelSelection = {
        ...draft,
        updated_at: new Date().toISOString(),
      };
      setModelsByChat((prev) => {
        const next = { ...prev, [key]: entry };
        delete next[DRAFT_CHAT_KEY];
        saveLocalMap(next);
        return next;
      });
      if (isTauriRuntime()) {
        try {
          await alphaIpc.setChatModel(key, entry);
        } catch {
          // ignore persistence error
        }
      }
    },
    [modelsByChat]
  );

  const removeChatModel = useCallback(async (chatId: string) => {
    const key = chatId.trim();
    if (!key) return;
    setModelsByChat((prev) => {
      if (!(key in prev)) return prev;
      const next = { ...prev };
      delete next[key];
      saveLocalMap(next);
      return next;
    });
    if (isTauriRuntime()) {
      void alphaIpc.removeChatModel(key).catch(() => {});
    }
  }, []);

  const value = useMemo<ChatModelContextValue>(
    () => ({
      modelsByChat,
      getChatModel,
      setChatModel,
      bindDraftToChat,
      removeChatModel,
    }),
    [modelsByChat, getChatModel, setChatModel, bindDraftToChat, removeChatModel]
  );

  return <ChatModelContext.Provider value={value}>{children}</ChatModelContext.Provider>;
}

export function useChatModels(): ChatModelContextValue {
  const ctx = useContext(ChatModelContext);
  if (!ctx) {
    throw new Error("useChatModels must be used within <ChatModelProvider>");
  }
  return ctx;
}
