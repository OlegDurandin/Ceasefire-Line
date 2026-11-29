import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import {
  ACADEMY_KEY,
  ACADEMY_SAVE_PREFIX,
  academyScreenHtml,
  academyWindowHtml,
  briefingHtml,
  cardState,
  continueTarget,
  emptyProgress,
  finishLesson,
  lessonMode,
  loadProgress,
  lockCss,
  nextPlayable,
  parseProgress,
  resetAcademy,
  resultHtml,
  saveProgress,
  setHints,
  startLesson,
  stepReached,
  type AcademyCatalog,
  type AcademyStatus,
  type LessonResult,
} from "./academy";
import { MENU_ITEMS, mainMenuHtml } from "./main-menu";
import { refusalKey } from "./refusal";
import { TUTORIAL_UI_IDS } from "./tutorial";

const read = (p: string) => readFileSync(new URL(p, import.meta.url), "utf8");
const ru = JSON.parse(read("../../../data/locale/ru.json")) as Record<string, string>;
const en = JSON.parse(read("../../../data/locale/en.json")) as Record<string, string>;
const catalog = JSON.parse(read("../../../data/academy.json")) as AcademyCatalog;
const lesson01 = JSON.parse(read("../../../data/scenarios/academy_01_cyprus74/tutorial.json")) as {
  objectives: { id: string; text: string }[];
  steps: { lock?: string[] }[];
};

/** A Storage in memory (the browser's is not here). */
function memory(): Storage {
  const m = new Map<string, string>();
  return {
    get length() {
      return m.size;
    },
    key: (i: number) => [...m.keys()][i] ?? null,
    getItem: (k: string) => m.get(k) ?? null,
    setItem: (k: string, v: string) => void m.set(k, String(v)),
    removeItem: (k: string) => void m.delete(k),
    clear: () => m.clear(),
  };
}

const broken = (): Storage => {
  throw new Error("no storage");
};

const win: LessonResult = {
  finished: true,
  grade: "excellent",
  score: 100,
  steps_passed: 7,
  steps_skipped: 0,
  steps_total: 7,
  objectives_done: ["kyrenia", "pass", "linkup", "win"],
  objectives_total: 4,
  outcome: "won",
};

const card01 = catalog.lessons[0]!;

const status: AcademyStatus = {
  index: 1,
  total: 7,
  finished: false,
  id: "kyrenia",
  text: "academy.academy_01_cyprus74.step.kyrenia",
  hex: [3, 1],
  ui: null,
  failed: null,
  summary: "academy.academy_01_cyprus74.summary",
  passed: ["select"],
  skipped: [],
  waiting: false,
  explain: "academy.academy_01_cyprus74.explain.kyrenia",
  focus: null,
  layers: [],
  lock: ["end-phase"],
  mode: "guided",
  objectives: lesson01.objectives.map((o, k) => ({ ...o, done: k === 0 })),
};

describe("R-TUT-06: the academy in the main menu and its catalog", () => {
  it("has its own main menu item, «Академия командования» / «Command Academy»", () => {
    expect(MENU_ITEMS).toContain("academy");
    expect(ru["ui.mm.academy"]).toBe("Академия командования");
    expect(en["ui.mm.academy"]).toBe("Command Academy");
    expect(mainMenuHtml("academy", ru)).toContain('id="mm-academy"');
  });

  it("shows 12 cards in 4 modules with their statuses, and the continue button", () => {
    const html = academyScreenHtml(catalog, emptyProgress(), ru, () => null);
    expect(html.match(/class="ac-card /g)).toHaveLength(12);
    expect(html.match(/class="ac-module"/g)).toHaveLength(4);
    expect(html).toContain(ru["ui.academy.state.not_started"]);
    expect(html).toContain(ru["ui.academy.state.unavailable"]);
    // Only the playable lesson is a button.
    expect(html.match(/data-acad="/g)).toHaveLength(catalog.lessons.filter((c) => c.status === "available").length);
    expect(html).toContain('id="ac-continue"');
    expect(html).toContain("Кипрский конфликт, 1974");
  });

  it("card states: not started, in progress, passed, unavailable", () => {
    let p = emptyProgress();
    expect(cardState(card01, p)).toBe("not_started");
    p = startLesson(p, card01.id);
    expect(cardState(card01, p)).toBe("in_progress");
    p = finishLesson(p, card01.id, win, card01.mechanics);
    expect(cardState(card01, p)).toBe("passed");
    expect(cardState(catalog.lessons[1]!, p)).toBe("unavailable");
  });

  it("every locale key the screens use exists in ru and en", () => {
    const html = [
      academyScreenHtml(catalog, emptyProgress(), ru, () => null, "confirm"),
      briefingHtml(card01, ru, "guided", lesson01.objectives.map((o) => o.text), null, true),
      academyWindowHtml(card01, status, ru, { collapsed: false, explain: true, hint: false }),
      resultHtml(card01, win, lesson01.objectives, ru, null),
    ].join("");
    // Untranslated keys would show as themselves.
    expect(html.match(/[a-z_.]*(ui\.academy\.|academy\.academy_)[a-z0-9_.]*/g) ?? []).toEqual([]);
    for (const k of Object.keys(ru).filter((k) => k.startsWith("ui.academy.") || k.startsWith("academy."))) expect(en[k], k).toBeTruthy();
  });
});

describe("R-TUT-10: progress in the browser", () => {
  it("is saved and restored", () => {
    const s = memory();
    let p = startLesson(emptyProgress(), card01.id);
    p = stepReached(p, card01.id, 3);
    p = setHints(p, "independent");
    saveProgress(() => s, p);
    const back = loadProgress(() => s);
    expect(back.current).toBe(card01.id);
    expect(back.lessons[card01.id]).toMatchObject({ open: true, step: 3, attempts: 1, passed: false });
    expect(back.hints).toBe("independent");
  });

  it("keeps the best result, counts attempts, learns the mechanics of finished lessons only", () => {
    let p = startLesson(emptyProgress(), card01.id);
    p = finishLesson(p, card01.id, { ...win, grade: "partial", score: 50 }, card01.mechanics);
    p = startLesson(p, card01.id);
    p = finishLesson(p, card01.id, win, card01.mechanics);
    p = startLesson(p, card01.id);
    p = finishLesson(p, card01.id, { ...win, finished: false, grade: "failed", score: 25 }, card01.mechanics);
    const l = p.lessons[card01.id]!;
    expect(l).toMatchObject({ attempts: 3, best: 100, bestGrade: "excellent", passed: true, open: false });
    expect(new Set(p.mechanics)).toEqual(new Set(card01.mechanics));
    const fresh = finishLesson(emptyProgress(), card01.id, { ...win, finished: false, grade: "failed" }, card01.mechanics);
    expect(fresh.mechanics).toEqual([]);
    expect(fresh.lessons[card01.id]!.passed).toBe(false);
  });

  it("survives damaged storage and no storage at all", () => {
    expect(parseProgress("{not json")).toEqual(emptyProgress());
    expect(parseProgress(JSON.stringify({ lessons: { x: { step: -3, attempts: "a", passed: true } }, hints: "loud" }))).toMatchObject({
      hints: "auto",
      lessons: { x: { step: 0, attempts: 0, passed: true } },
    });
    expect(loadProgress(broken)).toEqual(emptyProgress());
    expect(() => saveProgress(broken, emptyProgress())).not.toThrow();
    expect(() => resetAcademy(broken)).not.toThrow();
  });

  it("reset removes the academy only — campaign saves, settings and the old lessons stay", () => {
    const s = memory();
    s.setItem(ACADEMY_KEY, "{}");
    s.setItem(`${ACADEMY_SAVE_PREFIX}academy_01_cyprus74`, "log");
    s.setItem("cl.save.golan67", "campaign");
    s.setItem("cl.settings", "{}");
    s.setItem("cl.tutorial.passed", "[]");
    resetAcademy(() => s);
    expect(s.getItem(ACADEMY_KEY)).toBeNull();
    expect(s.getItem(`${ACADEMY_SAVE_PREFIX}academy_01_cyprus74`)).toBeNull();
    expect(s.getItem("cl.save.golan67")).toBe("campaign");
    expect(s.getItem("cl.settings")).toBe("{}");
    expect(s.getItem("cl.tutorial.passed")).toBe("[]");
  });

  it("an academy lesson's game is not a campaign save (load screen lists cl.save.*)", () => {
    expect(ACADEMY_SAVE_PREFIX.startsWith("cl.save.")).toBe(false);
  });

  it("continue: the open attempt, else the first playable lesson not passed", () => {
    let p = emptyProgress();
    expect(continueTarget(catalog, p)?.id).toBe(card01.id);
    p = finishLesson(startLesson(p, card01.id), card01.id, win, card01.mechanics);
    expect(continueTarget(catalog, p)).toBeNull();
    expect(nextPlayable(catalog, card01.id)).toBeNull();
  });
});

describe("R-TUT-07/08: the lesson window and hint modes", () => {
  it("guided: task, progress, explanation, objectives, restart, skip, exit", () => {
    const html = academyWindowHtml(card01, status, ru, { collapsed: false, explain: true, hint: false });
    expect(html).toContain(ru["academy.academy_01_cyprus74.step.kyrenia"]);
    expect(html).toContain("Шаг 2 из 7");
    expect(html).toContain('id="tut-explain-text"');
    expect(html).toContain("☑");
    for (const id of ["tut-restart", "tut-skip", "tut-exit", "tut-explain"]) expect(html).toContain(`id="${id}"`);
  });

  it("independent: the task only on request", () => {
    const s = { ...status, mode: "independent" as const };
    const hidden = academyWindowHtml(card01, s, ru, { collapsed: false, explain: false, hint: false });
    expect(hidden).not.toContain(ru["academy.academy_01_cyprus74.step.kyrenia"]);
    expect(hidden).toContain('id="tut-hint"');
    expect(academyWindowHtml(card01, s, ru, { collapsed: false, explain: false, hint: true })).toContain(ru["academy.academy_01_cyprus74.step.kyrenia"]);
  });

  it("the lesson's mode, or the player's for every lesson", () => {
    expect(lessonMode(card01, emptyProgress())).toBe("guided");
    expect(lessonMode(card01, setHints(emptyProgress(), "assisted"))).toBe("assisted");
  });

  it("locks are known interface ids, dimmed by CSS, and the core's refusal is translated", () => {
    for (const st of lesson01.steps) for (const l of st.lock ?? []) expect(TUTORIAL_UI_IDS).toContain(l);
    expect(lockCss(["end-phase"])).toContain("#end-phase");
    expect(lockCss(["bad id;"])).toBe("");
    expect(lockCss([])).toBe("");
    expect(refusalKey("tutorial lock: end-phase")).toBe("refusal.tutorial_lock");
    expect(ru["refusal.tutorial_lock"]).toBeTruthy();
  });
});

describe("R-TUT-09: the result screen", () => {
  it("result, tasks, mechanics and the history apart; next / replay / catalog", () => {
    const html = resultHtml(card01, { ...win, objectives_done: ["kyrenia"], grade: "partial", score: 25 }, lesson01.objectives, ru, card01);
    expect(html).toContain(ru["ui.academy.grade.partial"]);
    expect(html).toContain("✓");
    expect(html).toContain("✗");
    expect(html).toContain('class="ac-history"');
    expect(html).toContain(ru["ui.academy.history_note"]);
    for (const id of ["ar-next", "ar-replay", "ar-catalog"]) expect(html).toContain(`id="${id}"`);
  });
});
