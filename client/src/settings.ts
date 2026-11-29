// Client settings remembered per browser (gear button): unit pictures
// (R-UI-03) and how the AI's phase is shown (R-UI-05: speed of the AI turn).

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

export interface Settings {
  units?: string;
  aiSpeed?: AiSpeed;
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
}

/** Switches of the options screen; all on unless switched off. */
export const SWITCHES = ["summary", "warnUnused", "trail", "warMap"] as const;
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
    if (AI_SPEEDS.includes(v.aiSpeed as AiSpeed)) out.aiSpeed = v.aiSpeed as AiSpeed;
    for (const k of SWITCHES) if (typeof v[k] === "boolean") out[k] = v[k];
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
    const now = parseSettings(localStorage.getItem(key));
    localStorage.setItem(key, JSON.stringify({ ...now, ...patch }));
  } catch {
    // no storage: the choice lasts for this session
  }
}
