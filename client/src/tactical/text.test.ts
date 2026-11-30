import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { compass, forecastLines, guideLine, listJoin, num, objectiveLine, pointsLine, resultLines, scoreExplain, scoreLine, supportItems, t, turnLine, type GuideState } from "./text";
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

  it("T-COMBAT-01 forecast as in the example of section 6: n = 5, p = 0.264, 1.3 damage, ≈ 78% suppression", () => {
    const lines = forecastLines(ru, { shot: { params: { n: 5, a: 4, d: 4.6, p: 0.264 }, expected: 1.32, low: 0, high: 3, p_suppress: 0.78, ambush: false }, reply: null });
    expect(lines).toEqual(["Ожидаемый урон: 1,3", "Разброс 10–90%: 0–3", "Выстрелов 5, p = 0,26", "Подавление: 78%"]);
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

  it("top strip: progress on the key points and the deadline (T-UI-01, 2026-11-30)", () => {
    expect(pointsLine(ru, start, battle, "attacker")).toBe("Точки: 0 из 3 · до 20:00");
    const later = view([kp(4, 1, "defender"), kp(5, 3, "attacker"), kp(4, 5, "attacker")], 6, 3, 5);
    expect(pointsLine(ru, later, battle, "attacker")).toBe("Точки: 2 из 3 · до 20:00");
  });

  it("the score explained: 3 per key point, 1 per step (T-RES-01), the victory margin (T-RES-02)", () => {
    const lines = scoreExplain(ru, start, rules, "attacker");
    expect(lines[0]).toContain("3 очка");
    expect(lines[1]).toBe("Вы: точек 0 × 3 + шагов противника 0 = 0");
    expect(lines[2]).toBe("Противник: точек 3 × 3 + ваших шагов 0 = 9");
    expect(lines.some((l) => l.includes("все точки у противника"))).toBe(true);
    expect(lines[lines.length - 1]).toContain("+3");
    const later = scoreExplain(ru, view([kp(4, 1, "defender"), kp(5, 3, "attacker"), kp(4, 5, "attacker")], 8, 5, 5), rules, "attacker");
    expect(later[1]).toBe("Вы: точек 2 × 3 + шагов противника 2 = 8");
    expect(later[2]).toBe("Противник: точек 1 × 3 + ваших шагов 2 = 5");
  });

  it("the objective from the battle data: its key points before dark", () => {
    expect(listJoin(ru, ["А", "Б", "В"])).toBe("А, Б и В");
    expect(objectiveLine(ru, battle, 8)).toBe("Задача: взять Тель-Фахр, Бурдж-Бабиль и Тель-Азазият до 20:00");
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
    expect(guideLine(ru, { ...g, readyUnits: 0 })).toContain("Пропустить");
    expect(guideLine(ru, { ...g, selected: true, moves: 6 })).toContain("ближайшая цель — Тель-Азазият");
    expect(guideLine(ru, { ...g, selected: true, moves: 6, targets: 1 })).toContain("красные кольца");
    expect(guideLine(ru, { ...g, selected: true, pending: "move", pathLength: 3 })).toContain("Путь: 3");
    expect(guideLine(ru, { ...g, playerToAct: false })).toBe(ru["tac.ui.enemy_activation"]);
    expect(compass(ru, 90)).toBe("↑ восток");
  });

  it("strength bar pips: full, half for carried damage, lost", () => {
    expect(pips(3, 3, 0)).toEqual(["full", "full", "full"]);
    expect(pips(2, 3, 1)).toEqual(["full", "half", "lost"]);
  });
});
