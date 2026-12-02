import { useEffect, useRef, useState } from "react";
import { ArrowUpRight, BookOpen, X } from "lucide-react";
import { api } from "../lib/api";
import { useStore } from "../lib/store";
import { pluralRu, relativeTime } from "../lib/utils";
import { useActiveMessages } from "../lib/useMessages";
import type { Source } from "../lib/types";

const ADAPTER: Record<string, string> = {
  duckduckgo: "DuckDuckGo",
  bing: "Bing",
  wikipedia: "Wikipedia",
  news: "Bing News",
  mojeek: "Mojeek",
  searx: "SearXNG",
  index: "Локальный индекс",
  direct: "Прямой источник",
};

export function SourcesPanel() {
  const messages = useActiveMessages();
  const generating = useStore((s) => s.generating);
  const liveSources = useStore((s) => s.liveSources);
  const setSourcesOpen = useStore((s) => s.setSourcesOpen);
  const setView = useStore((s) => s.setView);
  const [focused, setFocused] = useState<number | null>(null);
  const refs = useRef<Map<number, HTMLButtonElement>>(new Map());
  const lastAssistant = [...messages].reverse().find((m) => m.role === "assistant");
  const sources: Source[] = generating ? liveSources : lastAssistant?.meta?.sources ?? [];

  useEffect(() => {
    const handler = (e: Event) => {
      const index = (e as CustomEvent<number>).detail;
      const el = refs.current.get(index);
      if (el) {
        el.scrollIntoView({ behavior: "smooth", block: "nearest" });
        setFocused(index);
        window.setTimeout(() => setFocused((f) => (f === index ? null : f)), 1800);
      }
    };
    window.addEventListener("pulsar:cite", handler);
    return () => window.removeEventListener("pulsar:cite", handler);
  }, []);

  return (
    <aside className="sources-panel" aria-label="Источники">
      <header className="sources-head">
        <div>
          <h2>Источники</h2>
          <p>
            {generating
              ? "читаю по мере поступления"
              : `${sources.length} ${pluralRu(sources.length, "страница", "страницы", "страниц")} для этого ответа`}
          </p>
        </div>
        <button className="icon-btn" onClick={() => setSourcesOpen(false)} aria-label="Закрыть источники">
          <X size={16} />
        </button>
      </header>

      <div className="sources-list">
        {sources.length === 0 && (
          <div className="sources-empty">
            <p>Здесь появятся страницы, которые Pulsar прочитает, чтобы ответить.</p>
            <span>Каждая ссылка в ответе ведёт к своему источнику.</span>
          </div>
        )}
        {sources.map((s) => (
          <button
            key={`${s.id}-${s.index}`}
            ref={(el) => {
              if (el) refs.current.set(s.index, el);
            }}
            className={`source-item${focused === s.index ? " is-focused" : ""}`}
            onClick={() => api.openUrl(s.url).catch(() => {})}
          >
            <span className="source-index">{s.index}</span>
            <span className="source-content">
              <span className="source-topline">
                <span className="source-domain">{s.domain}</span>
                {s.adapter && <span className="source-adapter">{ADAPTER[s.adapter] ?? s.adapter}</span>}
              </span>
              <span className="source-title">{s.title}</span>
              <span className="source-snippet">{s.snippet}</span>
              <span className="source-foot">
                {s.published ? <span>{s.published}</span> : <span>{relativeTime(Date.now())} прочитано</span>}
                <ArrowUpRight size={12} className="source-open" />
              </span>
            </span>
          </button>
        ))}
      </div>

      <footer className="sources-foot">
        <p>Прочитанные страницы остаются в локальном индексе.</p>
        <button
          className="text-action"
          onClick={() => {
            setView("library");
            setSourcesOpen(false);
          }}
        >
          <BookOpen size={13} />
          Открыть библиотеку
        </button>
      </footer>
    </aside>
  );
}
