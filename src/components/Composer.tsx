import { useEffect, useRef, useState } from "react";
import { ArrowUp, Square } from "lucide-react";
import { useStore } from "../lib/store";
import type { ChatMode } from "../lib/types";
import { pluralRu } from "../lib/utils";

const MODES: { id: ChatMode; label: string; hint: string }[] = [
  { id: "answer", label: "Ответ", hint: "локальная модель, без веба" },
  { id: "search", label: "Поиск", hint: "один проход по открытому вебу" },
  { id: "research", label: "Исследование", hint: "несколько запросов и глубокое чтение" },
];

export function Composer({ variant = "docked" }: { variant?: "docked" | "hero" }) {
  const [value, setValue] = useState("");
  const ref = useRef<HTMLTextAreaElement>(null);
  const mode = useStore((s) => s.mode);
  const setMode = useStore((s) => s.setMode);
  const send = useStore((s) => s.send);
  const cancel = useStore((s) => s.cancel);
  const generating = useStore((s) => s.generating);
  const engine = useStore((s) => s.engine);
  const settings = useStore((s) => s.settings);

  const ready = engine?.state === "ready";
  const busy = !!generating;

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.style.height = "0px";
    el.style.height = `${Math.min(el.scrollHeight, 220)}px`;
  }, [value]);

  useEffect(() => {
    const focus = () => ref.current?.focus();
    window.addEventListener("pulsar:focus-composer", focus);
    return () => window.removeEventListener("pulsar:focus-composer", focus);
  }, []);

  const submit = () => {
    if (busy || !value.trim()) return;
    const text = value;
    setValue("");
    send(text, mode);
  };

  const onKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
      e.preventDefault();
      submit();
    }
  };

  const hint = MODES.find((m) => m.id === mode)?.hint;
  const sourceCount = mode === "research" ? settings?.research_sources ?? 16 : settings?.source_count ?? 8;

  return (
    <div className={`composer-wrap${variant === "hero" ? " composer-hero" : ""}`}>
      <div className={`composer${busy ? " is-busy" : ""}`}>
        <textarea
          ref={ref}
          value={value}
          onChange={(e) => setValue(e.target.value)}
          onKeyDown={onKeyDown}
          rows={1}
          placeholder={
            mode === "research"
              ? "Опишите вопрос — Pulsar разложит его на запросы и прочитает источники…"
              : "Спросите или поручите исследование…"
          }
          aria-label="Запрос"
        />
        <div className="composer-bar">
          <div className="mode-switch" role="tablist" aria-label="Режим ответа">
            {MODES.map((m) => (
              <button
                key={m.id}
                role="tab"
                aria-selected={mode === m.id}
                className={`mode-btn${mode === m.id ? " is-active" : ""}`}
                onClick={() => setMode(m.id)}
                title={m.hint}
              >
                {m.label}
              </button>
            ))}
          </div>
          <div className="composer-right">
            {mode !== "answer" && (
              <span className="composer-scope" title="Максимум источников на ответ">
                до {sourceCount} {pluralRu(sourceCount, "источника", "источников", "источников")}
              </span>
            )}
            {busy ? (
              <button className="send-btn stop" onClick={cancel} aria-label="Остановить" title="Остановить">
                <Square size={12} fill="currentColor" />
              </button>
            ) : (
              <button
                className="send-btn"
                onClick={submit}
                disabled={!value.trim() || !ready}
                aria-label="Отправить"
                title={ready ? "Отправить (Enter)" : "Движок ещё не готов"}
              >
                <ArrowUp size={17} />
              </button>
            )}
          </div>
        </div>
      </div>
      <div className="composer-meta">
        <span className="composer-engine">
          <span className={`status-dot${engine?.state === "starting" ? " pulsing" : ""} state-${engine?.state ?? "stopped"}`} />
          {engine?.state === "ready"
            ? `${engine.model ?? "Qwen3-4B"} · ${((engine.ctx ?? 8192) / 1024) | 0}K`
            : engine?.state === "starting"
              ? "Движок загружается…"
              : "Движок не запущен"}
        </span>
        <span className="composer-hint">{hint}</span>
        <span className="composer-key">Enter — отправить · Shift+Enter — строка</span>
      </div>
    </div>
  );
}
