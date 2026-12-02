import { isTauri } from "./api";
import type { Settings } from "./types";

export interface ThemePreset {
  id: string;
  name: string;
  hint: string;
  bg: string;
  surface: string;
  accent: string;
  ink: string;
}

export const THEMES: ThemePreset[] = [
  {
    id: "pulsar",
    name: "Пульсар",
    hint: "янтарная тьма",
    bg: "#08090b",
    surface: "#0f1216",
    accent: "#e9a544",
    ink: "#eae8e2",
  },
  {
    id: "graphite",
    name: "Графит",
    hint: "холодный синий",
    bg: "#0b0d10",
    surface: "#11151b",
    accent: "#7fb4ff",
    ink: "#e8ecf2",
  },
  {
    id: "taiga",
    name: "Тайга",
    hint: "нефритовый вечер",
    bg: "#08100d",
    surface: "#0e1815",
    accent: "#6fce9f",
    ink: "#e6efe9",
  },
  {
    id: "paper",
    name: "Бумага",
    hint: "тёплый свет",
    bg: "#f4efe4",
    surface: "#faf6ec",
    accent: "#a86412",
    ink: "#241f18",
  },
];

const THEME_KEY = "pulsar.theme";
const BACKDROP_KEY = "pulsar.backdrop";

export function normalizeTheme(value?: string | null): string {
  return THEMES.some((theme) => theme.id === value) ? (value as string) : "pulsar";
}

function themePreset(id: string): ThemePreset {
  return THEMES.find((theme) => theme.id === normalizeTheme(id)) ?? THEMES[0];
}

export function applyTheme(value?: string | null) {
  const theme = themePreset(normalizeTheme(value));
  document.documentElement.dataset.theme = theme.id;
  const meta = document.querySelector('meta[name="theme-color"]');
  if (meta) meta.setAttribute("content", theme.bg);
  try {
    localStorage.setItem(THEME_KEY, theme.id);
  } catch {
    /* storage can be unavailable */
  }
  if (isTauri) {
    void import("@tauri-apps/api/window")
      .then(({ getCurrentWindow }) => getCurrentWindow().setBackgroundColor(theme.bg))
      .catch(() => {});
  }
}

export function applyBackdrop(enabled?: boolean | null) {
  const value = enabled === false ? "off" : "on";
  document.documentElement.dataset.backdrop = value;
  try {
    localStorage.setItem(BACKDROP_KEY, value);
  } catch {
    /* storage can be unavailable */
  }
}

export function applyTypography(
  settings: Pick<Settings, "font_ui" | "font_reading" | "font_scale">,
) {
  const root = document.documentElement;
  root.dataset.fontUi = settings.font_ui === "inter" ? "inter" : "system";
  root.dataset.fontReading = settings.font_reading === "literata" ? "literata" : "system";
  const raw = Number(settings.font_scale);
  const scale = Number.isFinite(raw) ? Math.min(1.12, Math.max(0.92, raw)) : 1;
  root.style.setProperty("--font-scale", String(scale));
  try {
    localStorage.setItem("pulsar.font_ui", root.dataset.fontUi ?? "system");
    localStorage.setItem("pulsar.font_reading", root.dataset.fontReading ?? "system");
    localStorage.setItem("pulsar.font_scale", String(scale));
  } catch {
    /* storage can be unavailable */
  }
}

export function applyAppearance(
  settings: Pick<Settings, "theme" | "font_ui" | "font_reading" | "font_scale" | "backdrop">,
) {
  applyTheme(settings.theme);
  applyTypography(settings);
  applyBackdrop(settings.backdrop);
}