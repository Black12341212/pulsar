import type { Session } from "./types";

const rtf = new Intl.RelativeTimeFormat("ru", { numeric: "auto" });

export function relativeTime(ts: number): string {
  const diff = ts - Date.now();
  const abs = Math.abs(diff);
  if (abs < 60_000) return "сейчас";
  if (abs < 3_600_000) return rtf.format(Math.round(diff / 60_000), "minute");
  if (abs < 86_400_000) return rtf.format(Math.round(diff / 3_600_000), "hour");
  if (abs < 604_800_000) return rtf.format(Math.round(diff / 86_400_000), "day");
  return new Intl.DateTimeFormat("ru", { day: "numeric", month: "short" }).format(ts);
}

export function fullDate(ts: number): string {
  return new Intl.DateTimeFormat("ru", {
    day: "numeric",
    month: "long",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  }).format(ts);
}

function dayStart(ts: number): number {
  const d = new Date(ts);
  d.setHours(0, 0, 0, 0);
  return d.getTime();
}

export function groupSessions(sessions: Session[]): { label: string; items: Session[] }[] {
  const today = dayStart(Date.now());
  const groups = new Map<string, Session[]>();
  for (const s of sessions) {
    const d = dayStart(s.updated_at);
    const label =
      d === today ? "Сегодня" : d === today - 86_400_000 ? "Вчера" : d > today - 7 * 86_400_000 ? "На этой неделе" : "Ранее";
    const list = groups.get(label) ?? [];
    list.push(s);
    groups.set(label, list);
  }
  return ["Сегодня", "Вчера", "На этой неделе", "Ранее"]
    .filter((label) => groups.has(label))
    .map((label) => ({ label, items: groups.get(label)! }));
}

export function pluralRu(n: number, one: string, few: string, many: string): string {
  const abs = Math.abs(n) % 100;
  const last = abs % 10;
  if (abs > 10 && abs < 20) return many;
  if (last === 1) return one;
  if (last >= 2 && last <= 4) return few;
  return many;
}

export function hostLabel(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "");
  } catch {
    return url;
  }
}

export function shortPath(path: string, max = 44): string {
  if (path.length <= max) return path;
  const parts = path.split(/[\\/]/);
  return `…\\${parts.slice(-2).join("\\")}`;
}

export function citeLabel(index: number): string {
  return `[${index}]`;
}
