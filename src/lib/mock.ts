import type {
  AppInfo,
  ChatMessage,
  EngineStatus,
  LibraryPage,
  LibraryStats,
  ModelInfo,
  SearchResponse,
  Session,
  Settings,
  Source,
  StreamHandlers,
} from "./types";

const now = Date.now();

export const MOCK_SOURCES: Source[] = [
  {
    id: "s1",
    index: 1,
    title: "llama.cpp: сборка и аппаратное ускорение",
    url: "https://github.com/ggml-org/llama.cpp/blob/master/docs/build.md",
    domain: "github.com",
    snippet:
      "Сборка с Vulkan включает бэкенд ggml-vulkan. Для работы нужен Vulkan SDK и glslc; поддерживаются NVIDIA, AMD и Intel GPU.",
    published: null,
    score: 0.98,
    adapter: "duckduckgo",
    fetched: true,
    content: null,
  },
  {
    id: "s2",
    index: 2,
    title: "Vulkan backend for llama.cpp — обсуждение и замеры",
    url: "https://github.com/ggml-org/llama.cpp/pull/2050",
    domain: "github.com",
    snippet:
      "Первый Vulkan-бэкенд для ggml. В обсуждении — сравнение с CUDA на потребительских картах и ограничения по памяти.",
    published: "2024-03-12",
    score: 0.94,
    adapter: "bing",
    fetched: true,
    content: null,
  },
  {
    id: "s3",
    index: 3,
    title: "Qwen3-4B-Instruct-2507",
    url: "https://huggingface.co/Qwen/Qwen3-4B-Instruct-2507",
    domain: "huggingface.co",
    snippet:
      "4B-модель с контекстом 262K, Apache 2.0. Квантование Q4_K_M занимает около 2,5 ГБ и помещается в 4 ГБ VRAM при частичной выгрузке слоёв.",
    published: "2025-07-27",
    score: 0.91,
    adapter: "wikipedia",
    fetched: true,
    content: null,
  },
  {
    id: "s4",
    index: 4,
    title: "CUDA Toolkit documentation: compute capability",
    url: "https://docs.nvidia.com/cuda/cuda-c-programming-guide/",
    domain: "docs.nvidia.com",
    snippet:
      "GTX 1650 использует архитектуру Turing (compute capability 7.5). Для сборки под CUDA нужен nvcc и совместимый драйвер.",
    published: null,
    score: 0.83,
    adapter: "duckduckgo",
    fetched: true,
    content: null,
  },
  {
    id: "s5",
    index: 5,
    title: "LM Studio vs llama.cpp: скорость на 4 ГБ VRAM",
    url: "https://www.reddit.com/r/LocalLLaMA/comments/1example/",
    domain: "reddit.com",
    snippet:
      "Пользователи GTX 1650 сообщают о 18–26 ток/с при частичной выгрузке 4B-модели через Vulkan и о сопоставимой скорости через CUDA.",
    published: "2025-09-02",
    score: 0.76,
    adapter: "bing",
    fetched: true,
    content: null,
  },
];

const sampleAnswer = `На вашей конфигурации **Vulkan практичнее**: он не требует установки CUDA Toolkit и работает на GTX 1650 через существующий драйвер. CUDA даст небольшой выигрыш только при полной выгрузке модели, а в 4 ГБ она не помещается.

## Что важно для 4B на 4 ГБ

| Параметр | Vulkan | CUDA |
| --- | --- | --- |
| Установка | Vulkan SDK для сборки, драйвер для запуска | CUDA Toolkit + nvcc |
| Частичная выгрузка | Поддерживается | Поддерживается |
| Потолок памяти | 4 ГБ VRAM + RAM | 4 ГБ VRAM + RAM |

Qwen3-4B в Q4_K_M весит около 2,5 ГБ [3]. На 4 ГБ остаётся примерно 1,5 ГБ на KV-кэш и буферы, поэтому имеет смысл выгрузить 20–28 слоёв из 36 и держать контекст 8K с квантованным KV-кэшем [3].

## Практический вывод

1. Соберите llama.cpp с \`-DGGML_VULKAN=ON\` — это официально поддерживаемый путь [1].
2. Начните с \`-ngl 24 -c 8192\`; если драйвер выделит память без ошибок, поднимайте \`-ngl\` до 28–30.
3. CUDA оставьте как второй вариант: на Turing она быстрее в ядре, но проигрывает на установке и не даёт преимущества при частичной выгрузке [2][4].

По сообщениям владельцев 1650, реалистичный диапазон — **18–26 ток/с** на 4B Q4 при частичной выгрузке [5]. Точную цифру даст только замер на вашей машине.`;

const sessions: Session[] = [
  {
    id: "sample-1",
    title: "Vulkan против CUDA на GTX 1650",
    created_at: now - 1000 * 60 * 52,
    updated_at: now - 1000 * 60 * 31,
    mode: "search",
    pinned: false,
    message_count: 2,
  },
  {
    id: "sample-2",
    title: "Пульсары: как читать сигнал",
    created_at: now - 1000 * 60 * 60 * 26,
    updated_at: now - 1000 * 60 * 60 * 26,
    mode: "answer",
    pinned: false,
    message_count: 2,
  },
  {
    id: "sample-3",
    title: "Неделя в Исландии без машины",
    created_at: now - 1000 * 60 * 60 * 24 * 3,
    updated_at: now - 1000 * 60 * 60 * 24 * 3,
    mode: "research",
    pinned: false,
    message_count: 2,
  },
];

const messages: Record<string, ChatMessage[]> = {
  "sample-1": [
    {
      id: "m1",
      session_id: "sample-1",
      role: "user",
      content: "Что выбрать для Qwen3-4B на GTX 1650 4 ГБ: Vulkan или CUDA? Нужна максимальная скорость.",
      created_at: now - 1000 * 60 * 52,
    },
    {
      id: "m2",
      session_id: "sample-1",
      role: "assistant",
      content: sampleAnswer,
      created_at: now - 1000 * 60 * 31,
      meta: {
        mode: "search",
        sources: MOCK_SOURCES,
        duration_ms: 18_400,
        tokens_per_second: 22.4,
        model: "Qwen3-4B-Instruct-2507 Q4_K_M",
        queries: ["Vulkan vs CUDA llama.cpp GTX 1650", "Qwen3 4B Q4_K_M VRAM"],
        pipeline: [
          { stage: "plan", label: "План запроса", at: now - 1000 * 60 * 31 - 18_400 },
          { stage: "search", label: "Поиск", detail: "4 адаптера", at: now - 1000 * 60 * 31 - 16_900 },
          { stage: "read", label: "Чтение", detail: "5 страниц", at: now - 1000 * 60 * 31 - 13_200 },
          { stage: "rank", label: "Ранжирование", at: now - 1000 * 60 * 31 - 10_800 },
          { stage: "write", label: "Ответ", at: now - 1000 * 60 * 31 - 10_100 },
        ],
      },
    },
  ],
  "sample-2": [
    {
      id: "m3",
      session_id: "sample-2",
      role: "user",
      content: "Объясни, как пульсары излучают сигнал и почему он такой стабильный.",
      created_at: now - 1000 * 60 * 60 * 26,
    },
    {
      id: "m4",
      session_id: "sample-2",
      role: "assistant",
      content:
        "Пульсар — это быстро вращающаяся нейтронная звезда с сильным магнитным полем. Его лучи выходят из магнитных полюсов; когда луч проходит через линию наблюдения, мы видим импульс.\n\nСтабильность связана с огромным моментом инерции и слабым торможением: период меняется на доли наносекунды за годы. Именно поэтому пульсары используют как природные часы для проверки общей теории относительности.",
      created_at: now - 1000 * 60 * 60 * 26 + 12_000,
      meta: {
        mode: "answer",
        sources: [
          {
            id: "p1",
            index: 1,
            title: "Pulsars — NASA Science",
            url: "https://science.nasa.gov/universe/neutron-stars/pulsars/",
            domain: "science.nasa.gov",
            snippet: "A pulsar is a rapidly rotating neutron star that emits beams of radiation.",
            score: 0.95,
            adapter: "wikipedia",
            fetched: true,
          },
        ],
        duration_ms: 8_200,
        tokens_per_second: 24.1,
        model: "Qwen3-4B-Instruct-2507 Q4_K_M",
      },
    },
  ],
};

let currentSettings: Settings = {
  model_path: "llm\\models\\qwen3-4b-instruct-2507-q4_k_m.gguf",
  ctx_size: 8192,
  gpu_layers: 99,
  auto_gpu: true,
  temperature: 0.55,
  top_p: 0.92,
  max_tokens: 2048,
  search_enabled: true,
  source_count: 6,
  research_sources: 12,
  language: "ru",
  engine_port: 8099,
  engine_threads: 6,
  flash_attention: true,
  kv_cache_quant: true,
  theme: "pulsar",
  font_ui: "system",
  font_reading: "system",
  font_scale: 1,
  backdrop: true,
};

const mockEngine: EngineStatus = {
  state: "ready",
  port: 8099,
  model: "Qwen3-4B-Instruct-2507 Q4_K_M",
  model_path: "llm\\models\\qwen3-4b-instruct-2507-q4_k_m.gguf",
  gpu: "NVIDIA GeForce GTX 1650",
  vram_mb: 4096,
  ngl: 99,
  ctx: 8192,
  message: null,
};

const pending = new Map<
  string,
  {
    text: string;
    handlers: StreamHandlers;
    sessionId: string;
    mode: string;
    ctx?: ReturnType<typeof setTimeout>[];
  }
>();

export async function invokeMock<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  await new Promise((r) => setTimeout(r, 80));
  switch (cmd) {
    case "engine_status":
      return mockEngine as T;
    case "engine_start":
    case "engine_restart":
    case "engine_stop":
      return mockEngine as T;
    case "list_models":
      return [
        {
          name: "qwen3-4b-instruct-2507-q4_k_m.gguf",
          path: "llm\\models\\qwen3-4b-instruct-2507-q4_k_m.gguf",
          size: 2_497_281_120,
          modified: now - 1000 * 60 * 60 * 24 * 30,
          active: true,
        },
      ] as ModelInfo[] as T;
    case "app_info":
      return {
        version: "0.2.0",
        root: "C:\\Pulsar",
        data_dir: "C:\\Pulsar\\data",
        engine_dir: "C:\\Pulsar\\engine",
        models_dir: "C:\\Pulsar\\llm\\models",
        db_path: "C:\\Pulsar\\data\\pulsar.db",
        webview2: "157.0.0.0",
        os: "Windows 11 26100",
      } as AppInfo as T;
    case "get_settings":
      return currentSettings as T;
    case "save_settings":
      currentSettings = { ...currentSettings, ...(args?.settings as Settings) };
      return currentSettings as T;
    case "list_sessions":
      return [...sessions].sort((a, b) => b.updated_at - a.updated_at) as T;
    case "get_messages":
      return (messages[String(args?.sessionId)] ?? []) as ChatMessage[] as T;
    case "create_session": {
      const s: Session = {
        id: `local-${Date.now()}`,
        title: String(args?.title || "Новый запрос"),
        created_at: Date.now(),
        updated_at: Date.now(),
        mode: "answer",
        pinned: false,
        message_count: 0,
      };
      sessions.unshift(s);
      messages[s.id] = [];
      return s as T;
    }
    case "rename_session": {
      const s = sessions.find((x) => x.id === args?.sessionId);
      if (s) s.title = String(args?.title ?? s.title);
      return s as T;
    }
    case "delete_session": {
      const id = String(args?.sessionId);
      const idx = sessions.findIndex((s) => s.id === id);
      if (idx >= 0) sessions.splice(idx, 1);
      delete messages[id];
      return undefined as T;
    }
    case "search_sessions": {
      const q = String(args?.query ?? "").toLowerCase();
      return sessions.filter((s) => s.title.toLowerCase().includes(q)) as T;
    }
    case "send_chat": {
      const req = args?.req as {
        request_id: string;
        text: string;
        session_id?: string;
        mode?: string;
      };
      pending.set(req.request_id, {
        text: req.text,
        handlers: {} as StreamHandlers,
        sessionId: req.session_id ?? "",
        mode: req.mode ?? "search",
      });
      return { accepted: true } as T;
    }
    case "cancel_chat": {
      const p = pending.get(String(args?.requestId));
      p?.ctx?.forEach(clearTimeout);
      pending.delete(String(args?.requestId));
      return undefined as T;
    }
    case "search_now": {
      const q = String(args?.query ?? "");
      return {
        sources: MOCK_SOURCES,
        queries: [q, `${q} benchmark`],
        duration_ms: 1_840,
        adapters: [
          { name: "DuckDuckGo", count: 4 },
          { name: "Bing", count: 3 },
          { name: "Wikipedia", count: 1 },
          { name: "Bing News", count: 0, error: null },
        ],
      } as SearchResponse as T;
    }
    case "library_search":
      return mockLibrary.filter((p) =>
        String(args?.query ?? "")
          .toLowerCase()
          .split(/\s+/)
          .some((q) => q && (p.title + p.snippet).toLowerCase().includes(q)),
      ) as LibraryPage[] as T;
    case "library_stats":
      return { pages: 128, chunks: 1_842, bytes: 42_918_212, searches: 96, cache_hits: 41 } as LibraryStats as T;
    case "export_session":
      return sampleAnswer as T;
    case "open_url":
    case "reveal_data":
    case "clear_data":
      return undefined as T;
    case "benchmark":
      return {
        tokens_per_second: 28.4,
        prompt_per_second: 298.6,
        time_to_first_token_ms: 1_940,
        prompt_tokens: 1_312,
        completion_tokens: 32,
        elapsed_ms: 3_070,
        sample: "работает.",
      } as T;
    default:
      throw new Error(`Mock missing command: ${cmd}`);
  }
}

export function subscribeMockEngine(handler: (status: EngineStatus) => void): () => void {
  handler(mockEngine);
  return () => {};
}

export async function subscribeMockChat(
  requestId: string,
  handlers: StreamHandlers,
): Promise<() => void> {
  const entry = pending.get(requestId);
  if (!entry) return () => {};
  const timers: ReturnType<typeof setTimeout>[] = [];
  entry.ctx = timers;

  const pipeline = [
    { stage: "plan", label: "Планирую запрос", detail: "2 поисковых запроса" },
    { stage: "search", label: "Ищу в открытом вебе", detail: "4 адаптера" },
    { stage: "read", label: "Читаю источники", detail: "5 страниц" },
    { stage: "rank", label: "Отбираю лучшее", detail: "5 из 23" },
    { stage: "write", label: "Пишу ответ", detail: "Qwen3-4B" },
  ] as const;

  pipeline.forEach((p, i) => {
    timers.push(
      setTimeout(() => {
        handlers.onPipeline?.({ ...p, request_id: requestId, at: Date.now() } as any);
      }, 180 + i * 520),
    );
  });

  timers.push(
    setTimeout(() => {
      handlers.onSources?.(MOCK_SOURCES, requestId);
    }, 900),
  );

  const answer = entry.text.toLowerCase().includes("пульсар")
    ? "Пульсар — это быстро вращающаяся нейтронная звезда, магнитное поле которой направляет излучение вдоль двух полюсов. Когда луч проходит через линию наблюдения, мы регистрируем импульс с периодом вращения звезды [1].\n\nСтабильность периода объясняется огромным моментом инерции и медленным торможением. Поэтому пульсары работают как природные часы — по ним проверяют эффекты общей теории относительности [1][2]."
    : sampleAnswer;

  const chunks = answer.match(/\S+\s*/g) ?? [answer];
  let i = 0;
  const tick = () => {
    if (i >= chunks.length) {
      const meta = {
        mode: entry.mode as "answer" | "search" | "research",
        sources: MOCK_SOURCES,
        duration_ms: 12_800,
        tokens_per_second: 23.8,
        time_to_first_token_ms: 2_100,
        prompt_tokens: 1_840,
        prompt_tokens_per_second: 312.5,
        completion_tokens: 286,
        model: "Qwen3-4B-Instruct-2507 Q4_K_M",
        queries: ["vulkan cuda llama.cpp", "qwen3 4b vram"],
      };
      const createdAt = Date.now();
      const assistant: ChatMessage = {
        id: `mock-${createdAt}`,
        session_id: entry.sessionId,
        role: "assistant",
        content: answer,
        created_at: createdAt,
        meta,
      };
      const list = messages[entry.sessionId] ?? (messages[entry.sessionId] = []);
      list.push(
        {
          id: `mock-user-${requestId}`,
          session_id: entry.sessionId,
          role: "user",
          content: entry.text,
          created_at: createdAt - 1,
        },
        assistant,
      );
      const session = sessions.find((s) => s.id === entry.sessionId);
      if (session) {
        if (!session.title || session.title === "Новый запрос") {
          session.title = entry.text.slice(0, 64);
        }
        session.updated_at = createdAt;
        session.message_count += 2;
        session.mode = meta.mode;
      }
      handlers.onDone?.({
        message_id: assistant.id,
        content: answer,
        meta,
      });
      pending.delete(requestId);
      return;
    }
    const piece = chunks[i++];
    handlers.onToken?.(piece, requestId);
    timers.push(setTimeout(tick, 8 + Math.random() * 18));
  };
  timers.push(setTimeout(tick, 2_600));

  return () => {
    timers.forEach(clearTimeout);
  };
}

const mockLibrary: LibraryPage[] = [
  {
    id: "l1",
    url: "https://github.com/ggml-org/llama.cpp/blob/master/docs/build.md",
    title: "llama.cpp: сборка и аппаратное ускорение",
    domain: "github.com",
    snippet: "Vulkan, CUDA, Metal, HIP: параметры сборки и требования к инструментам.",
    fetched_at: now - 1000 * 60 * 34,
    chunk_count: 14,
  },
  {
    id: "l2",
    url: "https://huggingface.co/Qwen/Qwen3-4B-Instruct-2507",
    title: "Qwen3-4B-Instruct-2507",
    domain: "huggingface.co",
    snippet: "Model card, контекст 262K, лицензия Apache 2.0, рекомендации по квантованию.",
    fetched_at: now - 1000 * 60 * 60 * 5,
    chunk_count: 8,
  },
  {
    id: "l3",
    url: "https://science.nasa.gov/universe/neutron-stars/pulsars/",
    title: "Pulsars — NASA Science",
    domain: "science.nasa.gov",
    snippet: "Нейтронные звёзды, магнитные полюса и механизм радиоизлучения.",
    fetched_at: now - 1000 * 60 * 60 * 26,
    chunk_count: 6,
  },
  {
    id: "l4",
    url: "https://www.phoronix.com/review/llama-cpp-vulkan",
    title: "Vulkan compute performance for local inference",
    domain: "phoronix.com",
    snippet: "Сравнение Vulkan-бэкенда с CPU и CUDA на потребительских GPU.",
    fetched_at: now - 1000 * 60 * 60 * 49,
    chunk_count: 11,
  },
  {
    id: "l5",
    url: "https://docs.nvidia.com/cuda/cuda-c-programming-guide/",
    title: "CUDA C++ Programming Guide",
    domain: "docs.nvidia.com",
    snippet: "Compute capability, управление памятью и запуск ядер.",
    fetched_at: now - 1000 * 60 * 60 * 72,
    chunk_count: 22,
  },
];
