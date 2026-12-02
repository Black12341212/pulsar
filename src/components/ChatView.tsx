import { Download, Menu, PanelRight } from "lucide-react";
import { api } from "../lib/api";
import { useStore } from "../lib/store";
import { pluralRu, relativeTime } from "../lib/utils";
import { useActiveMessages } from "../lib/useMessages";
import { Composer } from "./Composer";
import { EmptyState } from "./EmptyState";
import { MessageStream } from "./MessageStream";

export function ChatView() {
  const sessions = useStore((s) => s.sessions);
  const activeId = useStore((s) => s.activeId);
  const messages = useActiveMessages();
  const generating = useStore((s) => s.generating);
  const liveSources = useStore((s) => s.liveSources);
  const sourcesOpen = useStore((s) => s.sourcesOpen);
  const setSourcesOpen = useStore((s) => s.setSourcesOpen);
  const setMobileSidebar = useStore((s) => s.setMobileSidebar);
  const showToast = useStore((s) => s.showToast);
  const session = sessions.find((s) => s.id === activeId);
  const lastAssistant = [...messages].reverse().find((m) => m.role === "assistant");
  const sourceCount = generating ? liveSources.length : lastAssistant?.meta?.sources?.length ?? 0;
  const isEmpty = messages.length === 0;

  const exportSession = async () => {
    if (!activeId) return;
    try {
      const text = await api.exportSession(activeId);
      await navigator.clipboard.writeText(text);
      showToast("Диалог скопирован в Markdown", "success");
    } catch (e) {
      showToast(String(e), "error");
    }
  };

  return (
    <div className="chat-view">
      <div className={`hero-backdrop${isEmpty ? " is-visible" : ""}`} aria-hidden="true">
        <span className="hero-backdrop-bloom" />
        <span className="hero-backdrop-rings" />
        <span className="hero-backdrop-stars" />
        <span className="hero-backdrop-fade" />
      </div>
      {!isEmpty && (
        <header className="chat-head">
          <button
            className="icon-btn mobile-menu-inline"
            aria-label="Меню"
            onClick={() => setMobileSidebar(true)}
          >
            <Menu size={17} />
          </button>
          <div className="chat-head-main">
            <h1 className="chat-title">{session?.title ?? "Новый запрос"}</h1>
            <p className="chat-sub">
              {session
                ? `${relativeTime(session.updated_at)} · ${session.message_count} ${pluralRu(session.message_count, "сообщение", "сообщения", "сообщений")}`
                : "Локальный поиск и синтез"}
            </p>
          </div>
          <div className="chat-head-actions">
            {sourceCount > 0 && (
              <button
                className={`source-toggle${sourcesOpen ? " is-open" : ""}`}
                onClick={() => setSourcesOpen(!sourcesOpen)}
              >
                <PanelRight size={15} />
                <span>Источники</span>
                <span className="count">{sourceCount}</span>
              </button>
            )}
            {!generating && activeId && (
              <button className="icon-btn" onClick={exportSession} title="Скопировать диалог в Markdown">
                <Download size={15} />
              </button>
            )}
          </div>
        </header>
      )}
      {isEmpty ? (
        <EmptyState />
      ) : (
        <>
          <MessageStream />
          <div className="composer-dock">
            <Composer />
          </div>
        </>
      )}
    </div>
  );
}
