// Client settings remembered per browser (`cl.settings`; the options screen):
// unit pictures (R-UI-03), how the AI's phase is shown (R-UI-05: speed of
// the AI turn), switches and the interface language (R-UI-05).

import { appStorage } from "./storage";

export type AiSpeed = "x1" | "x2" | "x4" | "instant";
export const AI_SPEEDS: AiSpeed[] = ["x1", "x2", "x4", "instant"];

/** R-UI-07 «Окна событий»: once per game per event id (default), every firing, or notices only. */
export type EventWindows = "once" | "always" | "notices";
export const EVENT_WINDOWS: EventWindows[] = ["once", "always", "notices"];

/**
 * R-UI-07, R-EVT-01 (designer, 2026-11-29): how a fired scenario event is
 * shown. `important` — the event's data flag, `first` — the first firing of
 * its `window_group` (or of its id, without one) in the game (from the core),
 * `hasWindow` — it has a window in events.json. Every firing also goes to
 * «Отчёты».
 */
export function eventShown(mode: EventWindows, important: boolean, first: boolean, hasWindow: boolean): "window" | "notice" {
  if (!important || !hasWindow || mode === "notices") return "notice";
  return mode === "always" || first ? "window" : "notice";
}

/** R-UI-05 (designer, 2026-11-29): interface languages — `data/locale/<lang>.json`, `ru` first. */
export type Lang = "ru" | "en";
export const LANGS: Lang[] = ["ru", "en"];
export const DEFAULT_LANG: Lang = "ru";

/** The interface language: `?lang=` in the address, else the stored one, else Russian. */
export function pickLang(s: Settings, search: string): Lang {
  const url = new URLSearchParams(search).get("lang");
  if (LANGS.includes(url as Lang)) return url as Lang;
  return s.lang ?? DEFAULT_LANG;
}

/**
 * The locale of `lang` over the Russian one: a key missing in the chosen
 * language falls back to `ru` (the first and complete locale).
 */
export function mergeLocale(ru: Record<string, string>, chosen: Record<string, string> | null): Record<string, string> {
  return chosen ? { ...ru, ...chosen } : ru;
}

export interface Settings {
  /** R-UI-05: interface language. */
  lang?: Lang;
  units?: string;
  aiSpeed?: AiSpeed;
  fog?: boolean;
  /** R-UI-07: important scenario events in a window — once per event, always, or notices only. */
  eventWindows?: EventWindows;
  /** R-UI-04: the opponent's phase summary opens by itself. */
  summary?: boolean;
  /** R-UI-05: warn before ending the phase with strikes left. */
  warnUnused?: boolean;
  /** R-UI-05: the «следы хода» layer is on in games against the AI. */
  trail?: boolean;
  /** R-UI-02: zooming out past the lowest zoom opens the war map (and zooming in leaves it). */
  warMap?: boolean;
  /** R-UI-02: developer mode — debug layers («Намерения ИИ»); off unless switched on. */
  dev?: boolean;
  /** R-UI-02 «Цвета сторон»: the wash of the owner's colour over its hexes (the front line stays). */
  sideColors?: boolean;
  /** R-UI-05 «Отмена хода»: Undo / Ctrl+Z. */
  undo?: boolean;
  /** R-UI-05 «Сообщения во время хода ИИ»: notices (scenario messages) pop up in the AI's phase. */
  aiMessages?: boolean;
}

/** Switches of the options screen; all on unless switched off. */
export const SWITCHES = ["summary", "warnUnused", "trail", "warMap", "sideColors", "undo", "aiMessages"] as const;
export type Switch = (typeof SWITCHES)[number];

/** A switch's value, on by default. */
export const isOn = (s: Settings, k: Switch) => s[k] !== false;

/** R-UI-02: developer mode — the stored setting or `?dev=1` in the address (this visit only). */
export function devMode(s: Settings, search: string): boolean {
  return s.dev === true || new URLSearchParams(search).get("dev") === "1";
}

/** Pause before each AI command and how long its combat result stays, ms. */
export interface AiTiming {
  stepMs: number;
  resultMs: number;
  /** The camera follows the action (not at «instant»). */
  follow: boolean;
}

const BASE_STEP_MS = 600;
const BASE_RESULT_MS = 1100;

export function aiTiming(speed: AiSpeed): AiTiming {
  if (speed === "instant") return { stepMs: 0, resultMs: 0, follow: false };
  const k = speed === "x4" ? 4 : speed === "x2" ? 2 : 1;
  return { stepMs: Math.round(BASE_STEP_MS / k), resultMs: Math.round(BASE_RESULT_MS / k), follow: true };
}

export function parseSettings(text: string | null): Settings {
  try {
    const v = JSON.parse(text ?? "{}") as Record<string, unknown>;
    const out: Settings = {};
    if (typeof v.units === "string") out.units = v.units;
    if (LANGS.includes(v.lang as Lang)) out.lang = v.lang as Lang;
    if (AI_SPEEDS.includes(v.aiSpeed as AiSpeed)) out.aiSpeed = v.aiSpeed as AiSpeed;
    for (const k of SWITCHES) if (typeof v[k] === "boolean") out[k] = v[k];
    if (typeof v.fog === "boolean") out.fog = v.fog;
    if (typeof v.dev === "boolean") out.dev = v.dev;
    // R-UI-07: the old switch `windows` (on → once per game, off → notices only).
    if (EVENT_WINDOWS.includes(v.eventWindows as EventWindows)) out.eventWindows = v.eventWindows as EventWindows;
    else if (typeof v.windows === "boolean") out.eventWindows = v.windows ? "once" : "notices";
    return out;
  } catch {
    return {};
  }
}

/** Reads, changes one field and writes back (other fields are kept; the old `windows` is migrated). */
export function storeSetting(key: string, patch: Settings) {
  try {
    const now = parseSettings(appStorage().getItem(key));
    appStorage().setItem(key, JSON.stringify({ ...now, ...patch }));
  } catch {
    // no storage: the choice lasts for this session
  }
}
