import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { barGoal, barTurn, briefingBasics, briefingRules, compass, forecastText, genderOf, goalNumbers, guideLine, hintLine, listJoin, num, objectiveBar, objectiveLine, phaseLabel, plural, pointsNeeded, resultLines, scoreExplain, scoreLine, supportItems, t, turnLine, winLine, type GuideState, type HintUnit } from "./text";
import { briefCenter, objectiveMapSvg } from "./briefmap";
import { pips } from "./tokens";
import type { BattleFile, BattleView, TacRulesFile } from "./types";

const read = (p: string) => readFileSync(resolve(process.cwd(), "..", p), "utf8");
const ru = JSON.parse(read("data/tactical/locale/ru.json")) as Record<string, string>;
const battle = JSON.parse(read("data/tactical/tel_faher67/battle.json")) as BattleFile;
const rules = JSON.parse(read("data/tactical.json")) as TacRulesFile;

const kp = (col: number, row: number, control: "attacker" | "defender" | null) => ({ col, row, terrain: "fortified", level: 2, mine: false, key_point: true, control, smoke: false, seen: false });
const score = (a: number, d: number) => ({ attacker_points: a, defender_points: d, margin: a - d, key_points_taken: 0, outcome: "draw" as const, percentile: 50, turns: 1 });
const view = (cells: ReturnType<typeof kp>[], a: number, d: number, turn = 1): BattleView => ({
  turn,
  max_turns: 8,
  night: false,
  mode: "igougo_overwatch",
  active: "attacker",
  passed: [false, false],
  cols: 10,
  rows: 14,
  cells,
  units: [],
  calls: [
    { artillery: 3, mortar: 1, air: 1, any: 0 },
    { artillery: 2, mortar: 1, air: 0, any: 0 },
  ],
  ghosts: [],
  score: score(a, d),
  result: null,
});

describe("tactical texts (data/tactical/locale)", () => {
  it("fills placeholders, keeps the key when missing", () => {
    expect(t(ru, "tac.ui.turn", { n: 3, max: 8 })).toBe("Ход 3 из 8");
    expect(t(ru, "no.such.key")).toBe("no.such.key");
    expect(num(ru, 1.32)).toBe("1,3");
  });

  it("T-COMBAT-01 forecast as in the example of section 6, in words: n = 5, p = 0.264, 1.3 damage, ≈ 78% suppression", () => {
    const f = forecastText(ru, { shot: { params: { n: 5, a: 4, d: 4.6, p: 0.264 }, expected: 1.32, low: 0, high: 3, p_suppress: 0.78, ambush: false }, reply: null }, { name: "51-й батальон", steps: 3 });
    expect(f.enemy).toEqual({ x: "1,3", range: "шага · от 0 до 3" });
    expect(f.you).toBe(null);
    expect(f.notes).toEqual(["Подавит с вероятностью 78%", "Ответного огня не будет"]);
    expect(f.warn).toBe(null);
    // No «p» on the phone: the shots and the hit chance only in the expanded sheet, in words.
    expect(f.detail).toEqual(["Подробно: выстрелов 5, попадание каждым — 26%"]);
  });

  it("t_ui_01_forecast_warns_when_the_reply_may_destroy_the_shooter (2026-12-06)", () => {
    const shot = { params: { n: 2, a: 3, d: 6, p: 0.12 }, expected: 0.24, low: 0, high: 1, p_suppress: 0.2, ambush: false };
    const reply = { params: { n: 5, a: 5, d: 4, p: 0.36 }, expected: 1.8, low: 1, high: 3, p_suppress: 0.6, ambush: false };
    const last = forecastText(ru, { shot, reply }, { name: "Пехотная рота", steps: 1 });
    expect(last.you).toEqual({ x: "1,8", range: "шага · от 1 до 3" });
    expect(last.warn).toBe("Ответный огонь может снять последний шаг и уничтожить: Пехотная рота");
    expect(forecastText(ru, { shot, reply }, { name: "Б", steps: 3 }).warn).toBe("Ответный огонь может уничтожить: Б");
    expect(forecastText(ru, { shot, reply }, { name: "Б", steps: 4 }).warn).toBe(null);
    expect(last.detail[1]).toBe("Ответ: выстрелов 5, попадание каждым — 36%");
  });

  it("counted nouns and the gender of unit names (Russian)", () => {
    expect([1, 2, 5, 11, 21, 22].map((n) => plural(ru, "tac.ui.hexes", n))).toEqual(["гекс", "гекса", "гексов", "гексов", "гекс", "гекса"]);
    expect(genderOf("12-й батальон «Барак»")).toBe("m");
    expect(genderOf("Разведрота «Голани»")).toBe("f");
    expect(genderOf("Танковая группа 7-й бригады — I")).toBe("f");
    expect(genderOf("ПТ-средства гарнизона Тель-Фахра")).toBe("pl");
    expect(genderOf("Противотанковые средства")).toBe("pl");
    expect(genderOf("Вкопанный Pz IV у входа в Тель-Фахр")).toBe("m");
    expect(genderOf("Пост Бурдж-Бабиль")).toBe("m");
  });

  it("T-RES-02 result names", () => {
    const l = resultLines(ru, { attacker_points: 9, defender_points: 4, margin: 5, key_points_taken: 2, outcome: "attacker_victory", percentile: 70, turns: 8 });
    expect(l[0]).toBe("Победа");
    expect(l[1]).toBe("Перевес атакующего: +5");
  });
});

describe("plain-language HUD (T-UI-01 redesign 2026-11-30)", () => {
  const start = view([kp(4, 1, "defender"), kp(5, 3, "defender"), kp(4, 5, "defender")], 0, 9);

  it("top bar: turn of max, clock, day; the score says who leads", () => {
    expect(turnLine(ru, start, battle)).toBe("Ход 1 из 8 · 12:00, день");
    const s = scoreLine(ru, start, "attacker");
    expect(s.text).toBe("Счёт: вы 0 — противник 9");
    expect(s.lead).toBe("ведёт противник");
    expect(scoreLine(ru, view([], 4, 4), "attacker").who).toBe("even");
  });

  it("t_ui_01_objective_bar_take_or_hold_with_the_count_now (2026-12-06)", () => {
    expect(pointsNeeded(3, rules)).toBe(2);
    expect(pointsNeeded(2, rules)).toBe(2);
    expect(objectiveBar(ru, start, battle, rules, "attacker")).toBe("Взять 2 из 3 точек к 20:00 · сейчас 0");
    const later = view([kp(4, 1, "defender"), kp(5, 3, "attacker"), kp(4, 5, "attacker")], 6, 3, 5);
    expect(objectiveBar(ru, later, battle, rules, "attacker")).toBe("Взять 2 из 3 точек к 20:00 · сейчас 2");
    expect(objectiveBar(ru, later, battle, rules, "defender")).toBe("Удержать 2 из 3 точек до 20:00 · сейчас 1");
  });

  it("t_ui_01_one_line_bar_and_the_briefing_win_line (P1 2026-12-06)", () => {
    expect(barTurn(ru, start, battle)).toBe("Ход 1/8 · 12:00");
    expect(barTurn(ru, { ...start, night: true }, battle)).toBe("Ход 1/8 · 12:00 · ночь");
    expect(barGoal(ru, start, battle, rules, "attacker")).toBe("0 из 2 точек · к 20:00");
    expect(winLine(ru, start, battle, rules, "attacker")).toBe("Чтобы победить, удержите 2 из 3 точек к 20:00.");
    expect(briefingBasics(ru, rules)[1]).toBe("В конце боя точка — 3 очка, уничтоженный шаг противника — 1.");
    // The tutorial's first step from the battle's numbers, not «до темноты» (audit №9).
    expect(t(ru, "tac.ui.coach.goal", goalNumbers(start, battle, rules, "attacker"))).toContain("удержите 2 из 3 точек к 20:00. Каждая точка в конце боя — 3 очка.");
  });

  it("t_turn_01_phase_label", () => {
    expect(phaseLabel(ru, start, "attacker")).toBe("Ваша фаза");
    expect(phaseLabel(ru, { ...start, active: "defender" }, "attacker")).toBe("Фаза противника");
  });

  it("t_ui_01_briefing_rules_from_the_data (T-RES-01/02)", () => {
    const l = briefingRules(ru, rules);
    expect(l[0]).toContain("3 за каждую удержанную ключевую точку и 1 за каждый уничтоженный шаг");
    expect(l[1]).toBe("Победа — перевес +1 и больше и хотя бы одна взятая точка; разгромная — +6 и больше.");
    expect(l[2]).toBe("Ничья — перевес от −4 до 0 (или перевес без взятой точки).");
    expect(l[3]).toBe("Поражение — −5 и хуже; разгром — −10 и хуже.");
  });

  it("t_ui_01_hint_line_names_the_next_step", () => {
    const u = (id: number, x: Partial<HintUnit> = {}): HintUnit => ({ id, name: "Б" + id, targets: 0, goalDist: 4, suppressed: false, threatened: false, ...x });
    const h = { playerToAct: true, ready: [u(1), u(2, { goalDist: 2 })], goal: "Тель-Азазият", allHeld: false };
    expect(hintLine(ru, h)).toEqual({ text: "Б2: к точке «Тель-Азазият», 2 гекса", unit: 2 });
    expect(hintLine(ru, { ...h, ready: [u(1, { goalDist: 5 })] }).text).toBe("Б1: к точке «Тель-Азазият», 5 гексов");
    // P2 fixes 2026-12-06: the name stays in the nominative, so no verb governs it («Ведите Танковая группа…» was wrong).
    for (const k of Object.keys(ru).filter((k) => k.startsWith("tac.ui.hint."))) expect(ru[k], k).not.toMatch(/[а-яё]\s\{unit\}/i);
    expect(hintLine(ru, { ...h, ready: [u(1, { name: "Танковая группа 7-й бригады — I" })] }).text).toBe("Танковая группа 7-й бригады — I: к точке «Тель-Азазият», 4 гекса");
    expect(hintLine(ru, { ...h, ready: [u(1), u(2, { targets: 1 })] }).text).toBe("Цель в зоне огня: Б2 может стрелять");
    expect(hintLine(ru, { ...h, ready: [u(1, { targets: 1 }), u(2, { targets: 1, threatened: true })] }).unit).toBe(2);
    expect(hintLine(ru, { ...h, ready: [u(1, { targets: 1 }), u(2, { suppressed: true })] }).text).toContain("Под подавлением: Б2");
    expect(hintLine(ru, { ...h, ready: [] })).toEqual({ text: ru["tac.ui.hint.end_phase"], unit: null });
    expect(hintLine(ru, { ...h, playerToAct: false }).unit).toBe(null);
    expect(hintLine(ru, { ...h, goal: null, allHeld: true }).text).toContain("Все точки ваши");
  });

  it("t_ui_01_briefing_map_of_objectives", () => {
    const svg = objectiveMapSvg({ cols: 10, rows: 14, cells: start.cells, points: battle.key_points.map((k) => ({ col: k.cell[0], row: k.cell[1] })), terrain: { fortified: "#8a7a5a" }, ring: { attacker: "#3e8ede", defender: "#d9453a" }, size: 10 });
    expect(svg.startsWith("<svg")).toBe(true);
    expect((svg.match(/class="kp"/g) ?? []).length).toBe(3);
    expect(svg).toContain(">3</text>");
    expect(briefCenter(1, 0, 10).y).toBeGreaterThan(briefCenter(0, 0, 10).y);
  });

  it("the score explained: 3 per key point, 1 per step (T-RES-01), the victory margin (T-RES-02)", () => {
    const lines = scoreExplain(ru, start, rules, "attacker");
    expect(lines[0]).toContain("3 очка");
    expect(lines[1]).toBe("Вы: точек 0 × 3 + шагов противника 0 = 0");
    expect(lines[2]).toBe("Противник: точек 3 × 3 + ваших шагов 0 = 9");
    expect(lines.some((l) => l.includes("все точки у противника"))).toBe(true);
    expect(lines[lines.length - 1]).toContain("+1");
    const later = scoreExplain(ru, view([kp(4, 1, "defender"), kp(5, 3, "attacker"), kp(4, 5, "attacker")], 8, 5, 5), rules, "attacker");
    expect(later[1]).toBe("Вы: точек 2 × 3 + шагов противника 2 = 8");
    expect(later[2]).toBe("Противник: точек 1 × 3 + ваших шагов 2 = 5");
  });

  it("the objective from the battle data: its key points before dark", () => {
    expect(listJoin(ru, ["А", "Б", "В"])).toBe("А, Б и В");
    expect(objectiveLine(ru, battle, 8)).toBe("Задача: взять точки «Тель-Фахр», «Бурдж-Бабиль» и «Тель-Азазият» до 20:00");
  });

  it("support as icons with counts and tips; smoke draws on the artillery calls", () => {
    const items = supportItems(ru, start.calls[0]);
    expect(items.map((i) => [i.kind, i.n])).toEqual([
      ["artillery", 3],
      ["smoke", 3],
      ["mortar", 1],
      ["air", 1],
    ]);
    expect(items[0]!.tip).toContain("Артиллерия: осталось 3");
  });

  it("guidance says what to do next", () => {
    const g: GuideState = { playerToAct: true, selected: false, readyUnits: 4, moves: 0, targets: 0, pending: null, pathLength: 0, supportMode: false, goal: "Тель-Азазият" };
    expect(guideLine(ru, g)).toContain("Выберите свой батальон");
    expect(guideLine(ru, { ...g, readyUnits: 0 })).toContain("Конец фазы");
    expect(guideLine(ru, { ...g, selected: true, moves: 6 })).toContain("ход к точке «Тель-Азазият»");
    expect(guideLine(ru, { ...g, selected: true, moves: 6, targets: 1 })).toContain("красное кольцо");
    expect(guideLine(ru, { ...g, selected: true, pending: "move", pathLength: 3 })).toContain("Путь: 3 гекса");
    expect(guideLine(ru, { ...g, playerToAct: false })).toBe(ru["tac.ui.hint.enemy"]);
    expect(compass(ru, 90)).toBe("↑ восток");
  });

  it("strength bar pips: full, half for carried damage, lost", () => {
    expect(pips(3, 3, 0)).toEqual(["full", "full", "full"]);
    expect(pips(2, 3, 1)).toEqual(["full", "half", "lost"]);
  });
});
