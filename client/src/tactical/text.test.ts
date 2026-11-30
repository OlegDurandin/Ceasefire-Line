import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { forecastLines, num, resultLines, t } from "./text";

const ru = JSON.parse(readFileSync(resolve(process.cwd(), "../data/tactical/locale/ru.json"), "utf8")) as Record<string, string>;

describe("tactical texts (data/tactical/locale)", () => {
  it("fills placeholders, keeps the key when missing", () => {
    expect(t(ru, "tac.ui.turn", { n: 3, max: 8 })).toBe("Ход 3/8");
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
