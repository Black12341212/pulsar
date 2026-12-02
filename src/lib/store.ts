import { startTransition } from "react";
import { create } from "zustand";
import { api, isTauri, subscribeChat, subscribeEngine } from "./api";
import { applyAppearance } from "./appearance";
import type {
  AppInfo,
  ChatMessage,
  ChatMode,
  ChatOutcome,
  EngineStatus,
  LibraryPage,
  LibraryStats,
  PipelineEvent,
  Session,
  Settings,
  Source,
} from "./types";

type View = "chat" | "library";

interface Toast {
  id: number;
  message: string;
  kind: "info" | "error" | "success";
}

interface Generating {
  requestId: string;
  sessionId: string;
  messageId: string;
  startedAt: number;
}

interface State {
  booted: boolean;
  loading: boolean;
  sessions: Session[];
  activeId: string | null;
  messages: Record<string, ChatMessage[]>;
  engine: EngineStatus | null;
  settings: Settings | null;
  appInfo: AppInfo | null;
  view: View;
  mode: ChatMode;
  sourcesOpen: boolean;
  settingsOpen: boolean;
  mobileSidebar: boolean;
  generating: Generating | null;
  livePipeline: PipelineEvent[];
  liveSources: Source[];
  toast: Toast | null;
  library: LibraryPage[];
  libraryStats: LibraryStats | null;
  libraryQuery: string;

  boot: () => Promise<void>;
  refreshSessions: () => Promise<void>;
  refreshEngine: () => Promise<void>;
  startEngine: () => Promise<void>;
  stopEngine: () => Promise<void>;
  restartEngine: () => Promise<void>;
  newSession: () => Promise<void>;
  openSession: (id: string) => Promise<void>;
  renameSession: (id: string, title: string) => Promise<void>;
  deleteSession: (id: string) => Promise<void>;
  send: (text: string, mode: ChatMode) => Promise<void>;
  cancel: () => Promise<void>;
  setSourcesOpen: (open: boolean) => void;
  setSettingsOpen: (open: boolean) => void;
  setView: (view: View) => void;
  setMode: (mode: ChatMode) => void;
  setMobileSidebar: (open: boolean) => void;
  saveSettings: (settings: Settings) => Promise<void>;
  loadLibrary: (query?: string) => Promise<void>;
  showToast: (message: string, kind?: Toast["kind"]) => void;
  clearToast: () => void;
}

let tokenBuffer = "";
let tokenTimer: number | null = null;
let unsubscribeChat: (() => void) | null = null;
let toastTimer: number | null = null;

function updateMessage(
  messages: Record<string, ChatMessage[]>,
  sessionId: string,
  messageId: string,
  patch: (m: ChatMessage) => ChatMessage,
): Record<string, ChatMessage[]> {
  const list = messages[sessionId];
  if (!list) return messages;
  return {
    ...messages,
    [sessionId]: list.map((m) => (m.id === messageId ? patch(m) : m)),
  };
}

export const useStore = create<State>((set, get) => ({
  booted: false,
  loading: true,
  sessions: [],
  activeId: null,
  messages: {},
  engine: null,
  settings: null,
  appInfo: null,
  view: "chat",
  mode: "search",
  sourcesOpen: false,
  settingsOpen: false,
  mobileSidebar: false,
  generating: null,
  livePipeline: [],
  liveSources: [],
  toast: null,
  library: [],
  libraryStats: null,
  libraryQuery: "",

  boot: async () => {
    set({ loading: true });
    try {
      const [appInfo, settings, engine, sessions, libraryStats] = await Promise.all([
        api.appInfo(),
        api.getSettings(),
        api.engineStatus(),
        api.listSessions(),
        api.libraryStats().catch(() => null),
      ]);
      set({ appInfo, settings, engine, sessions, libraryStats, booted: true, loading: false });
      applyAppearance(settings);

      if (isTauri) {
        subscribeEngine((status) => set({ engine: status })).catch(() => {});
        if (engine.state !== "ready" && engine.state !== "starting") {
          api.engineStart().then((s) => set({ engine: s })).catch(() => {});
        }
      }
      if (sessions.length > 0) {
        await get().openSession(sessions[0].id);
      }
    } catch (e) {
      set({ loading: false, booted: true });
      get().showToast(`Не удалось запустить Pulsar: ${String(e)}`, "error");
    }
  },

  refreshSessions: async () => {
    try {
      set({ sessions: await api.listSessions() });
    } catch {
      /* non-fatal */
    }
  },

  refreshEngine: async () => {
    try {
      set({ engine: await api.engineStatus() });
    } catch {
      /* non-fatal */
    }
  },

  startEngine: async () => {
    try {
      set({ engine: await api.engineStart() });
    } catch (e) {
      get().showToast(String(e), "error");
    }
  },

  stopEngine: async () => {
    try {
      set({ engine: await api.engineStop() });
    } catch (e) {
      get().showToast(String(e), "error");
    }
  },

  restartEngine: async () => {
    try {
      set({ engine: await api.engineRestart() });
      get().showToast("Движок перезапускается", "info");
    } catch (e) {
      get().showToast(String(e), "error");
    }
  },

  newSession: async () => {
    set({ view: "chat", activeId: null, liveSources: [], livePipeline: [], sourcesOpen: false, mobileSidebar: false });
    if (!isTauri) {
      const s = await api.createSession();
      set((st) => ({
        sessions: [s, ...st.sessions],
        activeId: s.id,
        messages: { ...st.messages, [s.id]: [] },
      }));
    }
  },

  openSession: async (id) => {
    set({ activeId: id, view: "chat", mobileSidebar: false });
    if (!get().messages[id]) {
      try {
        const messages = await api.getMessages(id);
        set((st) => ({ messages: { ...st.messages, [id]: messages } }));
        const last = messages.filter((m) => m.role === "assistant").at(-1);
        if (last?.meta?.sources?.length) {
          set({ sourcesOpen: window.innerWidth >= 1200 });
        }
      } catch (e) {
        get().showToast(String(e), "error");
      }
    }
  },

  renameSession: async (id, title) => {
    try {
      const updated = await api.renameSession(id, title);
      set((st) => ({
        sessions: st.sessions.map((s) => (s.id === id ? updated : s)),
      }));
    } catch (e) {
      get().showToast(String(e), "error");
    }
  },

  deleteSession: async (id) => {
    try {
      await api.deleteSession(id);
      set((st) => {
        const sessions = st.sessions.filter((s) => s.id !== id);
        const messages = { ...st.messages };
        delete messages[id];
        return {
          sessions,
          messages,
          activeId: st.activeId === id ? (sessions[0]?.id ?? null) : st.activeId,
        };
      });
      const active = get().activeId;
      if (active) await get().openSession(active);
    } catch (e) {
      get().showToast(String(e), "error");
    }
  },

  send: async (text, mode) => {
    const trimmed = text.trim();
    if (!trimmed || get().generating) return;

    let sessionId = get().activeId;
    if (!sessionId) {
      try {
        const s = await api.createSession(trimmed.slice(0, 64));
        sessionId = s.id;
        set((st) => ({
          sessions: [s, ...st.sessions],
          activeId: s.id,
          messages: { ...st.messages, [s.id]: [] },
        }));
      } catch (e) {
        get().showToast(String(e), "error");
        return;
      }
    }

    const requestId =
      typeof crypto !== "undefined" && "randomUUID" in crypto
        ? crypto.randomUUID()
        : `req-${Date.now()}-${Math.random().toString(16).slice(2)}`;
    const now = Date.now();
    const userMsg: ChatMessage = {
      id: `local-user-${requestId}`,
      session_id: sessionId,
      role: "user",
      content: trimmed,
      created_at: now,
    };
    const botMsg: ChatMessage = {
      id: `pending-${requestId}`,
      session_id: sessionId,
      role: "assistant",
      content: "",
      created_at: now + 1,
      meta: {
        mode,
        sources: [],
        pipeline: [],
        queries: [],
      },
    };

    set((st) => ({
      messages: {
        ...st.messages,
        [sessionId!]: [...(st.messages[sessionId!] ?? []), userMsg, botMsg],
      },
      generating: { requestId, sessionId, messageId: botMsg.id, startedAt: now },
      livePipeline: [],
      liveSources: [],
      sourcesOpen: false,
      view: "chat",
    }));

    const flush = () => {
      if (tokenTimer !== null) {
        cancelAnimationFrame(tokenTimer);
        tokenTimer = null;
      }
      if (!tokenBuffer) return;
      const delta = tokenBuffer;
      tokenBuffer = "";
      startTransition(() => {
        set((st) => ({
          messages: updateMessage(st.messages, sessionId!, botMsg.id, (m) => ({
            ...m,
            content: m.content + delta,
          })),
        }));
      });
    };

    const handlers = {
      onPipeline: (event: PipelineEvent & { request_id: string }) => {
        set((st) => ({
          livePipeline: [...st.livePipeline, event],
          messages: updateMessage(st.messages, sessionId!, botMsg.id, (m) => ({
            ...m,
            meta: { ...m.meta, pipeline: [...(m.meta?.pipeline ?? []), event] },
          })),
        }));
      },
      onSources: (sources: Source[]) => {
        const shouldOpen = window.innerWidth >= 1220;
        set((st) => ({
          liveSources: sources,
          sourcesOpen: st.sourcesOpen || shouldOpen,
          messages: updateMessage(st.messages, sessionId!, botMsg.id, (m) => ({
            ...m,
            meta: { ...m.meta, sources },
          })),
        }));
      },
      onToken: (delta: string) => {
        tokenBuffer += delta;
        if (tokenTimer === null) tokenTimer = window.requestAnimationFrame(flush);
      },
      onDone: (outcome: ChatOutcome) => {
        flush();
        set((st) => ({
          generating: null,
          messages: updateMessage(st.messages, sessionId!, botMsg.id, (m) => ({
            ...m,
            id: outcome.message_id || m.id,
            content: outcome.content || m.content,
            meta: outcome.meta ?? m.meta,
          })),
        }));
        unsubscribeChat?.();
        unsubscribeChat = null;
        // Refresh the sidebar in the background; the final answer is already shown.
        void get()
          .refreshSessions()
          .catch(() => {});
      },
      onError: (message: string) => {
        flush();
        set((st) => ({
          generating: null,
          messages: updateMessage(st.messages, sessionId!, botMsg.id, (m) => ({
            ...m,
            content: m.content || "",
            meta: { ...m.meta, error: message },
          })),
        }));
        get().showToast(message, "error");
        unsubscribeChat?.();
        unsubscribeChat = null;
      },
    };

    try {
      if (isTauri) {
        unsubscribeChat = await subscribeChat(requestId, handlers);
        await api.sendChat({
          session_id: sessionId,
          text: trimmed,
          mode,
          search: mode !== "answer",
          request_id: requestId,
        });
      } else {
        await api.sendChat({
          session_id: sessionId,
          text: trimmed,
          mode,
          search: mode !== "answer",
          request_id: requestId,
        });
        unsubscribeChat = await subscribeChat(requestId, handlers);
      }
    } catch (e) {
      set({ generating: null });
      get().showToast(String(e), "error");
    }
  },

  cancel: async () => {
    const gen = get().generating;
    if (!gen) return;
    try {
      await api.cancelChat(gen.requestId);
    } catch {
      /* ignore */
    }
    unsubscribeChat?.();
    unsubscribeChat = null;
    if (tokenTimer !== null) cancelAnimationFrame(tokenTimer);
    tokenBuffer = "";
    set({ generating: null });
  },

  setSourcesOpen: (open) => set({ sourcesOpen: open }),
  setSettingsOpen: (open) => set({ settingsOpen: open }),
  setView: (view) => {
    set({ view, mobileSidebar: false });
    if (view === "library") get().loadLibrary();
  },
  setMode: (mode) => set({ mode }),
  setMobileSidebar: (open) => set({ mobileSidebar: open }),

  saveSettings: async (settings) => {
    try {
      const saved = await api.saveSettings(settings);
      set({ settings: saved, settingsOpen: false });
      applyAppearance(saved);
      get().showToast("Настройки сохранены", "success");
      await get().refreshEngine();
    } catch (e) {
      get().showToast(String(e), "error");
    }
  },

  loadLibrary: async (query = "") => {
    try {
      const [library, libraryStats] = await Promise.all([
        api.librarySearch(query, 50),
        api.libraryStats(),
      ]);
      set({ library, libraryStats, libraryQuery: query });
    } catch (e) {
      get().showToast(String(e), "error");
    }
  },

  showToast: (message, kind = "info") => {
    if (toastTimer) clearTimeout(toastTimer);
    const id = Date.now();
    set({ toast: { id, message, kind } });
    toastTimer = window.setTimeout(() => {
      if (get().toast?.id === id) set({ toast: null });
    }, 4200);
  },
  clearToast: () => set({ toast: null }),
}));
