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
import { sourceLines, sourceUrls } from "../tactical/sources";

const esc = (s: string) => s.replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]!);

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

describe("R-ACAD-04: the academy in the main menu and its catalog", () => {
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
    expect(catalog.lessons.filter((c) => c.status === "available")).toHaveLength(12);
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
    expect(cardState({ ...card01, status: "unavailable" }, p)).toBe("unavailable");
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

  it("R-ACAD-06 (P2 decision 2026-12-06): the briefing lists every source in the player's language, links only from the data", () => {
    for (const c of catalog.lessons) {
      const html = briefingHtml(c, ru, c.hints, [], null, false);
      const lines = sourceLines(ru, `academy.${c.id}`, c.sources ?? []);
      expect(lines.length, c.id).toBeGreaterThan(0);
      for (const l of lines) {
        expect(l.described, `${c.id} ${l.id}`).toBe(true);
        expect(en[`academy.${c.id}.source.${l.id}`], `${c.id} ${l.id} en`).toBeTruthy();
        expect(html, c.id).toContain(esc(l.text));
      }
      expect(html).toContain('id="ab-sources"');
      const links = [...html.matchAll(/href="([^"]+)"/g)].map((m) => m[1]!.replace(/&amp;/g, "&"));
      expect(links.sort(), c.id).toEqual(c.sources!.flatMap((s) => sourceUrls(s)).sort());
    }
    // An English-language source is marked «англ.».
    const sela = catalog.lessons.find((c) => c.id === "academy_03_himalayas62")!;
    expect(briefingHtml(sela, ru, sela.hints, [], null, false)).toContain("англ.");
  });

  it("R-ACAD-03, R-ACAD-06: only a training adaptation says so in the briefing; the data's source lines and simplifications stay out of player text", () => {
    const longewala = catalog.lessons.find((c) => c.id === "academy_09_longewala71")!;
    expect(longewala.adaptation).toBe(true);
    expect(briefingHtml(longewala, ru, "assisted", [], null, false)).toContain(ru["ui.academy.adaptation"]);
    expect(card01.adaptation).toBeFalsy();
    const brief = briefingHtml(card01, ru, "guided", lesson01.objectives.map((o) => o.text), null, false);
    expect(brief).not.toContain(ru["ui.academy.adaptation"]);
    for (const c of catalog.lessons) {
      expect(c.sources?.length, c.id).toBeGreaterThan(0);
      expect(c.simplifications?.length, c.id).toBeGreaterThan(0);
      const html = briefingHtml(c, ru, c.hints, [], null, false);
      for (const s of [...c.sources!, ...c.simplifications!]) expect(html, c.id).not.toContain(s);
    }
  });

  it("R-ACAD-02, R-ACAD-07: modules set the hint mode; phases and the lesson 10 dependency follow the GDD", () => {
    const modes = catalog.modules.map((m) => m.hints);
    expect(modes).toEqual(["guided", "assisted", "assisted", "independent"]);
    for (const m of catalog.modules) for (const id of m.lessons) expect(catalog.lessons.find((c) => c.id === id)!.hints).toBe(m.hints);
    const phase = Object.fromEntries(catalog.lessons.map((c) => [c.number, c.phase]));
    expect(phase).toEqual({ 1: "P0", 2: "P1", 3: "P1", 4: "P1", 7: "P1", 8: "P2", 9: "P2", 12: "P2", 5: "P3", 6: "P3", 11: "P3", 10: "P4" });
    // R-ACAD-07: lesson 10 completes the twelve released lessons.
    expect(catalog.lessons.find((c) => c.number === 10)!.blocked_by).toEqual([]);
    expect(catalog.lessons.find((c) => c.number === 5)!.blocked_by).not.toContain("designer_decision");
  });
});

describe("R-ACAD-05: progress in the browser", () => {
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

  it("reset removes the academy only — campaign saves and settings stay", () => {
    const s = memory();
    s.setItem(ACADEMY_KEY, "{}");
    s.setItem(`${ACADEMY_SAVE_PREFIX}academy_01_cyprus74`, "log");
    s.setItem("cl.save.golan67", "campaign");
    s.setItem("cl.settings", "{}");
    resetAcademy(() => s);
    expect(s.getItem(ACADEMY_KEY)).toBeNull();
    expect(s.getItem(`${ACADEMY_SAVE_PREFIX}academy_01_cyprus74`)).toBeNull();
    expect(s.getItem("cl.save.golan67")).toBe("campaign");
    expect(s.getItem("cl.settings")).toBe("{}");
  });

  it("an academy lesson's game is not a campaign save (load screen lists cl.save.*)", () => {
    expect(ACADEMY_SAVE_PREFIX.startsWith("cl.save.")).toBe(false);
  });

  it("continue: the open attempt, else the first playable lesson not passed", () => {
    let p = emptyProgress();
    const released = catalog.lessons.filter((c) => c.status === "available");
    for (const [i, card] of released.entries()) {
      expect(continueTarget(catalog, p)?.id).toBe(card.id);
      expect(nextPlayable(catalog, card.id)?.id ?? null).toBe(released[i + 1]?.id ?? null);
      p = finishLesson(startLesson(p, card.id), card.id, win, card.mechanics);
    }
    expect(continueTarget(catalog, p)).toBeNull();
  });
});

describe("R-TUT-02, R-ACAD-02: the lesson window and hint modes", () => {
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

describe("R-ACAD-04: the result screen", () => {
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

it("R-TUT-02: exposes a localized real attempt only in an active visible task", () => {
  const s: AcademyStatus = { ...status, attempt: { text: "attempt", unit: 2, target: 4 } };
  const loc = { ...ru, attempt: "Попробовать <удар>" };
  const html = academyWindowHtml(card01, s, loc, { collapsed: false, explain: false, hint: false });
  expect(html).toContain('id="tut-attempt"');
  expect(html).toContain("Попробовать &lt;удар&gt;");
  expect(html).not.toContain('"target"');
  for (const hidden of [{ ...s, waiting: true }, { ...s, mode: "independent" as const }]) {
    expect(academyWindowHtml(card01, hidden, loc, { collapsed: false, explain: false, hint: false })).not.toContain('id="tut-attempt"');
  }
});

it("R-ACAD-04: final screen preserves failed-step advice with the points outcome", () => {
  const r: LessonResult = { finished: false, grade: "partial", score: 0, steps_passed: 0, steps_skipped: 0, steps_total: 1, objectives_done: [], objectives_total: 1, outcome: "draw", advice: "retry" };
  const html = resultHtml(card01, r, [], { ...ru, retry: "Проверьте <снабжение>" }, null);
  expect(html).toContain("Проверьте &lt;снабжение&gt;");
  expect(html).toContain(ru["ui.academy.outcome.draw"]);
  expect(html).toContain('id="ar-replay"');
});
