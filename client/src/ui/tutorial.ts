// Tutorial lessons (GDD section 16 «Обучение», R-TUT-01…05): the «Обучение»
// tab of the scenario screen, the lesson window over the game and its
// completion screen. Pure HTML builders; whether a step is done is decided
// by the core's tutorial tracker (WASM `Game.tutorialStatus`), never here.

import { fill, type Locale } from "../history";

export type Block = "basics" | "optional" | "final";

/** A lesson on the «Обучение» tab (from tutorial.json and the locale). */
export interface LessonCard {
  id: string;
  order: number;
  block: Block;
  name: string;
  about: string;
}

/** `tutorial.json` fields the client reads besides the steps (the tracker has those). */
export interface LessonMeta {
  block: Block;
  order: number;
  name: string;
  about: string;
  summary: string;
  player: number;
  windows?: boolean;
  /** R-TUT-01: `passive` (default) or `ai` — the live AI v1 (lesson 8). */
  opponent?: "passive" | "ai";
}

/** WASM `tutorialStatus()`: what the lesson window shows. */
export interface TutorialStatus {
  index: number;
  total: number;
  finished: boolean;
  id: string | null;
  text: string | null;
  hex: [number, number] | null;
  ui: string | null;
  failed: string | null;
  summary: string;
  passed: string[];
  skipped: string[];
}

/** Stable ids a step may light up (R-TUT-03): element ids or `data-tut` values in the HUD. */
export const TUTORIAL_UI_IDS = [
  "end-phase",
  "layer-supply",
  "layer-zoc",
  "layer-hq",
  "layer-umbrella",
  "layer-objectives",
  "layer-trail",
  "layer-intent",
  "settings",
  "help",
  "save-game",
  "to-menu",
  "prev-unit",
  "next-unit",
  "info-mode",
  "strike",
  "advance",
  "act-reinforce",
  "act-elite",
  "act-transfer",
  "act-pin",
  "act-bombard",
  "act-bridge",
  "act-heli",
  "act-undo",
  "tab-map",
  "tab-purchases",
  "tab-reinforcements",
  "tab-tech",
  "tab-reports",
] as const;

/** The scenario after the basics and the final battle (R-TUT-01). */
export const FIRST_SCENARIO = "golan67";

const BLOCKS: Block[] = ["basics", "optional", "final"];
const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** Passed lessons, kept in the browser (R-TUT-03); no storage → none, lessons still work. */
export const PASSED_KEY = "cl.tutorial.passed";

export function passedLessons(storage: () => Storage): Set<string> {
  try {
    const v = JSON.parse(storage().getItem(PASSED_KEY) ?? "[]") as unknown;
    return new Set(Array.isArray(v) ? v.filter((x): x is string => typeof x === "string") : []);
  } catch {
    return new Set();
  }
}

export function markPassed(storage: () => Storage, id: string): void {
  try {
    const s = passedLessons(storage);
    s.add(id);
    storage().setItem(PASSED_KEY, JSON.stringify([...s].sort()));
  } catch {
    // No storage (private mode): no checkmark, the lesson still counts here.
  }
}

/** The lesson after `id` in order, if any. */
export function nextLesson(lessons: LessonCard[], id: string): LessonCard | null {
  const sorted = [...lessons].sort((a, b) => a.order - b.order);
  const k = sorted.findIndex((l) => l.id === id);
  return k >= 0 ? (sorted[k + 1] ?? null) : null;
}

/** «Сыграть „Голаны-67“» after the last basics lesson and after the final battle. */
export function offersFirstScenario(lessons: LessonCard[], id: string): boolean {
  const me = lessons.find((l) => l.id === id);
  if (!me) return false;
  if (me.block === "final") return true;
  const basics = lessons.filter((l) => l.block === "basics").map((l) => l.order);
  return me.block === "basics" && basics.length > 0 && me.order === Math.max(...basics);
}

/** «Сценарии | Обучение» above the scenario screen's list. */
export function tabsHtml(tab: "scenarios" | "tutorial", ru: Locale): string {
  const t = (k: string) => ru[k] ?? k;
  const b = (id: "scenarios" | "tutorial") =>
    `<button type="button" class="ss-tab${tab === id ? " on" : ""}" id="ss-tab-${id}" data-tut="tab-${id}" role="tab" aria-selected="${tab === id}">${esc(t(`ui.ss.tab.${id}`))}</button>`;
  return `<div class="ss-tabs" role="tablist">${b("scenarios")}${b("tutorial")}</div>`;
}

/** The «Обучение» tab: lessons by block with checkmarks, the selected lesson's card, «Начать урок». */
export function tutorialScreenHtml(lessons: LessonCard[], selected: string, passed: Set<string>, ru: Locale, cancel: boolean): string {
  const t = (k: string) => ru[k] ?? k;
  const sorted = [...lessons].sort((a, b) => a.order - b.order);
  const card = sorted.find((l) => l.id === selected) ?? sorted[0];
  const rows = BLOCKS.flatMap((block) => {
    const ls = sorted.filter((l) => l.block === block);
    if (!ls.length) return [];
    return [
      `<div class="ss-group">${esc(t(`ui.tut.block.${block}`))}</div>`,
      ...ls.map((l) => {
        const on = l.id === card?.id;
        const done = passed.has(l.id);
        return `<button type="button" class="ss-row${on ? " on" : ""}${done ? " done" : ""}" data-lesson="${esc(l.id)}" role="option" aria-selected="${on}">
      <span class="ss-name">${l.order}. ${esc(l.name)}</span><span class="ss-date tut-check" aria-label="${esc(done ? t("ui.tut.passed") : "")}">${done ? "✓" : ""}</span></button>`;
      }),
    ];
  });
  const body = card
    ? `<div class="ss-text tut-card"><b>${esc(fill(t("ui.tut.lesson"), { n: card.order }))}. ${esc(card.name)}</b><i>${esc(t(`ui.tut.block.${card.block}`))}${passed.has(card.id) ? ` · ${esc(t("ui.tut.passed"))} ✓` : ""}</i><p>${esc(card.about)}</p></div>`
    : "";
  return `<div class="ss-panel tut-panel" role="dialog" aria-label="${esc(t("ui.tut.title"))}">${tabsHtml("tutorial", ru)}<div class="ss-list">
      <div class="ss-head"><span>${esc(t("ui.tut.col_lesson"))}</span><span>${esc(t("ui.tut.col_done"))}</span></div>
      <div class="ss-rows" role="listbox">${rows.join("")}</div>
    </div>
    <div class="ss-card">${body}</div>
    <div class="ss-modes tut-note">${esc(t("ui.tut.basics_note"))}</div>
    <div class="ss-buttons">
      <button type="button" id="ss-play"${card ? "" : " disabled"}>${esc(t("ui.tut.start"))}</button>
      ${cancel ? `<button type="button" id="ss-cancel" class="ss-cancel">${esc(t("ui.ss.cancel"))}</button>` : ""}
    </div>
  </div>`;
}

/** R-TUT-03: the lesson window — task, «шаг 3 из 7», «Начать урок заново», «Пропустить шаг». */
export function lessonWindowHtml(lesson: { order: number; name: string }, s: TutorialStatus, ru: Locale, collapsed = false): string {
  const t = (k: string) => ru[k] ?? k;
  const head = `<div class="tut-head"><span class="tut-lesson">${esc(fill(t("ui.tut.lesson"), { n: lesson.order }))}. ${esc(lesson.name)}</span>
    <button type="button" class="tut-fold" id="tut-fold" aria-expanded="${!collapsed}" title="${esc(t(collapsed ? "ui.tut.show" : "ui.tut.hide"))}">${collapsed ? "▾" : "▴"}</button></div>`;
  if (collapsed) return head;
  const progress = `<div class="tut-step">${esc(fill(t("ui.tut.step"), { n: Math.min(s.index + 1, s.total), total: s.total }))}</div>`;
  const task = s.failed
    ? `<p class="tut-text tut-failed"><b>${esc(t("ui.tut.failed"))}.</b> ${esc(t(s.failed))}</p>`
    : `<p class="tut-text">${esc(s.text ? t(s.text) : "")}</p>`;
  const skip = s.failed ? t("ui.tut.continue") : t("ui.tut.skip");
  return `${head}${progress}${task}<div class="tut-buttons">
      <button type="button" id="tut-restart">${esc(t("ui.tut.restart"))}</button>
      <button type="button" id="tut-skip">${esc(skip)}</button>
    </div>`;
}

/** R-TUT-03: the end of a lesson — «чему вы научились» and where to go next. */
export function lessonDoneHtml(lesson: { order: number; name: string }, summary: string, next: LessonCard | null, firstScenario: boolean, ru: Locale): string {
  const t = (k: string) => ru[k] ?? k;
  const buttons = [
    next ? `<button type="button" id="tut-next" data-lesson="${esc(next.id)}">${esc(t("ui.tut.next"))}: ${esc(next.name)}</button>` : "",
    firstScenario ? `<button type="button" id="tut-golan">${esc(t("ui.tut.play_golan"))}</button>` : "",
    `<button type="button" id="tut-menu">${esc(t("ui.tut.to_menu"))}</button>`,
  ].join("");
  return `<h2>${esc(t("ui.tut.done"))}</h2>
    <p class="muted">${esc(fill(t("ui.tut.lesson"), { n: lesson.order }))}. ${esc(lesson.name)}</p>
    <b>${esc(t("ui.tut.learned"))}</b><p class="tut-summary">${esc(t(summary))}</p>
    <div class="menu tut-done">${buttons}</div>`;
}

/** CSS that lights the step's interface element (survives HUD re-renders). */
export function glowCss(ui: string | null): string {
  if (!ui || !/^[a-z0-9-]+$/.test(ui)) return "";
  return `#${ui}, [data-tut="${ui}"] { animation: tut-glow 1.1s ease-in-out infinite alternate; }`;
}
