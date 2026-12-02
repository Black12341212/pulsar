import { useEffect, useState } from "react";
import {
  AlertTriangle,
  Check,
  Copy,
  FolderOpen,
  Gauge,
  Play,
  RefreshCw,
  Square,
  Trash2,
  X,
} from "lucide-react";
import { api, formatBytes, formatDuration } from "../lib/api";
import {
  applyAppearance,
  applyBackdrop,
  applyTheme,
  applyTypography,
  THEMES,
} from "../lib/appearance";
import { useStore } from "../lib/store";
import type { ModelInfo, Settings } from "../lib/types";
import { pluralRu, shortPath } from "../lib/utils";

function Toggle({
  checked,
  onChange,
  label,
  hint,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
  hint?: string;
}) {
  return (
    <label className="toggle-row">
      <span>
        <span className="field-label">{label}</span>
        {hint && <span className="field-hint">{hint}</span>}
      </span>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        className={`toggle${checked ? " is-on" : ""}`}
        onClick={() => onChange(!checked)}
      >
        <span className="toggle-knob" />
      </button>
    </label>
  );
}

export function SettingsDialog() {
  const open = useStore((s) => s.settingsOpen);
  const setOpen = useStore((s) => s.setSettingsOpen);
  const settings = useStore((s) => s.settings);
  const appInfo = useStore((s) => s.appInfo);
  const engine = useStore((s) => s.engine);
  const saveSettings = useStore((s) => s.saveSettings);
  const startEngine = useStore((s) => s.startEngine);
  const stopEngine = useStore((s) => s.stopEngine);
  const restartEngine = useStore((s) => s.restartEngine);
  const showToast = useStore((s) => s.showToast);
  const [form, setForm] = useState<Settings | null>(null);
  const [models, setModels] = useState<ModelInfo[]>([]);
  const [copied, setCopied] = useState(false);
  const [bench, setBench] = useState<Awaited<ReturnType<typeof api.benchmark>> | null>(null);
  const [benchBusy, setBenchBusy] = useState(false);

  useEffect(() => {
    if (!open || !settings) return;
    setForm({ ...settings });
    api.listModels().then(setModels).catch(() => {});
  }, [open, settings]);

  useEffect(() => {
    if (!open && settings) applyAppearance(settings);
  }, [open, settings]);

  if (!open || !form) return null;

  const patch = <K extends keyof Settings>(key: K, value: Settings[K]) =>
    setForm((f) => (f ? { ...f, [key]: value } : f));

  const engineChanged =
    settings &&
    (form.model_path !== settings.model_path ||
      form.ctx_size !== settings.ctx_size ||
      form.gpu_layers !== settings.gpu_layers ||
      form.auto_gpu !== settings.auto_gpu ||
      form.engine_port !== settings.engine_port ||
      form.engine_threads !== settings.engine_threads ||
      form.flash_attention !== settings.flash_attention ||
      form.kv_cache_quant !== settings.kv_cache_quant);

  const save = async () => {
    await saveSettings(form);
    if (engineChanged) {
      await restartEngine();
    }
  };

  const copyPath = async (p: string) => {
    await navigator.clipboard.writeText(p);
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1200);
  };

  const runBench = async () => {
    setBenchBusy(true);
    try {
      setBench(await api.benchmark());
    } catch (error) {
      showToast(String(error), "error");
    } finally {
      setBenchBusy(false);
    }
  };

  const chooseTheme = (theme: string) => {
    patch("theme", theme);
    applyTheme(theme);
  };

  const chooseFont = <K extends "font_ui" | "font_reading" | "font_scale">(
    key: K,
    value: Settings[K],
  ) => {
    const next = { ...form, [key]: value };
    setForm(next);
    applyTypography(next);
  };

  const chooseBackdrop = (value: boolean) => {
    patch("backdrop", value);
    applyBackdrop(value);
  };

  const cancel = () => {
    if (settings) applyAppearance(settings);
    setOpen(false);
  };

  const activeModel = models.find((m) => m.path === form.model_path) ?? models.find((m) => m.active);

  return (
    <div className="modal-layer" onMouseDown={(e) => e.target === e.currentTarget && cancel()}>
      <div className="settings-dialog" role="dialog" aria-modal="true" aria-label="Настройки">
        <header className="dialog-head">
          <div>
            <h2>Настройки</h2>
            <p>Движок, генерация, оформление и данные</p>
          </div>
          <button className="icon-btn" onClick={cancel} aria-label="Закрыть">
            <X size={17} />
          </button>
        </header>

        <div className="dialog-body">
          <section className="settings-section">
            <div className="section-head">
              <h3>Движок</h3>
              <span className={`engine-state state-${engine?.state ?? "stopped"}`}>
                <span className={`status-dot state-${engine?.state ?? "stopped"}${engine?.state === "starting" ? " pulsing" : ""}`} />
                {engine?.state === "ready"
                  ? "готов"
                  : engine?.state === "starting"
                    ? "запускается"
                    : engine?.state === "error"
                      ? "ошибка"
                      : "остановлен"}
              </span>
            </div>
            {engine?.message && <p className="section-note">{engine.message}</p>}
            <div className="engine-controls">
              <button className="btn" onClick={startEngine} disabled={engine?.state === "ready" || engine?.state === "starting"}>
                <Play size={14} /> Запустить
              </button>
              <button className="btn" onClick={stopEngine} disabled={engine?.state === "stopped"}>
                <Square size={12} /> Остановить
              </button>
              <button className="btn" onClick={restartEngine}>
                <RefreshCw size={14} /> Перезапустить
              </button>
              <span className="engine-hint">
                {engine?.gpu ?? "GPU не найден"} {engine?.vram_mb ? `· ${(engine.vram_mb / 1024).toFixed(0)} ГБ` : ""}
                {engine?.ngl
                  ? engine.ngl >= 99
                    ? " · все слои"
                    : ` · ${engine.ngl} ${pluralRu(engine.ngl, "слой", "слоя", "слоёв")}`
                  : ""}
              </span>
            </div>

            <div className="bench-row">
              <button
                className="btn"
                onClick={runBench}
                disabled={benchBusy || engine?.state !== "ready"}
              >
                <Gauge size={14} /> {benchBusy ? "Измеряю…" : "Проверить скорость"}
              </button>
              {bench && (
                <span className="bench-result">
                  промпт {Math.round(bench.prompt_per_second)} ток/с · генерация{" "}
                  {bench.tokens_per_second.toFixed(1)} ток/с
                  {bench.time_to_first_token_ms
                    ? ` · первый токен ${formatDuration(bench.time_to_first_token_ms)}`
                    : ""}
                </span>
              )}
            </div>

            <div className="field-grid">
              <label className="field">
                <span className="field-label">Модель</span>
                <select
                  value={form.model_path ?? ""}
                  onChange={(e) => patch("model_path", e.target.value || null)}
                >
                  {models.length === 0 && <option value="">Модель не найдена</option>}
                  {models.map((m) => (
                    <option key={m.path} value={m.path}>
                      {m.name} — {formatBytes(m.size)}
                    </option>
                  ))}
                </select>
                {activeModel && <span className="field-hint">{shortPath(activeModel.path, 56)}</span>}
              </label>

              <label className="field">
                <span className="field-label">Контекст</span>
                <select value={form.ctx_size} onChange={(e) => patch("ctx_size", Number(e.target.value))}>
                  <option value={4096}>4 096 токенов</option>
                  <option value={8192}>8 192 токена</option>
                  <option value={16384}>16 384 токена</option>
                  <option value={32768}>32 768 токенов</option>
                </select>
              </label>

              <label className="field">
                <span className="field-label">Слоёв на GPU</span>
                <div className="inline-field">
                  <input
                    type="number"
                    min={0}
                    max={99}
                    value={form.gpu_layers ?? 0}
                    disabled={form.auto_gpu}
                    onChange={(e) => patch("gpu_layers", Number(e.target.value))}
                  />
                  <span className="field-hint">
                    {form.auto_gpu
                      ? "авто по свободной видеопамяти"
                      : (form.gpu_layers ?? 0) >= 99
                        ? "все слои"
                        : "слоёв"}
                  </span>
                </div>
              </label>

              <label className="field">
                <span className="field-label">Потоки CPU</span>
                <input
                  type="number"
                  min={1}
                  max={32}
                  value={form.engine_threads}
                  onChange={(e) => patch("engine_threads", Number(e.target.value))}
                />
              </label>

              <label className="field">
                <span className="field-label">Порт движка</span>
                <input
                  type="number"
                  min={1024}
                  max={65535}
                  value={form.engine_port}
                  onChange={(e) => patch("engine_port", Number(e.target.value))}
                />
              </label>

              <div className="field field-toggles">
                <Toggle
                  checked={form.auto_gpu}
                  onChange={(v) => patch("auto_gpu", v)}
                  label="Автоматически выбирать слои"
                  hint="по свободной видеопамяти"
                />
                <Toggle
                  checked={form.flash_attention}
                  onChange={(v) => patch("flash_attention", v)}
                  label="Flash attention"
                />
                <Toggle
                  checked={form.kv_cache_quant}
                  onChange={(v) => patch("kv_cache_quant", v)}
                  label="Квантованный KV-кэш"
                  hint="экономит память"
                />
              </div>
            </div>
          </section>

          <section className="settings-section">
            <div className="section-head">
              <h3>Генерация</h3>
            </div>
            <div className="field-grid">
              <label className="field">
                <span className="field-label">
                  Температура <span className="field-value">{form.temperature.toFixed(2)}</span>
                </span>
                <input
                  type="range"
                  min={0}
                  max={1.5}
                  step={0.05}
                  value={form.temperature}
                  onChange={(e) => patch("temperature", Number(e.target.value))}
                />
                <span className="field-hint">ниже — точнее, выше — свободнее</span>
              </label>
              <label className="field">
                <span className="field-label">
                  Top-p <span className="field-value">{form.top_p.toFixed(2)}</span>
                </span>
                <input
                  type="range"
                  min={0.1}
                  max={1}
                  step={0.01}
                  value={form.top_p}
                  onChange={(e) => patch("top_p", Number(e.target.value))}
                />
              </label>
              <label className="field">
                <span className="field-label">Максимум токенов ответа</span>
                <input
                  type="number"
                  min={256}
                  max={8192}
                  step={256}
                  value={form.max_tokens}
                  onChange={(e) => patch("max_tokens", Number(e.target.value))}
                />
              </label>
            </div>
          </section>

          <section className="settings-section">
            <div className="section-head">
              <h3>Оформление</h3>
              <span className="section-tag">применяется сразу</span>
            </div>
            <div className="theme-grid">
              {THEMES.map((theme) => (
                <button
                  key={theme.id}
                  type="button"
                  className={`theme-card${form.theme === theme.id ? " is-active" : ""}`}
                  onClick={() => chooseTheme(theme.id)}
                  aria-pressed={form.theme === theme.id}
                >
                  <span className="theme-preview" style={{ background: theme.bg }}>
                    <span className="theme-preview-side" style={{ background: theme.surface }} />
                    <span className="theme-preview-line" style={{ background: theme.ink }} />
                    <span className="theme-preview-line short" style={{ background: theme.ink }} />
                    <span className="theme-preview-accent" style={{ background: theme.accent }} />
                  </span>
                  <span className="theme-card-text">
                    <span className="theme-name">{theme.name}</span>
                    <span className="theme-hint">{theme.hint}</span>
                  </span>
                  {form.theme === theme.id && <Check size={13} className="theme-check" />}
                </button>
              ))}
            </div>

            <div className="appearance-toggle">
              <Toggle
                checked={form.backdrop}
                onChange={chooseBackdrop}
                label="Фон стартового экрана"
                hint="мягкое свечение и импульсы за приветствием"
              />
            </div>

            <div className="field-grid appearance-fields">
              <label className="field">
                <span className="field-label">Шрифт интерфейса</span>
                <select
                  value={form.font_ui}
                  onChange={(e) => chooseFont("font_ui", e.target.value)}
                >
                  <option value="system">Системный · Segoe UI</option>
                  <option value="inter">Inter</option>
                </select>
              </label>
              <label className="field">
                <span className="field-label">Шрифт ответов</span>
                <select
                  value={form.font_reading}
                  onChange={(e) => chooseFont("font_reading", e.target.value)}
                >
                  <option value="system">Системный · Georgia</option>
                  <option value="literata">Literata</option>
                </select>
              </label>
              <label className="field">
                <span className="field-label">Размер текста ответов</span>
                <select
                  value={String(form.font_scale)}
                  onChange={(e) => chooseFont("font_scale", Number(e.target.value))}
                >
                  <option value="0.94">Компактный</option>
                  <option value="1">Обычный</option>
                  <option value="1.06">Крупный</option>
                  <option value="1.12">Очень крупный</option>
                </select>
              </label>
            </div>

            <div className="type-preview">
              <p className="type-preview-title">Как устроен пульсар</p>
              <p>
                Пульсар — это быстро вращающаяся нейтронная звезда. Луч проходит через линию
                наблюдения, и мы регистрируем импульс{" "}
                <span className="type-preview-cite">[1]</span>.
              </p>
              <p>
                <strong>Жирный</strong> и <em>курсивный</em> текст, <code>код</code> и цифры 2026.
              </p>
            </div>
          </section>

          <section className="settings-section">
            <div className="section-head">
              <h3>Поиск</h3>
            </div>
            <div className="field-grid">
              <label className="field">
                <span className="field-label">Источников на ответ</span>
                <input
                  type="number"
                  min={3}
                  max={20}
                  value={form.source_count}
                  onChange={(e) => patch("source_count", Number(e.target.value))}
                />
                <span className="field-hint">режим «Поиск»</span>
              </label>
              <label className="field">
                <span className="field-label">Источников в исследовании</span>
                <input
                  type="number"
                  min={6}
                  max={40}
                  value={form.research_sources}
                  onChange={(e) => patch("research_sources", Number(e.target.value))}
                />
                <span className="field-hint">режим «Исследование»</span>
              </label>
              <div className="field field-toggles">
                <Toggle
                  checked={form.search_enabled}
                  onChange={(v) => patch("search_enabled", v)}
                  label="Разрешить поиск в вебе"
                  hint="без ключей и квот"
                />
              </div>
            </div>
            <p className="section-note">
              Pulsar не добавляет собственных лимитов. Внешние поисковые системы могут ограничивать частоту запросов;
              кэш и локальный индекс снижают нагрузку.
            </p>
          </section>

          <section className="settings-section">
            <div className="section-head">
              <h3>Данные</h3>
            </div>
            <div className="path-list">
              {[
                ["Приложение", appInfo?.root],
                ["Данные", appInfo?.data_dir],
                ["Движок", appInfo?.engine_dir],
                ["Модели", appInfo?.models_dir],
              ].map(([label, path]) =>
                path ? (
                  <div className="path-row" key={label}>
                    <span className="path-label">{label}</span>
                    <span className="path-value" title={path}>{shortPath(path, 52)}</span>
                    <button className="icon-btn" onClick={() => copyPath(path)} aria-label={`Скопировать ${label}`}>
                      {copied ? <Check size={13} /> : <Copy size={13} />}
                    </button>
                  </div>
                ) : null,
              )}
            </div>
            <div className="data-actions">
              <button className="btn" onClick={() => api.revealData().catch((e) => showToast(String(e), "error"))}>
                <FolderOpen size={14} /> Открыть папку данных
              </button>
              <button
                className="btn"
                onClick={() =>
                  api.clearData("cache").then(() => showToast("Кэш поиска очищен", "success")).catch((e) => showToast(String(e), "error"))
                }
              >
                <RefreshCw size={14} /> Очистить кэш
              </button>
              <button
                className="btn danger"
                onClick={() => {
                  if (window.confirm("Удалить локальный индекс прочитанных страниц?")) {
                    api.clearData("index").then(() => showToast("Индекс очищен", "success")).catch((e) => showToast(String(e), "error"));
                  }
                }}
              >
                <Trash2 size={14} /> Очистить индекс
              </button>
              <button
                className="btn danger"
                onClick={() => {
                  if (window.confirm("Удалить все сессии и сообщения? Это действие нельзя отменить.")) {
                    api.clearData("history").then(() => window.location.reload()).catch((e) => showToast(String(e), "error"));
                  }
                }}
              >
                <Trash2 size={14} /> Удалить историю
              </button>
            </div>
            <div className="about-line">
              <span>Pulsar {appInfo?.version ?? "0.2.0"}</span>
              <span>{appInfo?.os}</span>
              <span>WebView2 {appInfo?.webview2 ?? "—"}</span>
            </div>
            <p className="section-note subtle">
              <AlertTriangle size={12} /> Всё хранится в одной папке данных. Никаких аккаунтов, облачных вызовов и телеметрии.
            </p>
          </section>
        </div>

        <footer className="dialog-foot">
          <button className="btn" onClick={cancel}>
            Отмена
          </button>
          <button className="btn primary" onClick={save}>
            Сохранить
          </button>
        </footer>
      </div>
    </div>
  );
}
