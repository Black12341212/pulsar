import { useEffect, useRef, useState } from "react";
import { ArrowDown } from "lucide-react";
import { useStore } from "../lib/store";
import { useActiveMessages } from "../lib/useMessages";
import { Message } from "./Message";

export function MessageStream() {
  const activeId = useStore((s) => s.activeId);
  const messages = useActiveMessages();
  const generating = useStore((s) => s.generating);
  const send = useStore((s) => s.send);
  const ref = useRef<HTMLDivElement>(null);
  const [pinned, setPinned] = useState(true);

  const last = messages.at(-1);
  const lastLength = last?.content.length ?? 0;

  useEffect(() => {
    const el = ref.current;
    if (!el || !pinned) return;
    el.scrollTop = el.scrollHeight;
  }, [messages.length, lastLength, pinned]);

  const onScroll = () => {
    const el = ref.current;
    if (!el) return;
    setPinned(el.scrollHeight - el.scrollTop - el.clientHeight < 80);
  };

  return (
    <div className="stream-wrap">
      <div className="stream" ref={ref} onScroll={onScroll}>
        <div className="stream-inner">
          {messages.map((m) => {
            const streaming = generating?.messageId === m.id;
            let retry: (() => void) | undefined;
            if (m.role === "assistant") {
              const idx = messages.indexOf(m);
              const user = [...messages.slice(0, idx)].reverse().find((x) => x.role === "user");
              if (user && !streaming) {
                retry = () => send(user.content, m.meta?.mode ?? "search");
              }
            }
            return (
              <Message
                key={m.id}
                message={m}
                streaming={streaming}
                onRetry={retry}
              />
            );
          })}
          {generating && !messages.some((m) => m.id === generating.messageId) && activeId && (
            <div className="thinking">
              <span className="thinking-pulse" />
              <span>Готовлю запрос…</span>
            </div>
          )}
          <div className="stream-tail" />
        </div>
      </div>
      {!pinned && (
        <button
          className="scroll-bottom"
          onClick={() => {
            setPinned(true);
            const el = ref.current;
            if (el) el.scrollTop = el.scrollHeight;
          }}
          aria-label="К последнему сообщению"
        >
          <ArrowDown size={15} />
        </button>
      )}
    </div>
  );
}
