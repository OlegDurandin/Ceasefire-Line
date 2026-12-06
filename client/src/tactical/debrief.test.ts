import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { debrief, MAX_MOMENTS, type DebriefInput, type JournalEntry } from "./debrief";
import type { TacResult, TacRulesFile } from "./types";

const read = (p: string) => readFileSync(resolve(process.cwd(), "..", p), "utf8");
const ru = JSON.parse(read("data/tactical/locale/ru.json")) as Record<string, string>;
const rules = JSON.parse(read("data/tactical.json")) as TacRulesFile;

// Key points at (4,1), (5,3), (2,2); axial of an offset cell: q = col, r = row − (col − (col & 1)) / 2.
const kps = [
  { col: 4, row: 1, name: "Тель-Фахр" },
  { col: 5, row: 3, name: "Бурдж-Бабиль" },
  { col: 2, row: 2, name: "Тель-Азазият" },
];
const hexOf = (col: number, row: number) => ({ q: col, r: row - (col - (col & 1)) / 2 });
const units = new Map([
  [1, { role: "attacker" as const, name: "12-й батальон «Барак»" }],
  [2, { role: "attacker" as const, name: "51-й батальон" }],
  [3, { role: "defender" as const, name: "Рота 187-го батальона" }],
  [4, { role: "defender" as const, name: "Пост Бурдж-Бабиль" }],
]);
const result = (a: number, d: number, taken: number): TacResult => ({
  attacker_points: a,
  defender_points: d,
  margin: a - d,
  key_points_taken: taken,
  outcome: a - d >= 1 ? "attacker_victory" : "attacker_defeat",
  percentile: 50,
  turns: 8,
});
const input = (journal: JournalEntry[], r: TacResult): DebriefInput => ({ player: "attacker", journal, result: r, units, keyPoints: kps, rules });

describe("the debrief (P2 2026-12-06)", () => {
  // A battle: turn 2 the enemy hits the 51st hard; turn 3 Burj Babil and Tel Azaziat fall and the enemy post is destroyed; turn 5 the enemy retakes Tel Azaziat; turn 6 it is taken again.
  const journal: JournalEntry[] = [
    { role: "attacker", events: [{ type: "fired" }] },
    { role: "defender", events: [{ type: "turn_started", turn: 2 }] },
    { role: "defender", events: [{ type: "steps_lost", unit: 2, steps: 2 }] },
    { role: "attacker", events: [{ type: "turn_started", turn: 3 }, { type: "key_point", hex: hexOf(5, 3), role: "attacker" }] },
    { role: "attacker", events: [{ type: "steps_lost", unit: 4, steps: 2 }, { type: "destroyed", unit: 4 }, { type: "key_point", hex: hexOf(2, 2), role: "attacker" }] },
    { role: "defender", events: [{ type: "turn_started", turn: 5 }, { type: "key_point", hex: hexOf(2, 2), role: "defender" }] },
    { role: "attacker", events: [{ type: "turn_started", turn: 6 }, { type: "key_point", hex: hexOf(2, 2), role: "attacker" }] },
  ];
  // End: attacker holds 2 points (6) + 2 enemy steps = 8; defender 1 point (3) + 2 steps = 5.
  const d = debrief(ru, input(journal, result(8, 5, 2)));

  it("where the points came from adds up to the core's score", () => {
    expect(d.score).toEqual([
      "Вы: точки 2 × 3 + шаги противника 2 = 8",
      "Противник: точки 1 × 3 + ваши шаги 2 = 5",
      "Потери: ваши — 2 шага (уничтожено юнитов: 0), противника — 2 шага (уничтожено: 1)",
    ]);
  });

  it("the key moments in the order they happened", () => {
    expect(d.moments).toEqual([
      "Ход 2, фаза противника: тяжёлые потери — вы потеряли 2 шага",
      "Ход 3: первая взятая точка — «Бурдж-Бабиль»",
      "Ход 3: у противника уничтожен Пост Бурдж-Бабиль",
      "Ход 3, ваша фаза: противник потерял 2 шага",
      "Ход 5: противник вернул точку «Тель-Азазият»",
      "Ход 6: перелом — вы вышли вперёд (8:5)",
    ]);
  });

  it("is the same for the same journal (nothing random)", () => {
    expect(debrief(ru, input(journal, result(8, 5, 2)))).toEqual(d);
  });

  it("an enemy who led throughout, and no moments to tell", () => {
    const quiet = debrief(ru, input([{ role: "attacker", events: [{ type: "passed" }] }], result(0, 9, 0)));
    expect(quiet.moments).toEqual(["Противник вёл весь бой: в начале все точки у него."]);
    expect(debrief(ru, input([], result(0, 0, 0))).moments).toEqual([ru["tac.ui.debrief.no_moments"]]);
  });

  it("no turning point when the walk disagrees with the core's score", () => {
    const off = debrief(ru, input(journal, result(9, 5, 2)));
    expect(off.moments.some((m) => m.includes("перелом"))).toBe(false);
  });

  it("keeps at most MAX_MOMENTS, the turning point and the first point first", () => {
    const many: JournalEntry[] = [{ role: "attacker", events: [{ type: "key_point", hex: hexOf(4, 1), role: "attacker" }] }];
    for (let i = 0; i < 10; i++) many.push({ role: "defender", events: [{ type: "turn_started", turn: i + 2 }, { type: "destroyed", unit: i % 2 ? 1 : 2 }] });
    const x = debrief(ru, input(many, result(3, 0, 1)));
    expect(x.moments.length).toBe(MAX_MOMENTS);
    expect(x.moments[0]).toContain("первая взятая точка");
  });

  it("the unit's gender in Russian", () => {
    const fem = new Map([[7, { role: "attacker" as const, name: "Разведрота «Голани»" }]]);
    const x = debrief(ru, { ...input([{ role: "defender", events: [{ type: "destroyed", unit: 7 }] }], result(0, 9, 0)), units: fem });
    expect(x.moments).toContain("Ход 1: Разведрота «Голани» уничтожена");
  });
});
