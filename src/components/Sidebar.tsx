import { useState } from "react";
import {
  BookOpen,
  ChevronRight,
  Plus,
  Settings,
  Trash2,
  X,
  Zap,
} from "lucide-react";
import { useStore } from "../lib/store";
import { groupSessions, pluralRu, relativeTime } from "../lib/utils";

function EngineBadge() {
  const engine = useStore((s) => s.engine);
  const setSettingsOpen = useStore((s) => s.setSettingsOpen);
  const state = engine?.state ?? "stopped";
  const label =
    state === "ready"
      ? "Движок готов"
      : state === "starting"
        ? "Запускаю движок"
        : state === "stopping"
          ? "Останавливаю"
          : state === "error"
            ? "Ошибка движка"
            : "Движок остановлен";
  const detail =
    state === "ready"
      ? engine?.ngl
        ? engine.ngl >= 99
          ? `все слои · ${((engine.ctx ?? 0) / 1024) | 0}K`
          : `${engine.ngl} ${pluralRu(engine.ngl, "слой", "слоя", "слоёв")} · ${((engine.ctx ?? 0) / 1024) | 0}K`
        : "слои не заданы"
      : state === "starting"
        ? "загрузка модели…"
        : engine?.message?.slice(0, 46) || "нажмите, чтобы настроить";

  return (
    <button className={`engine-badge state-${state}`} onClick={() => setSettingsOpen(true)}>
      <span className={`status-dot${state === "starting" ? " pulsing" : ""}`} />
      <span className="engine-badge-text">
        <span className="engine-badge-title">{label}</span>
        <span className="engine-badge-detail">{detail}</span>
      </span>
      <ChevronRight size={14} className="engine-badge-arrow" />
    </button>
  );
}

export function Sidebar() {
  const sessions = useStore((s) => s.sessions);
  const activeId = useStore((s) => s.activeId);
  const view = useStore((s) => s.view);
  const mobileSidebar = useStore((s) => s.mobileSidebar);
  const setMobileSidebar = useStore((s) => s.setMobileSidebar);
  const newSession = useStore((s) => s.newSession);
  const openSession = useStore((s) => s.openSession);
  const deleteSession = useStore((s) => s.deleteSession);
  const setView = useStore((s) => s.setView);
  const setSettingsOpen = useStore((s) => s.setSettingsOpen);
  const loadLibrary = useStore((s) => s.loadLibrary);
  const [hovered, setHovered] = useState<string | null>(null);

  const groups = groupSessions(sessions);

  return (
    <>
      {mobileSidebar && <div className="sidebar-scrim" onClick={() => setMobileSidebar(false)} />}
      <aside className={`sidebar${mobileSidebar ? " is-open" : ""}`}>
        <div className="sidebar-top">
          <span className="sidebar-scope">Рабочее пространство</span>
          <button
            className="icon-btn sidebar-close"
            aria-label="Закрыть меню"
            onClick={() => setMobileSidebar(false)}
          >
            <X size={16} />
          </button>
        </div>

        <button
          className="new-session"
          onClick={() => {
            newSession();
          }}
          title="Новый запрос (Ctrl+N)"
        >
          <Plus size={16} />
          <span>Новый запрос</span>
          <kbd>Ctrl N</kbd>
        </button>

        <nav className="sidebar-nav">
          <button className="nav-row" onClick={() => setView("chat")}>
            <Zap size={16} />
            <span>Поиск и ответы</span>
          </button>
          <button
            className={`nav-row${view === "library" ? " is-active" : ""}`}
            onClick={() => {
              setView("library");
              loadLibrary();
            }}
          >
            <BookOpen size={16} />
            <span>Библиотека</span>
          </button>
        </nav>

        <div className="sidebar-scroll">
          {groups.length === 0 && (
            <p className="sidebar-empty">История появится после первого запроса.</p>
          )}
          {groups.map((group) => (
            <section key={group.label} className="session-group">
              <h2 className="group-label">{group.label}</h2>
              {group.items.map((s) => (
                <div
                  key={s.id}
                  className={`session-row${activeId === s.id && view === "chat" ? " is-active" : ""}`}
                  onMouseEnter={() => setHovered(s.id)}
                  onMouseLeave={() => setHovered(null)}
                >
                  <button className="session-main" onClick={() => openSession(s.id)} title={s.title}>
                    <span className="session-title">{s.title}</span>
                    <span className="session-time">{relativeTime(s.updated_at)}</span>
                  </button>
                  {(hovered === s.id || activeId === s.id) && (
                    <button
                      className="session-delete"
                      aria-label="Удалить сессию"
                      onClick={(e) => {
                        e.stopPropagation();
                        if (window.confirm(`Удалить «${s.title}»?`)) deleteSession(s.id);
                      }}
                    >
                      <Trash2 size={13} />
                    </button>
                  )}
                </div>
              ))}
            </section>
          ))}
        </div>

        <div className="sidebar-bottom">
          <button className="nav-row" onClick={() => setSettingsOpen(true)}>
            <Settings size={16} />
            <span>Настройки</span>
          </button>
          <EngineBadge />
          <p className="sidebar-footnote">Работает локально. Без аккаунта и телеметрии.</p>
        </div>
      </aside>
    </>
  );
}
