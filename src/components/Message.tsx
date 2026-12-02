import { useState } from "react";
import {
  AlertTriangle,
  Check,
  Copy,
  ExternalLink,
  PanelRight,
  RefreshCw,
} from "lucide-react";
import type { ChatMessage } from "../lib/types";
import { formatDuration } from "../lib/api";
import { useStore } from "../lib/store";
import { pluralRu } from "../lib/utils";
import { Logo } from "./Logo";
import { Markdown } from "./Markdown";
import { LiveTrace, TraceDetails } from "./PipelineTrace";

const MODE_LABEL: Record<string, string> = {
  answer: "локальный ответ",
  search: "веб-поиск",
  research: "исследование",
};

function timeOf(ts: number) {
  return new Intl.DateTimeFormat("ru", { hour: "2-digit", minute: "2-digit" }).format(ts);
}

export function Message({
  message,
  streaming,
  onRetry,
}: {
  message: ChatMessage;
  streaming: boolean;
  onRetry?: () => void;
}) {
  const [copied, setCopied] = useState(false);
  const setSourcesOpen = useStore((s) => s.setSourcesOpen);
  const sourcesOpen = useStore((s) => s.sourcesOpen);
  const showToast = useStore((s) => s.showToast);
  const meta = message.meta;
  const sources = meta?.sources ?? [];

  if (message.role === "user") {
    return (
      <div className="msg-user">
        <div className="msg-user-meta">
          <span>Вы</span>
          <span>{timeOf(message.created_at)}</span>
        </div>
        <div className="msg-user-body">{message.content}</div>
      </div>
    );
  }

  if (message.role === "system") return null;

  const copy = async () => {
    try {
      await navigator.clipboard.writeText(message.content);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      showToast("Не удалось скопировать", "error");
    }
  };

  const openSource = (index: number) => {
    setSourcesOpen(true);
    window.setTimeout(() => {
      window.dispatchEvent(new CustomEvent("pulsar:cite", { detail: index }));
    }, 80);
  };

  const hasError = !!meta?.error;

  return (
    <article className={`msg-assistant${streaming ? " is-streaming" : ""}`}>
      <header className="assistant-head">
        <span className="assistant-mark">
          <Logo size={13} />
        </span>
        <span className="assistant-name">Pulsar</span>
        {meta?.mode && <span className="assistant-mode">{MODE_LABEL[meta.mode] ?? meta.mode}</span>}
        <time className="assistant-time">{timeOf(message.created_at)}</time>
      </header>

      {streaming && <LiveTrace events={meta?.pipeline ?? []} />}

      {!message.content && streaming && (
        <div className="thinking">
          <span className="thinking-pulse" />
          <span>Собираю ответ из найденных источников…</span>
        </div>
      )}

      {message.content && (
        <div className="answer-body">
          <Markdown content={message.content} />
          {streaming && <span className="stream-caret" aria-hidden="true" />}
        </div>
      )}

      {hasError && (
        <div className="msg-error">
          <AlertTriangle size={16} />
          <div>
            <strong>Не удалось завершить ответ</strong>
            <p>{meta?.error}</p>
          </div>
        </div>
      )}

      {!streaming && message.content && (
        <>
          {sources.length > 0 && (
            <div className="source-chips">
              <button
                className={`source-count${sourcesOpen ? " is-open" : ""}`}
                onClick={() => setSourcesOpen(!sourcesOpen)}
              >
                <PanelRight size={13} />
                {sources.length} {pluralRu(sources.length, "источник", "источника", "источников")}
              </button>
              {sources.slice(0, 4).map((s) => (
                <button key={s.id} className="source-chip" onClick={() => openSource(s.index)} title={s.title}>
                  <span className="source-chip-index">{s.index}</span>
                  <span>{s.domain}</span>
                  <ExternalLink size={10} />
                </button>
              ))}
              {sources.length > 4 && (
                <button className="source-more" onClick={() => setSourcesOpen(true)}>
                  +{sources.length - 4}
                </button>
              )}
            </div>
          )}

          <div className="answer-meta">
            <div className="answer-stats">
              {meta?.duration_ms ? <span>{formatDuration(meta.duration_ms)}</span> : null}
              {meta?.tokens_per_second ? (
                <span>{meta.tokens_per_second.toFixed(1)} ток/с</span>
              ) : null}
              {meta?.model ? <span>{meta.model}</span> : null}
            </div>
            <div className="answer-actions">
              {meta?.pipeline && meta.pipeline.length > 0 && (
                <TraceDetails events={meta.pipeline} meta={meta} />
              )}
              <button className="text-action" onClick={copy}>
                {copied ? <Check size={13} /> : <Copy size={13} />}
                {copied ? "Скопировано" : "Копировать"}
              </button>
              {onRetry && (
                <button className="text-action" onClick={onRetry}>
                  <RefreshCw size={13} />
                  Ещё раз
                </button>
              )}
            </div>
          </div>
        </>
      )}
    </article>
  );
}
