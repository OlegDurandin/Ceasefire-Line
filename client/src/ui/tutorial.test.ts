import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { actionBarHtml, ACTIONS, type ActionState } from "./action-bar";
import { scenarioScreenHtml } from "./scenario-screen";
import { topBarHtml, LAYERS } from "./top-bar";
import {
  glowCss,
  lessonDoneHtml,
  lessonWindowHtml,
  markPassed,
  nextLesson,
  offersFirstScenario,
  passedLessons,
  PASSED_KEY,
  tabsHtml,
  TUTORIAL_UI_IDS,
  tutorialScreenHtml,
  type LessonCard,
  type TutorialStatus,
} from "./tutorial";

const ru = JSON.parse(readFileSync(new URL("../../../data/locale/ru.json", import.meta.url), "utf8")) as Record<string, string>;

const lessons: LessonCard[] = [
  { id: "tut_2", order: 2, block: "basics", name: "ZOC и местность", about: "обход" },
  { id: "tut_1", order: 1, block: "basics", name: "Интерфейс и движение", about: "дорога" },
  { id: "tut_3", order: 3, block: "basics", name: "Бой", about: "прорыв" },
  { id: "tut_4", order: 4, block: "optional", name: "Окопы", about: "ночь" },
  { id: "tut_8", order: 8, block: "final", name: "Итоговый бой", about: "ИИ" },
];

const status: TutorialStatus = {
  index: 2,
  total: 7,
  finished: false,
  id: "attack",
  text: "tut.3.attack",
  hex: [5, 5],
  ui: "strike",
  failed: null,
  summary: "tut.3.summary",
  passed: ["select", "forecast"],
  skipped: [],
};

/** In-memory Storage. */
function memory(): Storage {
  const m = new Map<string, string>();
  return {
    get length() {
      return m.size;
    },
    clear: () => m.clear(),
    getItem: (k) => m.get(k) ?? null,
    key: (i) => [...m.keys()][i] ?? null,
    removeItem: (k) => void m.delete(k),
    setItem: (k, v) => void m.set(k, v),
  };
}

describe("tutorial tab (R-TUT-01, R-TUT-03)", () => {
  it("groups lessons by block in order, with checkmarks for passed ones", () => {
    const html = tutorialScreenHtml(lessons, "tut_2", new Set(["tut_1"]), ru, true);
    const order = ["tut_1", "tut_2", "tut_3", "tut_4", "tut_8"].map((id) => html.indexOf(`data-lesson="${id}"`));
    expect(order.every((x, k) => x > 0 && (k === 0 || x > order[k - 1]!))).toBe(true);
    expect(html.indexOf("Основы")).toBeLessThan(html.indexOf('data-lesson="tut_1"'));
    expect(html.indexOf("Дополнительные уроки")).toBeLessThan(html.indexOf('data-lesson="tut_4"'));
    expect(html.indexOf("Итоговый бой")).toBeLessThan(html.indexOf('data-lesson="tut_8"'));
    expect(html).toMatch(/class="ss-row done" data-lesson="tut_1"[\s\S]*?✓/);
    expect(html).toMatch(/class="ss-row on" data-lesson="tut_2"/);
    expect(html).toContain("Урок 2. ZOC и местность");
    expect(html).toContain('id="ss-play"');
    expect(html).toContain("ss-cancel");
    expect(html).toMatch(/class="ss-tab on" id="ss-tab-tutorial"/);
  });

  it("the scenario screen carries the same tab strip", () => {
    const card = { id: "golan67", name: "Голаны-67", startDate: null, turns: 4, hexKm: 5, sideKeys: ["isr", "syr"], image: null, dates: null, question: null, victory: [] };
    const html = scenarioScreenHtml([card], "golan67", { kind: "hotseat" }, "about", ru, (x) => x, false, tabsHtml("scenarios", ru));
    expect(html).toMatch(/class="ss-tab on" id="ss-tab-scenarios"/);
    expect(html).toContain(">Обучение<");
  });

  it("next lesson, and «Голаны-67» after the last basics lesson and the final battle", () => {
    expect(nextLesson(lessons, "tut_1")?.id).toBe("tut_2");
    expect(nextLesson(lessons, "tut_8")).toBeNull();
    expect(offersFirstScenario(lessons, "tut_3")).toBe(true);
    expect(offersFirstScenario(lessons, "tut_8")).toBe(true);
    expect(offersFirstScenario(lessons, "tut_2")).toBe(false);
    expect(offersFirstScenario(lessons, "tut_4")).toBe(false);
  });

  it("passed lessons live in storage; without storage lessons still work", () => {
    const s = memory();
    markPassed(() => s, "tut_2");
    markPassed(() => s, "tut_1");
    expect([...passedLessons(() => s)]).toEqual(["tut_1", "tut_2"]);
    expect(s.getItem(PASSED_KEY)).toBe('["tut_1","tut_2"]');
    const none = () => {
      throw new Error("SecurityError");
    };
    expect(() => markPassed(none, "tut_1")).not.toThrow();
    expect(passedLessons(none).size).toBe(0);
    s.setItem(PASSED_KEY, "not json");
    expect(passedLessons(() => s).size).toBe(0);
  });
});

describe("lesson window (R-TUT-03)", () => {
  it("task, «шаг 3 из 7», restart and skip always there", () => {
    const html = lessonWindowHtml({ order: 3, name: "Бой" }, status, ru);
    expect(html).toContain("Урок 3. Бой");
    expect(html).toContain("Шаг 3 из 7");
    expect(html).toContain(ru["tut.3.attack"]!);
    expect(html).toContain('id="tut-restart"');
    expect(html).toContain('id="tut-skip"');
    expect(html).toContain("Пропустить шаг");
  });

  it("a failed outcome explains and offers to restart or continue (R-TUT-04)", () => {
    const html = lessonWindowHtml({ order: 3, name: "Бой" }, { ...status, failed: "tut.3.attack_fail" }, ru);
    expect(html).toContain(ru["tut.3.attack_fail"]!);
    expect(html).toContain("Начать урок заново");
    expect(html).toContain("Продолжить");
  });

  it("folds to its title", () => {
    const html = lessonWindowHtml({ order: 3, name: "Бой" }, status, ru, true);
    expect(html).toContain("tut-fold");
    expect(html).not.toContain("tut-restart");
  });

  it("completion: what was learned, next lesson, «Сыграть „Голаны-67“»", () => {
    const html = lessonDoneHtml({ order: 3, name: "Бой" }, "tut.3.summary", lessons[3]!, true, ru);
    expect(html).toContain("Урок пройден");
    expect(html).toContain("Чему вы научились");
    expect(html).toContain(ru["tut.3.summary"]!);
    expect(html).toMatch(/id="tut-next" data-lesson="tut_4"/);
    expect(html).toContain("Сыграть «Голаны-67»");
    const last = lessonDoneHtml({ order: 8, name: "Итог" }, "tut.3.summary", null, false, ru);
    expect(last).not.toContain("tut-next");
    expect(last).not.toContain("tut-golan");
    expect(last).toContain('id="tut-menu"');
  });

  it("the glow targets an element id or a data-tut attribute; nothing for junk", () => {
    expect(glowCss("end-phase")).toContain('#end-phase, [data-tut="end-phase"]');
    expect(glowCss(null)).toBe("");
    expect(glowCss('x"] body {')).toBe("");
  });
});

describe("stable ids of the HUD (R-TUT-02)", () => {
  const states = Object.fromEntries(ACTIONS.map((a) => [a, { enabled: true, tip: "" }])) as Record<(typeof ACTIONS)[number], ActionState>;
  const hud =
    topBarHtml(
      {
        side: "Мерид",
        flag: "red",
        mpp: 0,
        mppTip: "",
        nm: 85,
        nmTip: "",
        bars: [],
        tab: "map",
        date: null,
        night: false,
        turn: 1,
        lastTurn: 4,
        ceasefireTip: "",
        layers: new Set(),
        over: false,
      },
      ru,
    ) + actionBarHtml(states, "unit", ru);
  const dynamic = new Set(["strike", "advance"]);

  it("every id a step may light up exists in the top bar or action bar (or is a combat button)", () => {
    for (const id of TUTORIAL_UI_IDS) {
      if (dynamic.has(id)) continue;
      expect(hud.includes(`id="${id}"`) || hud.includes(`data-tut="${id}"`), id).toBe(true);
    }
    expect(LAYERS.every((l) => (TUTORIAL_UI_IDS as readonly string[]).includes(`layer-${l}`))).toBe(true);
  });

  it("the lessons' highlights name known ids", () => {
    for (const n of [1, 2, 3, 4, 5, 6, 7, 8]) {
      const l = JSON.parse(readFileSync(new URL(`../../../data/scenarios/tut_${n}/tutorial.json`, import.meta.url), "utf8")) as { steps: { highlight?: { ui?: string } }[] };
      for (const s of l.steps) if (s.highlight?.ui) expect(TUTORIAL_UI_IDS as readonly string[]).toContain(s.highlight.ui);
    }
  });
});
