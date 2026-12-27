import { locale, t } from "./i18n.svelte";

export function duration(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const r = s % 60;
  return h > 0 ? `${h}:${pad(m)}:${pad(r)}` : `${m}:${pad(r)}`;
}

/** 0:12.4 — for positions in the editor. */
export function position(seconds: number): string {
  const s = Math.max(0, seconds);
  const m = Math.floor(s / 60);
  const r = s - m * 60;
  return `${m}:${r.toFixed(1).padStart(4, "0")}`;
}

function pad(n: number): string {
  return n.toString().padStart(2, "0");
}

const formats = new Map<string, Intl.DateTimeFormat>();

/** A date format in the current language, made once per language. */
function format(name: string, options: Intl.DateTimeFormatOptions): Intl.DateTimeFormat {
  const key = `${locale()} ${name}`;
  let f = formats.get(key);
  if (!f) {
    f = new Intl.DateTimeFormat(locale(), options);
    formats.set(key, f);
  }
  return f;
}

const timeFormat = () => format("time", { hour: "2-digit", minute: "2-digit" });
const recentDayFormat = () => format("recent", { weekday: "long", day: "numeric", month: "long" });
const dayFormat = () => format("day", { day: "numeric", month: "long" });
const oldDayFormat = () => format("old", { day: "numeric", month: "long", year: "numeric" });
const recentOldDayFormat = () => format("recentOld", { weekday: "long", day: "numeric", month: "long", year: "numeric" });

export function time(ms: number): string {
  return timeFormat().format(ms);
}

let dayCacheKey = "";
let todayStart = 0;
let todayYear = 0;
let todayCheckedAt = 0;
const dayCache = new Map<number, string>();

/** "Today", "Yesterday", or a date. Cached per local calendar day so grouping thousands of clips stays fast. */
export function day(ms: number): string {
  const now = Date.now();
  // Refresh midnight anchor when the local day rolls over or language changes (tests may
  // stub timers, so also refresh if wall-clock jumps backward or > 30s elapsed).
  const loc = locale();
  if (now < todayCheckedAt || now - todayCheckedAt > 30_000 || !todayStart) {
    const today = new Date(now);
    const start = new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime();
    const key = `${loc}:${start}`;
    if (key !== dayCacheKey) {
      dayCacheKey = key;
      todayStart = start;
      todayYear = today.getFullYear();
      dayCache.clear();
    }
    todayCheckedAt = now;
  } else if (!dayCacheKey.startsWith(`${loc}:`)) {
    dayCacheKey = `${loc}:${todayStart}`;
    dayCache.clear();
  }
  const d = new Date(ms);
  const y = d.getFullYear();
  const m = d.getMonth();
  const dt = d.getDate();
  const bucket = y * 10000 + m * 100 + dt;
  const cached = dayCache.get(bucket);
  if (cached !== undefined) return cached;
  const dStart = new Date(y, m, dt).getTime();
  const diff = Math.round((todayStart - dStart) / 86_400_000);
  let label: string;
  if (diff === 0) label = t("Today");
  else if (diff === 1) label = t("Yesterday");
  else if (y === todayYear) label = (diff < 7 ? recentDayFormat() : dayFormat()).format(d);
  else label = (diff < 7 ? recentOldDayFormat() : oldDayFormat()).format(d);
  if (dayCache.size > 512) dayCache.clear();
  dayCache.set(bucket, label);
  return label;
}

export function size(bytes: number): string {
  if (bytes >= 1024 ** 3) return `${(bytes / 1024 ** 3).toFixed(1)} GB`;
  if (bytes >= 1024 ** 2) return `${Math.round(bytes / 1024 ** 2)} MB`;
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

export function lengthLabel(seconds: number): string {
  return seconds < 60 ? t("{n} s", { n: seconds }) : t("{n} min", { n: seconds / 60 });
}

/** The choices of a setting, with the one Replix comes with marked as such. */
export function markDefault<const T>(options: readonly { value: T; label: string }[], standard: NoInfer<T>): { value: T; label: string }[] {
  return options.map((o) => (o.value === standard ? { ...o, label: t("{choice} (default)", { choice: o.label }) } : o));
}

/** Readable text colour on top of an accent colour. */
export function onColor(hex: string): string {
  const v = hex.replace("#", "");
  const [r, g, b] = [0, 2, 4].map((i) => parseInt(v.slice(i, i + 2), 16) / 255);
  const lin = (c: number) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
  const lum = 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
  // Whichever of near-black or white contrasts more with the accent.
  const dark = (lum + 0.05) / (0.006 + 0.05);
  const light = 1.05 / (lum + 0.05);
  return dark >= light ? "#121214" : "#ffffff";
}

const GAME_COLORS = ["#b79ca5", "#91aec9", "#aaa2c1", "#c3a78f", "#90b4a9", "#c2b996"];

/** A muted colour per game, the same one every time for the same name. */
export function gameColor(name: string): string {
  let h = 0;
  for (const ch of name) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  return GAME_COLORS[h % GAME_COLORS.length];
}

export function rgba(hex: string, alpha: number): string {
  const v = hex.replace("#", "");
  const [r, g, b] = [0, 2, 4].map((i) => parseInt(v.slice(i, i + 2), 16));
  return `rgba(${r}, ${g}, ${b}, ${alpha})`;
}
