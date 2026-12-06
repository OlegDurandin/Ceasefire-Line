// «Академия командования» (R-ACAD-01…07): the catalog screen (modules and
// lesson cards with their status), the lesson briefing, the lesson window
// of an academy lesson (task, progress, objectives, explanation, hint modes)
// and the result screen; the player's progress in the browser. Pure HTML
// builders and storage helpers: whether a step or an objective is done is
// decided by the core's tutorial tracker (WASM), never here. The catalog is
// data/academy.json; texts are locale keys `academy.*`.

import { fill, type Locale } from "../history";
import { sourceLines, sourceListHtml } from "../tactical/sources";
import { esc } from "./scenario-screen";
import type { TutorialStatus } from "./tutorial";

/** R-ACAD-02: how much a lesson leads the player. */
export type HintMode = "guided" | "assisted" | "independent";
export const HINT_MODES: readonly HintMode[] = ["guided", "assisted", "independent"];
/** The player's choice: the lesson's own mode, or one mode for every lesson. */
export type HintSetting = "auto" | HintMode;
export const HINT_SETTINGS: readonly HintSetting[] = ["auto", ...HINT_MODES];

/** One lesson of data/academy.json. */
export interface AcademyCard {
  id: string;
  number: number;
  year: number;
  side: string;
  turns: number;
  minutes: number;
  mechanics: string[];
  hints: HintMode;
  status: "available" | "unavailable";
  blocked_by?: string[];
  phase: string;
  image?: string | null;
  /** The map preview, a file in the lesson folder. */
  preview?: string | null;
  /** R-ACAD-03: a training adaptation (an episode smaller than the game's scale): the briefing says so. */
  adaptation?: boolean;
  /**
   * R-ACAD-06: the lesson's sources. The briefing shows them as descriptions in
   * the player's language (`academy.<id>.source.<n>`) with the data's links
   * (designer's decision 2026-12-06 on UI package P2); simplifications are not shown.
   */
  sources?: string[];
  simplifications?: string[];
}

export interface AcademyCatalog {
  mechanics: string[];
  dependencies: { id: string; kind: "content" | "mechanic" | "assets" }[];
  /** R-ACAD-02, R-TUT-05: each module's hint mode, opponent, defeat and balance target. */
  modules: { id: string; hints?: HintMode; opponent?: "passive" | "ai"; defeat?: boolean; win_rate?: [number, number]; lessons: string[] }[];
  lessons: AcademyCard[];
}

/** R-ACAD-04: the core's `tutorialResult()`. */
export type Grade = "unfinished" | "failed" | "partial" | "passed" | "excellent";
export interface LessonResult {
  advice?: string | null;
  finished: boolean;
  grade: Grade;
  score: number;
  steps_passed: number;
  steps_skipped: number;
  steps_total: number;
  objectives_done: string[];
  objectives_total: number;
  outcome: "won" | "lost" | "draw" | null;
}

/** An academy lesson's status line (R-TUT-03 `TutorialStatus` plus R-TUT-02, R-ACAD-02 fields). */
export interface AcademyStatus extends TutorialStatus {
  waiting: boolean;
  explain: string | null;
  focus: [number, number] | null;
  layers: string[];
  lock: string[];
  mode: HintMode;
  objectives: { id: string; text: string; done: boolean }[];
}

// ---------------------------------------------------------------- progress

/** R-ACAD-05: the academy's progress (one key; campaign saves are `cl.save.*`, untouched). */
export const ACADEMY_KEY = "cl.academy.progress";
/** R-ACAD-05: an academy lesson's game in progress (command log), apart from the campaign saves. */
export const ACADEMY_SAVE_PREFIX = "cl.academy.save.";

export interface LessonProgress {
  /** Passed at least once (a later unfinished attempt keeps it). */
  passed: boolean;
  /** An attempt is under way (started, not finished). */
  open: boolean;
  /** 0-based step of the open attempt. */
  step: number;
  attempts: number;
  /** Best score 0…100 and its grade (finished attempts only). */
  best: number | null;
  bestGrade: Grade | null;
}

export interface AcademyProgress {
  version: 1;
  /** The lesson last played. */
  current: string | null;
  lessons: Record<string, LessonProgress>;
  /** Mechanic ids of the passed lessons. */
  mechanics: string[];
  hints: HintSetting;
}

export function emptyProgress(): AcademyProgress {
  return { version: 1, current: null, lessons: {}, mechanics: [], hints: "auto" };
}

const GRADES: readonly Grade[] = ["unfinished", "failed", "partial", "passed", "excellent"];

/** A stored progress, tolerant of damage: what cannot be read is dropped. */
export function parseProgress(raw: string | null): AcademyProgress {
  const p = emptyProgress();
  if (!raw) return p;
  let v: unknown;
  try {
    v = JSON.parse(raw);
  } catch {
    return p;
  }
  if (!v || typeof v !== "object") return p;
  const o = v as Record<string, unknown>;
  if (typeof o.current === "string") p.current = o.current;
  if (HINT_SETTINGS.includes(o.hints as HintSetting)) p.hints = o.hints as HintSetting;
  if (Array.isArray(o.mechanics)) p.mechanics = o.mechanics.filter((m): m is string => typeof m === "string");
  if (o.lessons && typeof o.lessons === "object") {
    for (const [id, l] of Object.entries(o.lessons as Record<string, unknown>)) {
      if (!l || typeof l !== "object") continue;
      const x = l as Record<string, unknown>;
      const num = (k: string) => (typeof x[k] === "number" && Number.isFinite(x[k]) && (x[k] as number) >= 0 ? Math.floor(x[k] as number) : null);
      p.lessons[id] = {
        passed: x.passed === true,
        open: x.open === true,
        step: num("step") ?? 0,
        attempts: num("attempts") ?? 0,
        best: num("best"),
        bestGrade: GRADES.includes(x.bestGrade as Grade) ? (x.bestGrade as Grade) : null,
      };
    }
  }
  return p;
}

/** The stored progress; no storage → a fresh one (the academy still works). */
export function loadProgress(storage: () => Storage): AcademyProgress {
  try {
    return parseProgress(storage().getItem(ACADEMY_KEY));
  } catch {
    return emptyProgress();
  }
}

export function saveProgress(storage: () => Storage, p: AcademyProgress): void {
  try {
    storage().setItem(ACADEMY_KEY, JSON.stringify(p));
  } catch {
    // No storage (private mode): the progress lives until the page closes.
  }
}

const lessonOf = (p: AcademyProgress, id: string): LessonProgress => p.lessons[id] ?? { passed: false, open: false, step: 0, attempts: 0, best: null, bestGrade: null };

/** A new attempt of `id` (not a resumed one): one more attempt, from step 0. */
export function startLesson(p: AcademyProgress, id: string): AcademyProgress {
  const l = lessonOf(p, id);
  return { ...p, current: id, lessons: { ...p.lessons, [id]: { ...l, open: true, step: 0, attempts: l.attempts + 1 } } };
}

/** The open attempt reached step `step`. */
export function stepReached(p: AcademyProgress, id: string, step: number): AcademyProgress {
  const l = lessonOf(p, id);
  if (l.open && l.step === step && p.current === id) return p;
  return { ...p, current: id, lessons: { ...p.lessons, [id]: { ...l, open: true, step } } };
}

/** The attempt ended: a finished lesson is passed, its mechanics learned, the best result kept. */
export function finishLesson(p: AcademyProgress, id: string, r: LessonResult, mechanics: readonly string[]): AcademyProgress {
  const l = lessonOf(p, id);
  const better = r.finished && (l.best === null || r.score > l.best || (r.score === l.best && GRADES.indexOf(r.grade) > GRADES.indexOf(l.bestGrade ?? "unfinished")));
  const passed = l.passed || r.finished;
  return {
    ...p,
    current: id,
    mechanics: r.finished ? [...new Set([...p.mechanics, ...mechanics])] : p.mechanics,
    lessons: {
      ...p.lessons,
      [id]: { ...l, passed, open: false, step: 0, best: better ? r.score : l.best, bestGrade: better ? r.grade : l.bestGrade },
    },
  };
}

export function setHints(p: AcademyProgress, hints: HintSetting): AcademyProgress {
  return { ...p, hints };
}

/** R-ACAD-05 «Сбросить прогресс академии»: the progress and the academy lessons' games — nothing else. */
export function resetAcademy(storage: () => Storage): void {
  try {
    const s = storage();
    const keys: string[] = [];
    for (let i = 0; i < s.length; i++) {
      const k = s.key(i);
      if (k && (k === ACADEMY_KEY || k.startsWith(ACADEMY_SAVE_PREFIX))) keys.push(k);
    }
    for (const k of keys) s.removeItem(k);
  } catch {
    // No storage: nothing was kept.
  }
}

/** R-ACAD-04, R-ACAD-07: the four statuses of a card. */
export type CardState = "not_started" | "in_progress" | "passed" | "unavailable";

export function cardState(c: AcademyCard, p: AcademyProgress): CardState {
  if (c.status !== "available") return "unavailable";
  const l = p.lessons[c.id];
  if (l?.open) return "in_progress";
  if (l?.passed) return "passed";
  return "not_started";
}

/** R-ACAD-02: the mode a lesson plays in. */
export function lessonMode(c: AcademyCard, p: AcademyProgress): HintMode {
  return p.hints === "auto" ? c.hints : p.hints;
}

/** «Продолжить обучение»: the open attempt, else the first playable lesson not passed, else none. */
export function continueTarget(cat: AcademyCatalog, p: AcademyProgress): AcademyCard | null {
  const playable = [...cat.lessons].filter((c) => c.status === "available").sort((a, b) => a.number - b.number);
  const open = playable.find((c) => c.id === p.current && p.lessons[c.id]?.open) ?? playable.find((c) => p.lessons[c.id]?.open);
  return open ?? playable.find((c) => !p.lessons[c.id]?.passed) ?? null;
}

/** The next playable lesson after `id` in the teaching order. */
export function nextPlayable(cat: AcademyCatalog, id: string): AcademyCard | null {
  const me = cat.lessons.find((c) => c.id === id);
  if (!me) return null;
  return [...cat.lessons].sort((a, b) => a.number - b.number).find((c) => c.number > me.number && c.status === "available") ?? null;
}

export function passedCount(cat: AcademyCatalog, p: AcademyProgress): number {
  return cat.lessons.filter((c) => p.lessons[c.id]?.passed).length;
}

// ---------------------------------------------------------------- screens

const two = (n: number) => String(n).padStart(2, "0");
const tt = (ru: Locale) => (k: string) => ru[k] ?? k;

function chips(ids: readonly string[], ru: Locale, learned?: ReadonlySet<string>): string {
  const t = tt(ru);
  return `<ul class="ac-mechs">${ids.map((m) => `<li${learned?.has(m) ? ' class="on"' : ""}>${esc(t(`academy.mech.${m}`))}</li>`).join("")}</ul>`;
}

/** The card picture: the lesson's illustration, else its relief preview, else a plate with the year. */
export type Picture = (c: AcademyCard) => string | null;

function picture(c: AcademyCard, url: string | null, ru: Locale): string {
  const t = tt(ru);
  return url
    ? `<img src="${esc(url)}" alt="" loading="lazy">`
    : `<div class="ac-noimg" aria-hidden="true"><span>${c.year}</span><small>${esc(t(`academy.${c.id}.region`))}</small></div>`;
}

/** R-ACAD-04: the academy screen — title, overall progress, the modules with their lesson cards, continue / reset. */
export function academyScreenHtml(cat: AcademyCatalog, p: AcademyProgress, ru: Locale, pic: Picture, reset: "idle" | "confirm" | "done" = "idle"): string {
  const t = tt(ru);
  const total = cat.lessons.length;
  const done = passedCount(cat, p);
  const playable = cat.lessons.filter((c) => c.status === "available").length;
  const learned = new Set(p.mechanics);
  const next = continueTarget(cat, p);
  const card = (c: AcademyCard) => {
    const state = cardState(c, p);
    const l = p.lessons[c.id];
    const best = l?.best !== null && l?.best !== undefined ? `<span class="ac-best">${esc(fill(t("ui.academy.best"), { score: l.best }))}</span>` : "";
    const why =
      state === "unavailable"
        ? `<p class="ac-why">${esc(t("ui.academy.needs"))}: ${esc((c.blocked_by ?? []).map((d) => t(`academy.dep.${d}`)).join(", "))} · ${esc(c.phase)}</p>`
        : "";
    const tag = state === "unavailable" ? "div" : "button";
    const attrs = state === "unavailable" ? ` aria-disabled="true"` : ` type="button" data-acad="${esc(c.id)}"`;
    return `<${tag} class="ac-card ${state}"${attrs}>
      <div class="ac-pic">${picture(c, pic(c), ru)}<span class="ac-num">${two(c.number)}</span></div>
      <div class="ac-body">
        <b class="ac-name">${esc(t(`academy.${c.id}.name`))}</b>
        <i class="ac-conflict">${esc(t(`academy.${c.id}.conflict`))}, ${c.year}</i>
        ${chips(c.mechanics, ru, learned)}
        <div class="ac-foot"><span class="ac-state">${esc(t(`ui.academy.state.${state}`))}${state === "in_progress" && l ? ` · ${esc(fill(t("ui.academy.at_step"), { n: l.step + 1 }))}` : ""}</span>${best}</div>
        ${why}
      </div>
    </${tag}>`;
  };
  const modules = cat.modules
    .map((m, k) => {
      const ls = m.lessons.map((id) => cat.lessons.find((c) => c.id === id)).filter((c): c is AcademyCard => !!c);
      return `<section class="ac-module"><h3><span>${esc(fill(t("ui.academy.module"), { n: ["I", "II", "III", "IV"][k] ?? String(k + 1) }))}</span> ${esc(t(`academy.module.${m.id}`))}</h3>
        <div class="ac-cards">${ls.map(card).join("")}</div></section>`;
    })
    .join("");
  const hints = HINT_SETTINGS.map(
    (h) => `<button type="button" class="ac-hint${p.hints === h ? " on" : ""}" data-hints="${h}" aria-pressed="${p.hints === h}">${esc(t(`ui.academy.hints.${h}`))}</button>`,
  ).join("");
  const resetHtml =
    reset === "confirm"
      ? `<span class="ac-confirm">${esc(t("ui.academy.reset_confirm"))}</span><button type="button" id="ac-reset-yes">${esc(t("ui.academy.reset_yes"))}</button><button type="button" id="ac-reset-no">${esc(t("ui.academy.reset_no"))}</button>`
      : reset === "done"
        ? `<span class="ac-confirm">${esc(t("ui.academy.reset_done"))}</span>`
        : `<button type="button" id="ac-reset">${esc(t("ui.academy.reset"))}</button>`;
  const pct = total ? Math.round((100 * done) / total) : 0;
  return `<div class="ac-panel" role="dialog" aria-label="${esc(t("academy.title"))}">
    <header class="ac-head">
      <div><h2>${esc(t("academy.title"))}</h2><p class="ac-sub">${esc(t("ui.academy.subtitle"))}</p></div>
      <div class="ac-progress" role="progressbar" aria-valuemin="0" aria-valuemax="${total}" aria-valuenow="${done}">
        <span>${esc(fill(t("ui.academy.progress"), { done, total }))}</span><div class="ac-bar"><i style="width:${pct}%"></i></div>
        <small>${esc(fill(t("ui.academy.playable"), { n: playable }))}</small>
      </div>
    </header>
    <div class="ac-modules">${modules}</div>
    <footer class="ac-footer">
      <div class="ac-hints" role="group" aria-label="${esc(t("ui.academy.hints"))}"><span>${esc(t("ui.academy.hints"))}:</span>${hints}</div>
      <div class="ac-reset">${resetHtml}</div>
      <div class="ss-buttons">
        <button type="button" id="ac-continue"${next ? "" : " disabled"}>${esc(next ? fill(t("ui.academy.continue"), { n: two(next.number) }) : t("ui.academy.all_done"))}</button>
        <button type="button" id="ac-back" class="ss-cancel">${esc(t("ui.ss.cancel"))}</button>
      </div>
    </footer>
  </div>`;
}

/**
 * R-ACAD-06 (designer's decision 2026-12-06 on UI package P2): the lesson's
 * sources at the end of the briefing, folded under «Подробнее: источники» —
 * the same list as on the phone's academy card (a description in the player's
 * language, «англ.» and a Russian title for an English source, links only
 * from the data).
 */
function sourcesBlock(c: AcademyCard, ru: Locale): string {
  const lines = sourceLines(ru, `academy.${c.id}`, c.sources ?? []);
  if (!lines.length) return "";
  const t = tt(ru);
  return `<details class="ac-sources" id="ab-sources"><summary>${esc(fill(t("ui.academy.sources"), { n: lines.length }))}</summary>${sourceListHtml(lines, "")}</details>`;
}

/** R-ACAD-04: the briefing before a lesson — context, date and region, side, goals, victory, mechanics, time. */
export function briefingHtml(c: AcademyCard, ru: Locale, mode: HintMode, objectives: readonly string[], url: string | null, resumable: boolean): string {
  const t = tt(ru);
  const k = (x: string) => t(`academy.${c.id}.${x}`);
  const fact = (label: string, value: string) => `<div><b>${esc(t(label))}:</b> ${esc(value)}</div>`;
  return `<div class="ac-panel ac-brief" role="dialog" aria-label="${esc(k("name"))}">
    <div class="ac-brief-pic">${picture(c, url, ru)}</div>
    <div class="ac-brief-text">
      <p class="ac-kicker">${esc(fill(t("ui.academy.lesson"), { n: two(c.number) }))} · ${esc(k("conflict"))}</p>
      <h2>${esc(k("name"))}</h2>
      <div class="ac-facts">
        ${fact("ui.academy.when", k("period"))}
        ${fact("ui.academy.where", k("region"))}
        ${fact("ui.academy.side", t(`side.${c.side}`))}
        ${fact("ui.academy.length", fill(t("ui.academy.length_value"), { turns: c.turns, minutes: c.minutes }))}
        ${fact("ui.academy.mode", t(`ui.academy.hints.${mode}`))}
      </div>
      <h3>${esc(t("ui.academy.context"))}</h3><p>${esc(k("context"))}</p>
      <h3>${esc(t("ui.academy.goals"))}</h3><ul>${objectives.map((o) => `<li>${esc(t(o))}</li>`).join("")}</ul>
      <h3>${esc(t("ui.academy.victory"))}</h3><p>${esc(k("victory"))}</p>
      <h3>${esc(t("ui.academy.mechanics"))}</h3>${chips(c.mechanics, ru)}
      ${c.adaptation ? `<p class="ac-adapt"><b>${esc(t("ui.academy.adaptation"))}.</b> ${esc(k("adaptation"))}</p>` : ""}
      ${sourcesBlock(c, ru)}
    </div>
    <div class="ss-buttons">
      ${resumable ? `<button type="button" id="ab-resume">${esc(t("ui.academy.resume"))}</button>` : ""}
      <button type="button" id="ab-start">${esc(t(resumable ? "ui.academy.start_over" : "ui.academy.start"))}</button>
      <button type="button" id="ab-back" class="ss-cancel">${esc(t("ui.academy.to_catalog"))}</button>
    </div>
  </div>`;
}

/** R-TUT-02, R-ACAD-02: the lesson window of an academy lesson. `explain` — the explanation is open; `hint` — the task is shown in the independent mode. */
export function academyWindowHtml(c: AcademyCard, s: AcademyStatus, ru: Locale, o: { collapsed: boolean; explain: boolean; hint: boolean }): string {
  const t = tt(ru);
  const name = `${fill(t("ui.academy.lesson"), { n: two(c.number) })}. ${t(`academy.${c.id}.name`)}`;
  const head = `<div class="tut-head"><span class="tut-lesson">${esc(name)}</span>
    <button type="button" class="tut-fold" id="tut-fold" aria-expanded="${!o.collapsed}" title="${esc(t(o.collapsed ? "ui.tut.show" : "ui.tut.hide"))}">${o.collapsed ? "▾" : "▴"}</button></div>`;
  if (o.collapsed) return head;
  const n = Math.min(s.index + 1, s.total);
  const pct = s.total ? Math.round((100 * s.index) / s.total) : 0;
  const progress = `<div class="tut-step"><span>${esc(fill(t("ui.tut.step"), { n, total: s.total }))}</span><span class="ac-mode">${esc(t(`ui.academy.hints.${s.mode}`))}</span></div>
    <div class="ac-bar tut-bar" role="progressbar" aria-valuemin="0" aria-valuemax="${s.total}" aria-valuenow="${s.index}"><i style="width:${pct}%"></i></div>`;
  const showTask = s.mode !== "independent" || o.hint;
  const task = s.failed
    ? `<p class="tut-text tut-failed"><b>${esc(t("ui.tut.failed"))}.</b> ${esc(t(s.failed))}</p>`
    : showTask
      ? `<p class="tut-text">${s.waiting ? `<span class="ac-wait">${esc(t("ui.academy.waiting"))}</span> ` : ""}${esc(s.text ? t(s.text) : "")}</p>`
      : `<p class="tut-text ac-own">${esc(t("ui.academy.own"))}</p>`;
  const explain = o.explain && s.explain ? `<div class="ac-explain" id="tut-explain-text">${esc(t(s.explain))}</div>` : "";
  const objectives = s.objectives.length
    ? `<ul class="ac-objs" aria-label="${esc(t("ui.academy.goals"))}">${s.objectives.map((x) => `<li class="${x.done ? "done" : ""}"><span aria-hidden="true">${x.done ? "☑" : "☐"}</span> ${esc(t(x.text))}</li>`).join("")}</ul>`
    : "";
  const buttons = [
    showTask && !s.waiting && s.attempt ? `<button type="button" id="tut-attempt">${esc(t(s.attempt.text))}</button>` : "",
    s.mode === "independent" && !o.hint && !s.failed ? `<button type="button" id="tut-hint">${esc(t("ui.academy.hint"))}</button>` : "",
    s.explain ? `<button type="button" id="tut-explain" aria-pressed="${o.explain}">${esc(t("ui.academy.explain"))}</button>` : "",
    `<button type="button" id="tut-restart">${esc(t("ui.tut.restart"))}</button>`,
    `<button type="button" id="tut-skip">${esc(s.failed ? t("ui.tut.continue") : t("ui.tut.skip"))}</button>`,
    `<button type="button" id="tut-exit">${esc(t("ui.academy.exit"))}</button>`,
  ].join("");
  return `${head}${progress}${task}${explain}${objectives}<div class="tut-buttons">${buttons}</div>`;
}

/** R-ACAD-04: the result screen — the player's result, the tasks, the mechanics, and apart from them the history. */
export function resultHtml(c: AcademyCard, r: LessonResult, objectives: readonly { id: string; text: string }[], ru: Locale, next: AcademyCard | null): string {
  const t = tt(ru);
  const done = new Set(r.objectives_done);
  const outcome = r.outcome ? `<p class="ac-outcome">${esc(t(`ui.academy.outcome.${r.outcome}`))}</p>` : "";
  const tasks = objectives.map((o) => `<li class="${done.has(o.id) ? "done" : "miss"}"><span aria-hidden="true">${done.has(o.id) ? "✓" : "✗"}</span> ${esc(t(o.text))}</li>`).join("");
  const steps = r.steps_skipped ? `<p class="muted">${esc(fill(t("ui.academy.skipped"), { n: r.steps_skipped }))}</p>` : "";
  const buttons = [
    next ? `<button type="button" id="ar-next" data-acad="${esc(next.id)}">${esc(t("ui.tut.next"))}: ${esc(t(`academy.${next.id}.name`))}</button>` : "",
    `<button type="button" id="ar-replay">${esc(t("ui.academy.replay"))}</button>`,
    `<button type="button" id="ar-catalog">${esc(t("ui.academy.to_catalog"))}</button>`,
  ].join("");
  return `<div class="ac-result">
    <p class="ac-kicker">${esc(fill(t("ui.academy.lesson"), { n: two(c.number) }))}. ${esc(t(`academy.${c.id}.name`))}</p>
    <h2 class="ac-grade ${r.grade}">${esc(t(`ui.academy.grade.${r.grade}`))}</h2>
    ${outcome}
    ${r.advice ? `<p class="tut-failed">${esc(t(r.advice))}</p>` : ""}
    <p class="ac-score">${esc(fill(t("ui.academy.score"), { score: r.score }))}</p>
    <h3>${esc(t("ui.academy.tasks"))}</h3><ul class="ac-tasks">${tasks}</ul>${steps}
    <h3>${esc(t("ui.academy.learned"))}</h3>${chips(r.finished ? c.mechanics : [], ru)}${r.finished ? "" : `<p class="muted">${esc(t("ui.academy.not_learned"))}</p>`}
    <aside class="ac-history"><h3>${esc(t("ui.academy.history"))}</h3><p>${esc(t(`academy.${c.id}.history`))}</p><p class="ac-note">${esc(t("ui.academy.history_note"))}</p></aside>
    <div class="menu tut-done">${buttons}</div>
  </div>`;
}

/** R-ACAD-02: CSS that dims the locked actions (the core refuses them anyway). */
export function lockCss(lock: readonly string[]): string {
  const ids = lock.filter((l) => /^[a-z0-9-]+$/.test(l));
  if (!ids.length) return "";
  return `${ids.map((l) => `#${l}, [data-tut="${l}"]`).join(", ")} { opacity: 0.45; filter: grayscale(0.7); cursor: not-allowed; }`;
}
