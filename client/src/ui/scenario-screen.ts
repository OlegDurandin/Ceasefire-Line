// Scenario dialog, as in Strategic Command: «Сценарий / Начало» list on a
// dark brown panel (orange rows, the selected one in a gold frame), a
// parchment card with the illustration, facts and the design question,
// buttons «Играть», «Условия победы», «Отмена». The game mode comes from the main menu. Texts are
// locale keys; the card is built from scenario.json and briefing.json (R-UI-07).

import { fill, victoryLines, type BriefingFile, type Locale, type ScenarioFacts } from "../history";
import { parseFlag, type FlagBook, type FlagSpec } from "../render/flag";
import type { DifficultyOverrides } from "./side-screen";

/** What the screen shows about one scenario. */
export interface ScenarioCard {
  id: string;
  name: string;
  /** ISO date, e.g. "1967-06-05". */
  startDate: string | null;
  turns: number | null;
  hexKm: number | null;
  /** Side keys in id order; side 0 moves first (R-TURN-01). */
  sideKeys: string[];
  image: string | null;
  dates: string | null;
  question: string | null;
  /** Victory conditions, ready lines (history.victoryLines). */
  victory: string[];
  /** Side flags in id order (scenario `sides[].flag`, data/flags.json); null — none. */
  sideFlags?: (FlagSpec | null)[];
  /** Side colours in id order ("#rrggbb"), the flag badge without a flag. */
  sideColors?: string[];
  /** R-MODE-02: scenario `sides[].difficulty_scale_easy` in id order (default 1). */
  sideDifficultyScalesEasy?: number[];
  /** R-MODE-02: replacements by AI side and level. */
  difficultyOverrides?: DifficultyOverrides;
  /** `scenario.<id>.short` from the scenario's texts (its locale/ or the common ones); null — none. */
  short?: string | null;
  /** A group of the list (data/scenarios/index.json `groups`): its heading, the row's short name and dates. */
  group?: ScenarioGroupRow;
}

/** How a grouped scenario is listed: under the group's heading, by its short name and its dates. */
export interface ScenarioGroupRow {
  id: string;
  /** The heading, e.g. «Шестидневная война, 1967». */
  name: string;
  /** The row's name, e.g. «Синай». */
  short: string;
  /** ISO dates of the first and the last day. */
  from: string;
  to: string;
}

/** data/scenarios/index.json `groups`. */
export interface ScenarioGroupSpec {
  id: string;
  scenarios: { id: string; from: string; to: string }[];
}

/**
 * Puts the cards of each group together, in the group's order, at the place
 * of the group's first card, and gives them their group rows (names — locale
 * `scenario_group.<id>.name` and `scenario.<id>.short`).
 */
export function groupCards(cards: ScenarioCard[], groups: ScenarioGroupSpec[], ru: Locale): ScenarioCard[] {
  const of = new Map<string, { g: ScenarioGroupSpec; from: string; to: string }>();
  for (const g of groups) for (const m of g.scenarios) of.set(m.id, { g, from: m.from, to: m.to });
  const out: ScenarioCard[] = [];
  const done = new Set<string>();
  for (const c of cards) {
    const hit = of.get(c.id);
    if (!hit) {
      out.push(c);
      continue;
    }
    if (done.has(hit.g.id)) continue;
    done.add(hit.g.id);
    const name = ru[`scenario_group.${hit.g.id}.name`] ?? hit.g.id;
    for (const m of hit.g.scenarios) {
      const card = cards.find((x) => x.id === m.id);
      if (card) out.push({ ...card, group: { id: hit.g.id, name, short: card.short ?? ru[`scenario.${m.id}.short`] ?? card.name, from: m.from, to: m.to } });
    }
  }
  return out;
}

/** Game mode: hotseat, or the side the player takes against the AI. */
export type Mode = { kind: "hotseat" } | { kind: "vs_ai"; side: string };

export const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

const MONTHS = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/** «5 июня 1967» from "1967-06-05" (month names are locale keys `ui.month.gen.*`). */
export function formatDate(iso: string | null, ru: Locale): string {
  const m = iso ? /^(\d{4})-(\d{2})-(\d{2})/.exec(iso) : null;
  if (!m) return "—";
  const month = ru[`ui.month.gen.${MONTHS[Number(m[2]) - 1]}`] ?? m[2]!;
  return `${Number(m[3])} ${month} ${m[1]}`;
}

/** «9–10 июня» (one month), «31 мая – 2 июня», else both dates in full; the group's heading names the year. */
export function formatRange(from: string, to: string, ru: Locale): string {
  const a = /^(\d{4})-(\d{2})-(\d{2})/.exec(from);
  const b = /^(\d{4})-(\d{2})-(\d{2})/.exec(to);
  if (!a || !b) return formatDate(from, ru);
  const month = (m: string) => ru[`ui.month.gen.${MONTHS[Number(m) - 1]}`] ?? m;
  if (a[1] !== b[1]) return `${formatDate(from, ru)} – ${formatDate(to, ru)}`;
  if (a[2] !== b[2]) return `${Number(a[3])} ${month(a[2]!)} – ${Number(b[3])} ${month(b[2]!)}`;
  return a[3] === b[3] ? `${Number(a[3])} ${month(a[2]!)}` : `${Number(a[3])}–${Number(b[3])} ${month(a[2]!)}`;
}

/** The list row of a scenario; grouped ones by short name and dates. */
function row(c: ScenarioCard, selected: boolean, ru: Locale): string {
  const name = c.group ? c.group.short : c.name;
  const date = c.group ? formatRange(c.group.from, c.group.to, ru) : formatDate(c.startDate, ru);
  const label = c.group ? ` aria-label="${esc(`${c.group.name}: ${c.group.short}`)}"` : "";
  return `<button type="button" class="ss-row${selected ? " on" : ""}${c.group ? " sub" : ""}" data-scenario="${esc(c.id)}" role="option" aria-selected="${selected}"${label}>
      <span class="ss-name">${esc(name)}</span><span class="ss-date">${esc(date)}</span></button>`;
}

/** The rows of the list: a group's heading before its first scenario. */
function rowsHtml(cards: ScenarioCard[], selected: string, ru: Locale): { html: string; count: number } {
  let html = "";
  let count = 0;
  let group: string | null = null;
  for (const c of cards) {
    if (c.group && c.group.id !== group) {
      html += `<div class="ss-group" role="presentation">${esc(c.group.name)}</div>`;
      count += 1;
    }
    group = c.group?.id ?? null;
    html += row(c, c.id === selected, ru);
    count += 1;
  }
  return { html, count };
}

/** The right-hand card: illustration, facts, then title, dates and the question (or the victory conditions). */
export function cardHtml(c: ScenarioCard, ru: Locale, view: "about" | "victory", imageUrl: (id: string) => string): string {
  const t = (k: string) => ru[k] ?? k;
  const side = (k: string | undefined) => (k ? (ru[`side.${k}`] ?? k) : "—");
  const fact = (key: string, value: string) => `<div><b>${esc(t(key))}:</b> ${esc(value)}</div>`;
  const facts = [
    fact("ui.ss.turn_length", t("ui.ss.turn_12h")),
    fact("ui.ss.turns", c.turns === null ? "—" : String(c.turns)),
    fact("ui.ss.hex", c.hexKm === null ? "—" : fill(t("ui.ss.km"), { km: c.hexKm })),
    fact("ui.ss.first", side(c.sideKeys[0])),
  ].join("");
  const picture = c.image ? `<img src="${esc(imageUrl(c.image))}" alt="">` : `<div class="ss-noimg">${esc(c.name)}</div>`;
  const body =
    view === "victory"
      ? `<b>${esc(t("ui.ss.victory"))}</b><ul>${c.victory.map((l) => `<li>${esc(l)}</li>`).join("")}</ul>`
      : `<b>${esc(c.name)}</b>${c.dates ? `<i>${esc(c.dates)}${c.turns === null ? "" : ` (${esc(fill(t("ui.ss.n_turns"), { n: c.turns }))})`}</i>` : ""}${c.question ? `<p>${esc(c.question)}</p>` : ""}`;
  return `<div class="ss-photo">${picture}</div><div class="ss-facts">${facts}</div><div class="ss-text">${body}</div>`;
}

/** The whole dialog (inside the title backdrop). */
export function scenarioScreenHtml(cards: ScenarioCard[], selected: string, view: "about" | "victory", ru: Locale, imageUrl: (id: string) => string): string {
  const t = (k: string) => ru[k] ?? k;
  const card = cards.find((c) => c.id === selected) ?? cards[0]!;
  const list = rowsHtml(cards, card.id, ru);
  const rows = list.html + `<div class="ss-empty"></div>`.repeat(Math.max(0, 8 - list.count));
  return `<div class="ss-panel" role="dialog" aria-label="${esc(t("ui.ss.title"))}">
    <div class="ss-list">
      <div class="ss-head"><span>${esc(t("ui.ss.col_name"))}</span><span>${esc(t("ui.ss.col_date"))}</span></div>
      <div class="ss-rows" role="listbox">${rows}</div>
    </div>
    <div class="ss-card">${cardHtml(card, ru, view, imageUrl)}</div>
    <div class="ss-buttons">
      <button type="button" id="ss-play">${esc(t("ui.ss.play"))}</button>
      <button type="button" id="ss-victory" aria-pressed="${view === "victory"}">${esc(t(view === "victory" ? "ui.ss.about" : "ui.ss.victory"))}</button>
      <button type="button" id="ss-cancel" class="ss-cancel">${esc(t("ui.ss.cancel"))}</button>
    </div>
  </div>`;
}

/** The card of scenario `id` from its scenario.json and briefing.json; `ru` — the texts it speaks with (common + its own). */
export function scenarioCard(id: string, sc: string, br: string | null, ru: Locale, suddenDeath: number, flagBook: FlagBook = {}): ScenarioCard {
  const s = JSON.parse(sc) as ScenarioFacts & {
    start_date?: string;
    hex_km?: number;
    sides: { id: number; key: string; flag?: unknown; color?: string; difficulty_scale_easy?: number }[];
    difficulty_overrides?: DifficultyOverrides;
  };
  const b = br ? (JSON.parse(br) as BriefingFile) : null;
  const sides = [...s.sides].sort((a, c) => a.id - c.id);
  const keys = sides.map((x) => x.key);
  const side = (n: number) => ru[`side.${keys[n] ?? ""}`] ?? String(n);
  const place = (h: [number, number]) => ru[`place.${id}.${h[0]}_${h[1]}`] ?? `[${h[0]}, ${h[1]}]`;
  return {
    id,
    name: ru[`scenario.${id}.name`] ?? id,
    short: ru[`scenario.${id}.short`] ?? null,
    startDate: s.start_date ?? null,
    turns: s.last_turn ?? null,
    hexKm: s.hex_km ?? null,
    sideKeys: keys,
    image: b?.image ?? null,
    dates: b ? (ru[b.dates] ?? null) : null,
    question: b ? (ru[b.question] ?? null) : null,
    victory: victoryLines(s, ru, side, place, suddenDeath),
    sideFlags: sides.map((x) => parseFlag(x.flag, flagBook)),
    sideColors: sides.map((x) => x.color ?? "#8a8478"),
    sideDifficultyScalesEasy: sides.map((x) => x.difficulty_scale_easy ?? 1),
    difficultyOverrides: s.difficulty_overrides,
  };
}
