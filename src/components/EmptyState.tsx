import { ArrowUpRight } from "lucide-react";
import { SUGGESTIONS } from "../lib/api";
import { useStore } from "../lib/store";
import { pluralRu } from "../lib/utils";
import { Composer } from "./Composer";
import { PulseLine } from "./Logo";

export function EmptyState() {
  const send = useStore((s) => s.send);
  const setMode = useStore((s) => s.setMode);
  const engine = useStore((s) => s.engine);
  const libraryStats = useStore((s) => s.libraryStats);
  const showToast = useStore((s) => s.showToast);

  const runSuggestion = (title: string, mode: "search" | "research" | "answer") => {
    if (engine?.state !== "ready") {
      showToast("Движок ещё загружается. Попробуйте через несколько секунд.", "info");
      return;
    }
    setMode(mode);
    send(title, mode);
  };

  return (
    <div className="empty">
      <div className="empty-inner">
        <div className="empty-signal">
          <PulseLine />
        </div>
        <h1 className="empty-title">Что будем выяснять?</h1>
        <p className="empty-lede">
          Pulsar ищет в открытом вебе, читает страницы и отвечает со ссылками на источники.
          Модель и индекс работают на этом компьютере.
        </p>

        <Composer variant="hero" />

        <section className="suggestions" aria-label="Примеры запросов">
          <h2 className="suggestions-label">С чего начать</h2>
          <div className="suggestion-grid">
            {SUGGESTIONS.map((s) => (
              <button
                key={s.title}
                className="suggestion"
                onClick={() => runSuggestion(s.title, s.mode)}
              >
                <span className="suggestion-text">
                  <span className="suggestion-title">{s.title}</span>
                  <span className="suggestion-hint">{s.hint}</span>
                </span>
                <ArrowUpRight size={15} className="suggestion-arrow" />
              </button>
            ))}
          </div>
        </section>

        <div className="empty-facts">
          <span className="fact">
            <span className="status-dot state-ready" />
            Локальная модель
          </span>
          <span className="fact">Поиск без квот</span>
          <span className="fact">Цитаты в каждом ответе</span>
          {libraryStats && libraryStats.pages > 0 && (
            <span className="fact">
              В индексе {libraryStats.pages} {pluralRu(libraryStats.pages, "страница", "страницы", "страниц")}
            </span>
          )}
        </div>
      </div>
    </div>
  );
}
