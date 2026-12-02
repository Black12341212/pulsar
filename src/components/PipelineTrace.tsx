import { useState } from "react";
import { ChevronDown, Clock3 } from "lucide-react";
import type { MessageMeta, PipelineEvent } from "../lib/types";
import { formatDuration } from "../lib/api";

const STAGE_ORDER: PipelineEvent["stage"][] = ["plan", "search", "read", "rank", "write"];
const STAGE_LABEL: Record<string, string> = {
  plan: "План",
  search: "Поиск",
  read: "Чтение",
  rank: "Отбор",
  write: "Ответ",
  verify: "Проверка",
  done: "Готово",
};

function stageState(events: PipelineEvent[], stage: string): "done" | "active" | "next" {
  const index = STAGE_ORDER.indexOf(stage as PipelineEvent["stage"]);
  const reached = events.filter((e) => STAGE_ORDER.includes(e.stage));
  const last = reached.at(-1);
  if (!last) return index === 0 ? "active" : "next";
  const lastIndex = STAGE_ORDER.indexOf(last.stage);
  if (index < lastIndex) return "done";
  if (index === lastIndex) return "active";
  return "next";
}

export function LiveTrace({ events }: { events: PipelineEvent[] }) {
  const last = events.at(-1);
  const detail = last?.detail ? ` · ${last.detail}` : "";
  return (
    <div className="live-trace" aria-live="polite">
      <div className="live-trace-head">
        <span className="live-pulse" aria-hidden="true" />
        <span className="live-trace-title">{last?.label ?? "Готовлю запрос"}{detail}</span>
        <span className="live-trace-elapsed">Pulsar</span>
      </div>
      <ol className="trace-steps">
        {STAGE_ORDER.map((stage) => {
          const state = stageState(events, stage);
          return (
            <li key={stage} className={`trace-step is-${state}`}>
              <span className="trace-dot" />
              <span>{STAGE_LABEL[stage]}</span>
            </li>
          );
        })}
      </ol>
    </div>
  );
}

export function TraceDetails({ events, meta }: { events: PipelineEvent[]; meta?: MessageMeta }) {
  const [open, setOpen] = useState(false);
  if (events.length === 0) return null;
  const start = Math.min(...events.map((e) => e.at));
  const end = Math.max(...events.map((e) => e.at));
  return (
    <div className={`trace-details${open ? " is-open" : ""}`}>
      <button className="trace-toggle" onClick={() => setOpen(!open)} aria-expanded={open}>
        <Clock3 size={13} />
        <span>Путь ответа</span>
        <span className="trace-duration">{formatDuration(Math.max(end - start, 1))}</span>
        <ChevronDown size={13} className="trace-chevron" />
      </button>
      {open && (
        <ol className="trace-log">
          {events.map((e, i) => (
            <li key={`${e.stage}-${i}`}>
              <span className="trace-log-label">{e.label}</span>
              {e.detail && <span className="trace-log-detail">{e.detail}</span>}
            </li>
          ))}
          {meta?.time_to_first_token_ms ? (
            <li>
              <span className="trace-log-label">Первый токен</span>
              <span className="trace-log-detail">{formatDuration(meta.time_to_first_token_ms)}</span>
            </li>
          ) : null}
          {meta?.prompt_tokens ? (
            <li>
              <span className="trace-log-label">Промпт</span>
              <span className="trace-log-detail">
                {meta.prompt_tokens} ток
                {meta.prompt_tokens_per_second
                  ? ` · ${meta.prompt_tokens_per_second.toFixed(0)} ток/с`
                  : ""}
              </span>
            </li>
          ) : null}
          {meta?.completion_tokens ? (
            <li>
              <span className="trace-log-label">Генерация</span>
              <span className="trace-log-detail">
                {meta.completion_tokens} ток
                {meta.tokens_per_second ? ` · ${meta.tokens_per_second.toFixed(1)} ток/с` : ""}
              </span>
            </li>
          ) : null}
        </ol>
      )}
    </div>
  );
}
