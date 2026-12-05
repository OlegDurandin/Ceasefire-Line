// Options screen, as in Strategic Command (R-UI-04/05; designer, 2026-11-29):
// three columns of switches (Вид, Предпочтения, Искусственный интеллект), a
// row of style pickers with a preview and ▲ ▼ (unit counters, AI turn
// speed), «ОК», «Дополнительно» and «Отмена». «Дополнительно» opens a second
// panel with the settings changed rarely: the language, the war map on zoom
// out, the unused-strikes warning, developer mode and «Сбросить прогресс
// академии». Only what the game does today; fog of war (R-MODE-01, stage 6)
// is shown off. The same screen opens before every new game (start.ts).

import type { Locale } from "../history";
import { AI_SPEEDS, DEFAULT_LANG, EVENT_WINDOWS, LANGS, isOn, SWITCHES, type AiSpeed, type EventWindows, type Lang, type Settings, type Switch } from "../settings";
import { UNIT_STYLES, type UnitStyle } from "../sprites";

export { UNIT_STYLES };

/** The options being edited (applied on «ОК»). */
export interface Options {
  style: UnitStyle;
  aiSpeed: AiSpeed;
  switches: Record<Switch, boolean>;
  /** R-UI-02: developer mode (debug layers); off by default. */
  dev: boolean;
  /** R-UI-07 «Окна событий»: once per game (default), always, notices only. */
  eventWindows: EventWindows;
  /** R-UI-05: interface language. */
  lang: Lang;
  fog?: boolean;
  fogLocked?: boolean;
}

/** `lang` — the language in use now (the address may override the stored one). */
export function optionsFrom(s: Settings, style: UnitStyle, aiSpeed: AiSpeed, lang: Lang = s.lang ?? DEFAULT_LANG): Options {
  return {
    style,
    aiSpeed,
    switches: Object.fromEntries(SWITCHES.map((k) => [k, isOn(s, k)])) as Record<Switch, boolean>,
    dev: s.dev === true,
    eventWindows: s.eventWindows ?? "once",
    lang,
    fog: s.fog === true,
  };
}

/** What «ОК» stores in `cl.settings`. */
export function settingsOf(o: Options): Settings {
  return { ...o.switches, ...(o.fogLocked ? {} : { fog: o.fog === true }), aiSpeed: o.aiSpeed, units: o.style, dev: o.dev, eventWindows: o.eventWindows, lang: o.lang };
}

/** A switch row: id, locale key, value; `null` — not available yet; `value` — a choice of several (a click steps to the next). */
type Row = { id: string; key: string; on: boolean | null; value?: string; locked?: boolean };

/** Column → rows of the main panel. «Показывать ходы и бои» is AI speed ≠ «мгновенно». */
export function columns(o: Options): { key: string; rows: Row[] }[] {
  return [
    {
      key: "ui.opt.view",
      rows: [
        { id: "sideColors", key: "ui.opt.side_colors", on: o.switches.sideColors },
        { id: "summary", key: "ui.opt.summary", on: o.switches.summary },
        { id: "eventWindows", key: "ui.opt.windows", on: o.eventWindows !== "notices", value: `ui.opt.windows.${o.eventWindows}` },
      ],
    },
    {
      key: "ui.opt.prefs",
      rows: [
        { id: "fog", key: "ui.opt.fog", on: o.fog === true, locked: o.fogLocked },
        { id: "undo", key: "ui.opt.undo", on: o.switches.undo },
      ],
    },
    {
      key: "ui.opt.ai",
      rows: [
        { id: "showAi", key: "ui.opt.show_ai", on: o.aiSpeed !== "instant" },
        { id: "trail", key: "ui.opt.trail", on: o.switches.trail },
        { id: "aiMessages", key: "ui.opt.ai_messages", on: o.switches.aiMessages },
      ],
    },
  ];
}

/** Rows of «Дополнительно» (the language is a pair of radio buttons above them). */
export function advancedRows(o: Options): Row[] {
  return [
    { id: "warMap", key: "ui.opt.war_map", on: o.switches.warMap },
    { id: "warnUnused", key: "ui.opt.warn_unused", on: o.switches.warnUnused },
    { id: "dev", key: "ui.opt.dev", on: o.dev },
  ];
}

/** Flips one switch; «Показывать ходы и бои» goes to ×1 or «мгновенно». */
export function toggle(o: Options, id: string): Options {
  if (id === "showAi") return { ...o, aiSpeed: o.aiSpeed === "instant" ? "x1" : "instant" };
  if (id === "fog" && !o.fogLocked) return { ...o, fog: !o.fog };
  if (id === "dev") return { ...o, dev: !o.dev };
  if (id === "eventWindows") return { ...o, eventWindows: EVENT_WINDOWS[(EVENT_WINDOWS.indexOf(o.eventWindows) + 1) % EVENT_WINDOWS.length]! };
  if (id in o.switches) return { ...o, switches: { ...o.switches, [id]: !o.switches[id as Switch] } };
  return o;
}

/** ▲ / ▼ of a picker: the previous / next value, stopping at the ends. */
export function step<T>(values: readonly T[], now: T, dir: -1 | 1): T {
  const i = Math.max(0, values.indexOf(now));
  return values[Math.min(values.length - 1, Math.max(0, i + dir))]!;
}

export function stepStyle(o: Options, dir: -1 | 1): Options {
  return { ...o, style: step(UNIT_STYLES, o.style, dir) };
}

export function stepSpeed(o: Options, dir: -1 | 1): Options {
  return { ...o, aiSpeed: step(AI_SPEEDS, o.aiSpeed, dir) };
}

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

function picker(id: string, title: string, preview: string, caption: string, first: boolean, last: boolean, upLabel: string, downLabel: string): string {
  return `<div class="op-picker"><div class="op-title">${esc(title)}</div>
    <div class="op-pick"><div class="op-preview">${preview}</div>
      <div class="op-arrows"><button type="button" data-step="${id}:-1" aria-label="${esc(upLabel)}"${first ? " disabled" : ""}>▲</button><button type="button" data-step="${id}:1" aria-label="${esc(downLabel)}"${last ? " disabled" : ""}>▼</button></div></div>
    <div class="op-caption">${esc(caption)}</div></div>`;
}

function switchHtml(r: Row, t: (k: string) => string): string {
  const off = r.on === null || r.locked;
  const label = r.locked ? `${t(r.key)} · ${t("ui.fog.next_game")}` : off ? `${t(r.key)} · ${t("ui.opt.later")}` : r.value ? `${t(r.key)}: ${t(r.value)}` : t(r.key);
  return `<button type="button" class="op-switch${r.on ? " on" : ""}" data-switch="${r.id}" role="switch" aria-checked="${!!r.on}"${off ? " disabled" : ""}><span class="op-dot"></span><span class="op-label">${esc(label)}</span></button>`;
}

/** The main panel. `stylePreview` — an <img> (or other markup) of a unit in that style. */
export function optionsHtml(o: Options, ru: Locale, stylePreview: (s: UnitStyle) => string): string {
  const t = (k: string) => ru[k] ?? k;
  const cols = columns(o)
    .map((c) => `<div class="op-col"><div class="op-title">${esc(t(c.key))}</div>${c.rows.map((r) => switchHtml(r, t)).join("")}</div>`)
    .join("");
  const si = UNIT_STYLES.indexOf(o.style);
  const ai = AI_SPEEDS.indexOf(o.aiSpeed);
  const up = t("ui.opt.prev");
  const down = t("ui.opt.next");
  return `<div class="op-panel" role="dialog" aria-label="${esc(t("ui.opt.title"))}">
    <h2 class="op-head">${esc(t("ui.opt.title"))}</h2>
    <div class="op-cols">${cols}</div>
    <div class="op-pickers">
      ${picker("style", t("ui.opt.counters"), stylePreview(o.style), t(`ui.settings.${o.style}`), si <= 0, si >= UNIT_STYLES.length - 1, up, down)}
      ${picker("speed", t("ui.opt.ai_speed"), `<span class="op-speed">${esc(t(`ui.opt.speed.${o.aiSpeed}`))}</span>`, t(`ui.opt.speed_caption.${o.aiSpeed}`), ai <= 0, ai >= AI_SPEEDS.length - 1, up, down)}
    </div>
    <div class="op-buttons"><button type="button" id="op-ok">${esc(t("ui.opt.ok"))}</button><button type="button" id="op-advanced">${esc(t("ui.opt.advanced"))}</button><button type="button" id="op-cancel" class="op-cancel">${esc(t("ui.opt.cancel"))}</button></div>
  </div>`;
}

/** «Сбросить прогресс академии» (R-ACAD-05: only `cl.academy.*`): the button, its confirmation, or the note that it is done. */
export type ResetState = "idle" | "confirm" | "done";

/** The «Дополнительно» panel; its «ОК» goes back to the main panel (the changes apply on the main «ОК»). */
export function advancedHtml(o: Options, ru: Locale, reset: ResetState): string {
  const t = (k: string) => ru[k] ?? k;
  const langs = LANGS.map(
    (l) =>
      `<button type="button" class="op-switch${o.lang === l ? " on" : ""}" data-lang="${l}" role="radio" aria-checked="${o.lang === l}"><span class="op-dot"></span><span class="op-label">${esc(t(`ui.lang.${l}`))}</span></button>`,
  ).join("");
  const resetHtml =
    reset === "confirm"
      ? `<div class="op-confirm"><span>${esc(t("ui.opt.reset_tut_confirm"))}</span><button type="button" id="op-reset-yes">${esc(t("ui.opt.reset_tut_yes"))}</button><button type="button" id="op-reset-no">${esc(t("ui.opt.cancel"))}</button></div>`
      : reset === "done"
        ? `<div class="op-confirm op-done">${esc(t("ui.opt.reset_tut_done"))}</div>`
        : `<button type="button" class="op-action" id="op-reset">${esc(t("ui.opt.reset_tut"))}</button>`;
  return `<div class="op-panel op-advanced" role="dialog" aria-label="${esc(t("ui.opt.advanced_title"))}">
    <h2 class="op-head">${esc(t("ui.opt.advanced_title"))}</h2>
    <div class="op-cols">
      <div class="op-col" role="radiogroup"><div class="op-title">${esc(t("ui.opt.lang"))}</div>${langs}</div>
      <div class="op-col"><div class="op-title">${esc(t("ui.opt.interface"))}</div>${advancedRows(o)
        .map((r) => switchHtml(r, t))
        .join("")}</div>
      <div class="op-col"><div class="op-title">${esc(t("ui.opt.tutorial"))}</div>${resetHtml}</div>
    </div>
    <div class="op-buttons"><button type="button" id="op-back">${esc(t("ui.opt.ok"))}</button></div>
  </div>`;
}
