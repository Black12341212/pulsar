import type {
  AppInfo,
  ChatMessage,
  ChatRequest,
  EngineStatus,
  LibraryPage,
  LibraryStats,
  ModelInfo,
  SearchResponse,
  Session,
  Settings,
  StreamHandlers,
} from "./types";

export const isTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type InvokeFn = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
type ListenFn = (
  event: string,
  handler: (event: { payload: unknown }) => void,
) => Promise<() => void>;

let invokeFn: InvokeFn | null = null;
let listenFn: ListenFn | null = null;

async function runtime() {
  if (!isTauri) throw new Error("Tauri runtime unavailable");
  if (!invokeFn || !listenFn) {
    const core = await import("@tauri-apps/api/core");
    const ev = await import("@tauri-apps/api/event");
    invokeFn = core.invoke as InvokeFn;
    listenFn = ev.listen as unknown as ListenFn;
  }
  return { invoke: invokeFn!, listen: listenFn! };
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri) {
    const mock = await import("./mock");
    return mock.invokeMock<T>(cmd, args);
  }
  const { invoke } = await runtime();
  return invoke<T>(cmd, args);
}

export const api = {
  engineStatus: () => call<EngineStatus>("engine_status"),
  engineStart: () => call<EngineStatus>("engine_start"),
  engineStop: () => call<EngineStatus>("engine_stop"),
  engineRestart: () => call<EngineStatus>("engine_restart"),
  listModels: () => call<ModelInfo[]>("list_models"),
  appInfo: () => call<AppInfo>("app_info"),
  getSettings: () => call<Settings>("get_settings"),
  saveSettings: (settings: Settings) => call<Settings>("save_settings", { settings }),
  listSessions: () => call<Session[]>("list_sessions"),
  getMessages: (sessionId: string) => call<ChatMessage[]>("get_messages", { sessionId }),
  createSession: (title?: string) => call<Session>("create_session", { title: title ?? null }),
  renameSession: (sessionId: string, title: string) =>
    call<Session>("rename_session", { sessionId, title }),
  deleteSession: (sessionId: string) => call<void>("delete_session", { sessionId }),
  searchSessions: (query: string) => call<Session[]>("search_sessions", { query }),
  sendChat: (req: ChatRequest) => call<{ accepted: boolean }>("send_chat", { req }),
  cancelChat: (requestId: string) => call<void>("cancel_chat", { requestId }),
  searchNow: (query: string, count: number) =>
    call<SearchResponse>("search_now", { query, count }),
  librarySearch: (query: string, limit: number) =>
    call<LibraryPage[]>("library_search", { query, limit }),
  libraryStats: () => call<LibraryStats>("library_stats"),
  clearData: (what: "cache" | "history" | "index") => call<void>("clear_data", { what }),
  exportSession: (sessionId: string) => call<string>("export_session", { sessionId }),
  openUrl: (url: string) => call<void>("open_url", { url }),
  revealData: () => call<void>("reveal_data"),
  benchmark: () =>
    call<{
      tokens_per_second: number;
      prompt_per_second: number;
      time_to_first_token_ms: number;
      prompt_tokens: number;
      completion_tokens: number;
      elapsed_ms: number;
      sample: string;
    }>("benchmark"),
};

export async function subscribeChat(
  requestId: string,
  handlers: StreamHandlers,
): Promise<() => void> {
  if (!isTauri) {
    const mock = await import("./mock");
    return mock.subscribeMockChat(requestId, handlers);
  }
  const { listen } = await runtime();
  const unlisteners: Array<() => void> = [];

  const bind = async (event: string, map: (payload: any) => void) => {
    const un = await listen(event, (e) => {
      const payload = e.payload as any;
      if (payload?.request_id && payload.request_id !== requestId) return;
      map(payload);
    });
    unlisteners.push(un);
  };

  await bind("chat://pipeline", (p) => handlers.onPipeline?.(p));
  await bind("chat://sources", (p) => handlers.onSources?.(p.sources ?? [], p.request_id));
  await bind("chat://token", (p) => handlers.onToken?.(p.delta ?? "", p.request_id));
  await bind("chat://done", (p) => handlers.onDone?.(p.outcome));
  await bind("chat://error", (p) => handlers.onError?.(p.message ?? "Неизвестная ошибка"));

  return () => unlisteners.forEach((un) => un());
}

export async function subscribeEngine(handler: (status: EngineStatus) => void): Promise<() => void> {
  if (!isTauri) {
    const mock = await import("./mock");
    return mock.subscribeMockEngine(handler);
  }
  const { listen } = await runtime();
  return listen("engine://status", (e) => handler(e.payload as EngineStatus));
}

export function domainOf(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return url;
  }
}

export function faviconLetter(domain: string): string {
  const clean = domain.replace(/^www\./, "");
  return clean.slice(0, 1).toUpperCase() || "•";
}

export function formatBytes(n: number): string {
  if (n < 1024) return `${n} Б`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} КБ`;
  if (n < 1024 * 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} МБ`;
  return `${(n / 1024 / 1024 / 1024).toFixed(2)} ГБ`;
}

export function formatDuration(ms: number): string {
  if (ms < 1000) return `${ms} мс`;
  if (ms < 60_000) return `${(ms / 1000).toFixed(ms < 10_000 ? 1 : 0)} с`;
  return `${Math.floor(ms / 60_000)} мин ${Math.round((ms % 60_000) / 1000)} с`;
}

export const SUGGESTIONS: { title: string; hint: string; mode: "search" | "research" | "answer" }[] = [
  {
    title: "Vulkan или CUDA для 4B-модели на 4 ГБ",
    hint: "сравнить и дать цифры",
    mode: "search",
  },
  {
    title: "Что нового в llama.cpp за неделю",
    hint: "свежие релизы и обсуждения",
    mode: "search",
  },
  {
    title: "Как устроен пульсар",
    hint: "объяснить с опорой на источники",
    mode: "answer",
  },
  {
    title: "План недели в Исландии без машины",
    hint: "маршрут, цены, логистика",
    mode: "research",
  },
];
