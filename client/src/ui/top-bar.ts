// R-UI-04 top bar, as on the approved mock (component «Верхняя панель»):
// left — the active side's flag, name, MPP and NM; centre — NM bars of the
// sides and the section tabs; right — date, day or night, «ход N из M, до
// перемирия K» and the round red «Конец фазы» (Enter); under it a column of
// round buttons: settings, help, save, menu (the map layers are on the action
// bar, as in SC).

import { attrText } from "../explain";
import { fill } from "../log";
import { icon } from "./icons";
import { flagCss } from "../render/flag";

type Locale = Record<string, string>;

export type Tab = "map" | "purchases" | "reinforcements" | "tech" | "reports" | "decisions";
export const TABS: Tab[] = ["map", "purchases", "reinforcements", "tech", "reports"];
// The map layer toggles moved to the action bar (as in SC); re-exported for old imports.
export { LAYERS, type Layer } from "./action-bar";

export interface TopBarData {
  side: string;
  /** CSS background of the side's flag. */
  flag: string;
  mpp: number | null;
  mppTip: string;
  nm: number;
  nmTip: string;
  bars: { name: string; flag: string; pct: number; color: string; active?: boolean }[];
  /** The highlighted tab: «Карта войны» while the war map is open, a panel tab, or none. */
  tab: Tab | null;
  date: string | null;
  /** R-TURN-02: «HH:00» the turn begins at, for turns shorter than half a day; absent — not shown. */
  hour?: string | null;
  night: boolean;
  turn: number;
  lastTurn: number | null;
  ceasefireTip: string;
  /** The game is over: no end of phase. */
  over: boolean;
  replay?: boolean;
  /**
   * R-EVT-02 (stage 4b): the scenario has decisions — the «Решения» tab after
   * «Отчёты», with the number of decisions that can be taken now; absent — no tab.
   */
  decisions?: { available: number; tip: string } | null;
}

/** «Ход 3 из 10 · до перемирия 7»; without a last turn just «Ход 3». */
export function turnLine(turn: number, lastTurn: number | null, ru: Locale): string {
  if (lastTurn === null) return fill(ru["ui.turn_n"] ?? "Turn {n}", { n: turn });
  const of = fill(ru["ui.turn_of"] ?? "Turn {n} of {m}", { n: turn, m: lastTurn });
  return `${of} · ${fill(ru["ui.to_ceasefire_n"] ?? "{k}", { k: Math.max(0, lastTurn - turn) })}`;
}

/** CSS background of a side's flag (scenario.json `sides[].flag`). */
export { flagCss };

export function topBarHtml(d: TopBarData, ru: Locale): string {
  const t = (k: string) => ru[k] ?? k;
  const round = (id: string, name: string, label: string, attrs = "") =>
    `<button type="button" class="hud-round" ${attrs} id="${id}" aria-label="${attrText(label)}" title="${attrText(label)}">${icon(name)}</button>`;
  // As in SC: a big flag disc, «СТОРОНА  72 MPP»; under it a narrow column of
  // both sides' national morale (flag, percent).
  const left = `<div class="tb-left">
      <div class="tb-emblem" aria-hidden="true"><span style="background: ${d.flag}"></span></div>
      <span class="tb-side">${d.side}</span>
      <span class="tb-mpp" title="${attrText(d.mppTip)}">${d.mpp ?? "—"} MPP</span>
    </div>`;
  const nmCol = d.bars.length
    ? `<div class="tb-nmcol" role="group" aria-label="${attrText(t("ui.nm_bars"))}">${d.bars
        .map(
          (b) => `<div class="tb-nmside${b.active ? " on" : ""}" title="${attrText(`${b.name}: NM ${b.pct}%\n${d.nmTip}`)}">
          <span class="tb-nmflag" aria-hidden="true" style="background: ${b.flag}"></span>
          <span class="tb-nmval">${b.pct}%</span></div>`,
        )
        .join("")}</div>`
    : "";
  const bars = d.bars
    .map(
      (b) => `<div class="tb-bar"><span class="tb-flag" aria-hidden="true" style="background: ${b.flag}"></span>
        <div class="tb-meter" role="img" aria-label="${attrText(`${b.name}, NM ${b.pct}%`)}" title="${attrText(`${b.name}: NM ${b.pct}%`)}"><div style="width: ${b.pct}%; background: ${b.color}"></div></div></div>`,
    )
    .join("");
  const shown: Tab[] = d.decisions ? [...TABS, "decisions"] : TABS;
  const tabs = shown
    .map((tab) => {
      const badge = tab === "decisions" && d.decisions?.available ? `<b class="tb-badge">${d.decisions.available}</b>` : "";
      const tip = tab === "decisions" && d.decisions ? ` title="${attrText(d.decisions.tip)}"` : "";
      return `<button type="button" class="tb-tab${d.tab === tab ? " on" : ""}" data-tab="${tab}" data-tut="tab-${tab}" aria-pressed="${d.tab === tab}"${tip}><span aria-hidden="true">▼</span>${t(`ui.${tab}`)}${badge}</button>`;
    })
    .join("");
  const center = `<div class="tb-center">
      <div class="tb-bars" role="group" aria-label="${attrText(t("ui.nm_bars"))}">${bars}</div>
      <nav class="tb-tabs" aria-label="${attrText(t("ui.sections"))}">${tabs}</nav>
    </div>`;
  const right = `<div class="tb-right">
      <span class="tb-date">${d.date ? `${d.date} · ` : ""}${d.hour ? `${d.hour} · ` : ""}${t(d.night ? "ui.night" : "ui.day")}</span>
      <span class="tb-turn" title="${attrText(d.ceasefireTip)}">${turnLine(d.turn, d.lastTurn, ru)}</span>
      ${d.replay ? `<button id="open-replay" type="button">${t("ui.replay.title")}</button>` : ""}
    </div>`;
  const end = d.over
    ? ""
    : `<button type="button" id="end-phase" class="tb-end" aria-label="${attrText(t("ui.end_phase_key"))}" title="${attrText(t("ui.end_phase_key"))}">${icon("end", 26, 3)}</button>`;
  const tools = `<div class="tb-tools" role="toolbar" aria-label="${attrText(t("ui.tools"))}">
      ${round("settings", "settings", t("ui.settings"))}${round("help", "help", t("ui.help"))}${round("save-game", "save", t("ui.save"))}${round("to-menu", "menu", t("ui.menu_tip"))}
    </div>`;
  return left + nmCol + center + right + end + tools;
}
