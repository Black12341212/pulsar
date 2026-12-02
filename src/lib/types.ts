export type EngineState = "stopped" | "starting" | "ready" | "stopping" | "error";

export interface EngineStatus {
  state: EngineState;
  port: number | null;
  model: string | null;
  model_path: string | null;
  gpu: string | null;
  vram_mb: number | null;
  ngl: number | null;
  ctx: number | null;
  message: string | null;
}

export interface Source {
  id: string;
  index: number;
  title: string;
  url: string;
  domain: string;
  snippet: string;
  content?: string | null;
  published?: string | null;
  score: number;
  adapter: string;
  fetched?: boolean;
}

export interface PipelineEvent {
  stage: "plan" | "search" | "read" | "rank" | "write" | "verify" | "done";
  label: string;
  detail?: string | null;
  at: number;
}

export interface MessageMeta {
  mode?: ChatMode;
  sources?: Source[];
  duration_ms?: number;
  tokens_per_second?: number;
  time_to_first_token_ms?: number;
  prompt_tokens?: number;
  prompt_tokens_per_second?: number;
  completion_tokens?: number;
  model?: string;
  pipeline?: PipelineEvent[];
  queries?: string[];
  error?: string | null;
}

export type ChatMode = "answer" | "search" | "research";

export interface ChatMessage {
  id: string;
  session_id: string;
  role: "user" | "assistant" | "system";
  content: string;
  created_at: number;
  meta?: MessageMeta | null;
}

export interface Session {
  id: string;
  title: string;
  created_at: number;
  updated_at: number;
  mode: ChatMode;
  pinned: boolean;
  message_count: number;
}

export interface ModelInfo {
  name: string;
  path: string;
  size: number;
  modified: number;
  active: boolean;
}

export interface Settings {
  model_path: string | null;
  ctx_size: number;
  gpu_layers: number | null;
  auto_gpu: boolean;
  temperature: number;
  top_p: number;
  max_tokens: number;
  search_enabled: boolean;
  source_count: number;
  research_sources: number;
  language: string;
  engine_port: number;
  engine_threads: number;
  flash_attention: boolean;
  kv_cache_quant: boolean;
  theme: string;
  font_ui: string;
  font_reading: string;
  font_scale: number;
  backdrop: boolean;
}

export interface AppInfo {
  version: string;
  root: string;
  data_dir: string;
  engine_dir: string;
  models_dir: string;
  db_path: string;
  webview2: string | null;
  os: string;
}

export interface LibraryStats {
  pages: number;
  chunks: number;
  bytes: number;
  searches: number;
  cache_hits: number;
}

export interface LibraryPage {
  id: string;
  url: string;
  title: string;
  domain: string;
  snippet: string;
  fetched_at: number;
  chunk_count: number;
}

export interface SearchResponse {
  sources: Source[];
  queries: string[];
  duration_ms: number;
  adapters: { name: string; count: number; error?: string | null }[];
}

export interface ChatRequest {
  session_id: string;
  text: string;
  mode: ChatMode;
  search: boolean;
  request_id: string;
}

export interface ChatOutcome {
  message_id: string;
  content: string;
  meta: MessageMeta;
}

export interface StreamHandlers {
  onPipeline?: (event: PipelineEvent & { request_id: string }) => void;
  onSources?: (sources: Source[], request_id: string) => void;
  onToken?: (delta: string, request_id: string) => void;
  onDone?: (outcome: ChatOutcome) => void;
  onError?: (message: string) => void;
}
