import { useState } from "react";
import { ArrowUpRight, Search } from "lucide-react";
import { api, formatBytes } from "../lib/api";
import { useStore } from "../lib/store";
import { relativeTime } from "../lib/utils";

export function LibraryView() {
  const library = useStore((s) => s.library);
  const stats = useStore((s) => s.libraryStats);
  const loadLibrary = useStore((s) => s.loadLibrary);
  const query = useStore((s) => s.libraryQuery);
  const [value, setValue] = useState(query);
  const [busy, setBusy] = useState(false);

  const run = async (e: React.FormEvent) => {
    e.preventDefault();
    setBusy(true);
    await loadLibrary(value.trim());
    setBusy(false);
  };

  return (
    <div className="library-view">
      <header className="library-head">
        <h1>Библиотека</h1>
        <p>Страницы, которые Pulsar прочитал и сохранил локально. Поиск идёт по полному тексту, без интернета.</p>
      </header>

      <div className="library-stats">
        <div className="stat">
          <span className="stat-label">Страниц</span>
          <span className="stat-value">{stats?.pages ?? 0}</span>
        </div>
        <div className="stat">
          <span className="stat-label">Фрагментов</span>
          <span className="stat-value">{stats?.chunks ?? 0}</span>
        </div>
        <div className="stat">
          <span className="stat-label">Объём текста</span>
          <span className="stat-value">{formatBytes(stats?.bytes ?? 0)}</span>
        </div>
        <div className="stat">
          <span className="stat-label">Запросов в кэше</span>
          <span className="stat-value">{stats?.searches ?? 0}</span>
        </div>
      </div>

      <form className="library-search" onSubmit={run}>
        <Search size={16} />
        <input
          value={value}
          onChange={(e) => setValue(e.target.value)}
          placeholder="Найти в прочитанном…"
          aria-label="Поиск по библиотеке"
        />
        <button type="submit" disabled={busy}>
          {busy ? "Ищу…" : "Найти"}
        </button>
      </form>

      <div className="library-list">
        {library.length === 0 && (
          <div className="library-empty">
            <p>{query ? "Ничего не найдено по этому запросу." : "Библиотека пока пуста."}</p>
            <span>
              Задайте вопрос в режиме «Поиск» или «Исследование» — Pulsar сохранит прочитанные страницы сюда.
            </span>
          </div>
        )}
        {library.map((page) => (
          <button
            key={page.id}
            className="library-row"
            onClick={() => api.openUrl(page.url).catch(() => {})}
          >
            <span className="library-row-main">
              <span className="library-row-top">
                <span className="library-domain">{page.domain}</span>
                <span className="library-date">{relativeTime(page.fetched_at)}</span>
                <span className="library-chunks">{page.chunk_count} фрагм.</span>
              </span>
              <span className="library-title">{page.title}</span>
              <span className="library-snippet">{page.snippet}</span>
            </span>
            <ArrowUpRight size={16} className="library-open" />
          </button>
        ))}
      </div>
    </div>
  );
}
