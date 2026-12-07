import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { difficultyOptions, encodeSave } from "../save";
import { listSaves, loadScreenHtml } from "./load-screen";
import { MENU_ITEMS, mainMenuHtml, stepMenu } from "./main-menu";
import type { ScenarioCard } from "./scenario-screen";
import { aiParamsFor, bonusLine, scaledBonus, difficultyForSide, difficultyLabel, difficultyLevel, flagBadge, formatPct, levelForOldBonus, sideScreenHtml, stepDifficulty, type DifficultyRules } from "./side-screen";
import { warAimsHtml } from "./war-aims";

const ru = JSON.parse(readFileSync(new URL("../../../data/locale/ru.json", import.meta.url), "utf8")) as Record<string, string>;
const en = JSON.parse(readFileSync(new URL("../../../data/locale/en.json", import.meta.url), "utf8")) as Record<string, string>;
const rules = JSON.parse(readFileSync(new URL("../../../data/rules.json", import.meta.url), "utf8")) as { difficulty: DifficultyRules };
const D = rules.difficulty;
const lv = (id: string) => difficultyLevel(D, id);

const golan: ScenarioCard = {
  id: "golan67",
  name: "Голаны-67",
  startDate: "1967-06-09",
  turns: 4,
  hexKm: 5,
  sideKeys: ["isr", "syr"],
  image: null,
  dates: null,
  question: null,
  victory: [],
  sideFlags: [{ stripes: [["#ffffff", 0.5], ["#2b59c3", 0.5]], vertical: false, emblem: null }, null],
  sideColors: ["#9fb3bf", "#b59c63"],
};

/** An in-memory Storage. */
function memory(items: Record<string, string> = {}): Storage {
  const m = new Map(Object.entries(items));
  return {
    get length() {
      return m.size;
    },
    key: (i: number) => [...m.keys()][i] ?? null,
    getItem: (k: string) => m.get(k) ?? null,
    setItem: (k: string, v: string) => void m.set(k, v),
    removeItem: (k: string) => void m.delete(k),
    clear: () => m.clear(),
  };
}

describe("main menu", () => {
  it("lists the six items in SC order, the selected one marked («Титры» is a link in the corner)", () => {
    const html = mainMenuHtml("load", ru);
    const order = ["Одиночная игра", "Хотсит", "Академия командования", "Загрузить игру", "Опции", "Редактор карт"].map((s) => html.indexOf(s));
    expect(order.every((x, k) => x > 0 && (k === 0 || x > order[k - 1]!))).toBe(true);
    expect(html).toMatch(/class="mm-item on" id="mm-load"/);
    expect(html.match(/class="mm-item/g)).toHaveLength(MENU_ITEMS.length);
  });

  it("↑ ↓ move through the items and wrap around", () => {
    expect(stepMenu("single", 1)).toBe("hotseat");
    expect(stepMenu("single", -1)).toBe("editor");
    expect(stepMenu("editor", 1)).toBe("single");
  });
});

describe("«Выбор стороны» and difficulty (GDD section 16)", () => {
  it("R-MODE-02: SC's five levels from rules.json, default «Обычный», the stepper stops at the ends", () => {
    expect(D.levels.map((l) => l.id)).toEqual(["green", "novice", "intermediate", "veteran", "expert"]);
    expect(D.default).toBe("intermediate");
    expect(stepDifficulty(D, "intermediate", 1)).toBe("veteran");
    expect(stepDifficulty(D, "intermediate", -1)).toBe("novice");
    expect(stepDifficulty(D, "green", -1)).toBe("green");
    expect(stepDifficulty(D, "expert", 1)).toBe("expert");
    expect(stepDifficulty(D, "bogus", 1)).toBe("veteran"); // not a level: from the default
    expect(difficultyLevel(D, "bogus").id).toBe("intermediate");
  });

  it("R-MODE-02: labels — name and SC's percent; the line of the computer's bonuses", () => {
    expect(formatPct(-20)).toBe("−20%");
    expect(formatPct(0)).toBe("0%");
    expect(formatPct(25)).toBe("+25%");
    expect(difficultyLabel(lv("green"), ru)).toBe("Новобранец (−100%)");
    expect(difficultyLabel(lv("intermediate"), ru)).toBe("Обычный (0%)");
    expect(difficultyLabel(lv("expert"), ru)).toBe("Эксперт (+100%)");
    expect(bonusLine(lv("veteran"), ru)).toBe("MPP ИИ +10%, опыт ИИ +1, ИИ решительнее, разведка ИИ +1 (с туманом войны)");
    // R-MODE-02 (designer, 2026-11-29; GDD rev 264): level 1 helps the player, levels 1–2 lower the AI's readiness.
    expect(bonusLine(lv("green"), ru)).toBe("MPP ИИ −20%, опыт ваших юнитов +1, готовность ИИ −10 п. п.");
    expect(bonusLine(lv("novice"), ru)).toBe("MPP ИИ −10%, готовность ИИ −10 п. п.");
    expect(bonusLine(lv("intermediate"), ru)).toBe("без бонусов");
    expect(bonusLine(lv("expert"), en)).toBe("AI MPP +20%, AI experience +1, AI readiness +10 pts, bolder AI, AI spotting +2 (with fog of war)");
    expect(bonusLine(lv("green"), en)).toBe("AI MPP −20%, your units' experience +1, AI readiness −10 pts");
  });

  it("R-MODE-02 (GDD rev 265): the AI side's `difficulty_scale_easy` multiplies the penalties of levels 1–2, as the core", () => {
    expect(scaledBonus(-10, 0.5)).toBe(-5);
    expect(scaledBonus(-10, 1.25)).toBe(-13);
    expect(scaledBonus(-10, 0.75)).toBe(-8);
    expect(scaledBonus(10, 2)).toBe(10);
    expect(scaledBonus(-70, 2)).toBe(-100);
    expect(bonusLine(lv("novice"), ru, 0.5)).toBe("MPP ИИ −5%, готовность ИИ −5 п. п.");
    expect(bonusLine(lv("green"), ru, 1.3)).toBe("MPP ИИ −26%, опыт ваших юнитов +1, готовность ИИ −13 п. п.");
    expect(bonusLine(lv("expert"), ru, 2)).toBe("MPP ИИ +20%, опыт ИИ +1, готовность ИИ +10 п. п., ИИ решительнее, разведка ИИ +2 (с туманом войны)");
  });

  it("R-MODE-02: the level's decisiveness goes into the AI's weights", () => {
    const ai = '{"attack":{"nm_weight":0.5,"focus_bonus":1}}';
    expect(JSON.parse(aiParamsFor(ai, lv("expert"))).attack).toEqual({ nm_weight: 0.2, focus_bonus: 1 });
    expect(aiParamsFor(ai, lv("intermediate"))).toBe(ai);
    expect(aiParamsFor(ai, null)).toBe(ai);
  });

  it("R-MODE-02: scenario bonuses are shown and saved for the selected AI side and level", () => {
    const overrides = { 0: { expert: { income_bonus_pct: 0, readiness_bonus_pct: 24 } } };
    const card = { ...golan, difficultyOverrides: overrides };
    expect(sideScreenHtml(card, "syr", "expert", D, ru)).toContain("Бонусы: опыт ИИ +1, готовность ИИ +24 п. п.");
    expect(sideScreenHtml(card, "isr", "expert", D, ru)).toContain("Бонусы: MPP ИИ +20%, опыт ИИ +1, готовность ИИ +10 п. п.");
    expect(difficultyForSide(lv("veteran"), overrides, 0)).toEqual(lv("veteran"));
    const effective = difficultyForSide(lv("expert"), overrides, 0);
    expect(JSON.parse(difficultyOptions(0, effective)!)).toEqual({
      income_bonus_pct: { 0: 0 }, exp_bonus: { 0: 1 }, spotting_bonus: { 0: 2 },
      readiness_bonus_pct: { 0: 24 },
    });
    expect(effective.ai_nm_weight).toBe(0.2);
  });

  it("R-MODE-02: an old link's `bonus=N` → the level with the nearest MPP bonus", () => {
    expect(levelForOldBonus(D, "-20")).toBe("green");
    expect(levelForOldBonus(D, "0")).toBe("intermediate");
    expect(levelForOldBonus(D, "10")).toBe("veteran");
    expect(levelForOldBonus(D, "25")).toBe("expert");
    expect(levelForOldBonus(D, "50")).toBe("expert");
    expect(levelForOldBonus(D, "-15")).toBe("green"); // a tie: the weaker level
    expect(levelForOldBonus(D, null)).toBeNull();
    expect(levelForOldBonus(D, "x")).toBeNull();
  });

  it("side rows with flag badges, the AI's monitor by the other side, ▲ ▼ disabled at the ends", () => {
    const html = sideScreenHtml(golan, "syr", "expert", D, ru);
    expect(html).toContain("Выбор стороны");
    expect(html).toContain("Выберите сторону (первой ходит Израиль)");
    expect(html).toMatch(/class="sd-row" data-side="isr"[\s\S]*?class="flag-badge"[\s\S]*?class="sd-ai" title="За эту сторону играет компьютер"><svg/);
    expect(html).toMatch(/class="sd-row on" data-side="syr"[\s\S]*?class="sd-ai"><\/span>/);
    expect(html).toContain("Эксперт (+100%)");
    expect(html).toContain("Бонусы: MPP ИИ +20%, опыт ИИ +1, готовность ИИ +10 п. п., ИИ решительнее, разведка ИИ +2 (с туманом войны)");
    // R-MODE-02: the computer's side `difficulty_scale_easy` (Israel ×0.5 here) shows in its penalties.
    const scaled = { ...golan, sideDifficultyScalesEasy: [0.5, 1] };
    expect(sideScreenHtml(scaled, "syr", "novice", D, ru)).toContain("Бонусы: MPP ИИ −5%, готовность ИИ −5 п. п.");
    expect(sideScreenHtml(scaled, "isr", "novice", D, ru)).toContain("Бонусы: MPP ИИ −10%, готовность ИИ −10 п. п.");
    expect(html).toMatch(/data-diff="1"[^>]* disabled/);
    expect(html).not.toMatch(/data-diff="-1"[^>]* disabled/);
    expect(sideScreenHtml(golan, "isr", "green", D, ru)).toMatch(/data-diff="-1"[^>]* disabled/);
    expect(html).toContain('id="sd-ok"');
  });

  it("a side without a flag gets a disc of its colour", () => {
    expect(flagBadge(null, "#b59c63")).toContain('fill="#b59c63"');
  });
});

describe("«Отчёт о целях войны»", () => {
  it("title with the side, flag badge, the role text in paragraphs, «Щёлкните, чтобы закрыть»", () => {
    const html = warAimsHtml("Израиль", flagBadge(golan.sideFlags![0]), "briefing.x.role.isr", { ...ru, "briefing.x.role.isr": "Первый.\n\nВторой." });
    expect(html).toContain("Отчёт о целях войны: Израиль");
    expect(html).toContain('class="flag-badge"');
    expect(html).toContain("<p>Первый.</p><p>Второй.</p>");
    expect(html).toContain("Щёлкните, чтобы закрыть");
  });
});

describe("«Загрузить игру»", () => {
  it("lists the autosaves with turn, side to move and mode; skips non-saves and empty logs", () => {
    const s = memory({
      "cl.save.golan67": encodeSave('[{"type":"end_phase"}]', new Map(), 1, 5, { level: "veteran", options: '{"income_bonus_pct":{"0":10}}' }, { turn: 3, side: 1 }),
      "cl.save.sinai67": encodeSave('[{"type":"end_phase"}]', new Map()),
      // Before the levels (2026-11-29): only the MPP bonus.
      "cl.save.old67": '{"commands":[{"type":"end_phase"}],"ai":1,"aiBonus":25}',
      "cl.save.empty": encodeSave("[]", new Map()),
      "cl.settings": "{}",
      "cl.save.broken": "not json",
    });
    const sinai: ScenarioCard = { ...golan, id: "sinai67", name: "Синай-67", sideKeys: ["isr", "egy"] };
    const old: ScenarioCard = { ...golan, id: "old67", name: "Старая", sideKeys: ["isr", "syr"] };
    const saves = listSaves(() => s, [golan, sinai, old], ru, D);
    expect(saves).toEqual([
      { id: "golan67", name: "Голаны-67", turn: 3, side: "Сирия", mode: "Израиль против ИИ, Ветеран (+50%)" },
      { id: "sinai67", name: "Синай-67", turn: null, side: null, mode: "Хотсит" },
      { id: "old67", name: "Старая", turn: null, side: null, mode: "Израиль против ИИ, MPP ИИ +25%" },
    ]);
    const html = loadScreenHtml(saves, "golan67", ru);
    expect(html).toMatch(/class="ss-row ld-row on" data-load="golan67"/);
    expect(html).toContain("<span>3</span><span>Сирия</span>");
    expect(html).toContain('id="ld-cancel"');
  });

  it("no storage — an empty list with a note", () => {
    expect(
      listSaves(
        () => {
          throw new Error("denied");
        },
        [golan],
        ru,
      ),
    ).toEqual([]);
    expect(loadScreenHtml([], null, ru)).toContain("Сохранённых партий нет.");
  });
});
