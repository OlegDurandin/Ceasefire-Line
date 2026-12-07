import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { conditionText, nationExits, nationExitsHtml, warAimsHtml, type EventsFile } from "./war-aims";

const ru = JSON.parse(readFileSync(new URL("../../../data/locale/ru.json", import.meta.url), "utf8")) as Record<string, string>;

const names = {
  nation: (id: string) => ({ jordan: "Иордания", syria: "Сирия", egypt: "Египет" })[id] ?? id,
  side: (id: number) => ["Израиль", "Арабские страны"][id] ?? String(id),
  place: (h: [number, number]) => (h[0] === 33 && h[1] === 18 ? "Иерусалим" : `[${h[0]}, ${h[1]}]`),
};

const events: EventsFile = {
  events: [
    { id: "reserves", trigger: { kind: "turn", turn: 3 }, effects: [{ kind: "mpp", side: 0, amount: 10 }] },
    {
      id: "jordan_out",
      trigger: { kind: "any_of", of: [{ kind: "turn", turn: 6 }, { kind: "nation_losses", nation: "jordan", steps: 12 }, { kind: "nation_objectives_lost", nation: "jordan" }] },
      effects: [{ kind: "nation_ceasefire", nation: "jordan" }, { kind: "nm", side: 1, change: -10 }],
    },
    // A second way out of the same nation: two conditions together.
    {
      id: "jordan_city",
      trigger: { kind: "hex_control", hex: [33, 18], side: 0 },
      conditions: [{ kind: "nation_losses", nation: "jordan", steps: 4 }],
      effects: [{ kind: "nation_ceasefire", nation: "jordan" }],
    },
    { id: "egypt_out", trigger: { kind: "nation_objectives_lost", nation: "egypt", count: 2 }, effects: [{ kind: "nation_ceasefire", nation: "egypt" }] },
  ],
};
const nations = [
  { id: "egypt", side: 1 },
  { id: "jordan", side: 1 },
  { id: "syria", side: 1 },
];

describe("«Отчёт о целях войны»: exits of nations (GDD section 14, R-EVT-01)", () => {
  it("conditions in words", () => {
    expect(conditionText({ kind: "nation_losses", nation: "jordan", steps: 12 }, ru, names)).toBe("Иордания потеряет 12 шагов");
    expect(conditionText({ kind: "nation_losses", nation: "jordan", steps: 1 }, ru, names)).toBe("Иордания потеряет 1 шаг");
    expect(conditionText({ kind: "nation_objectives_lost", nation: "egypt" }, ru, names)).toBe("Египет потеряет все свои цели");
    expect(conditionText({ kind: "nation_objectives_lost", nation: "egypt", count: 2 }, ru, names)).toBe("Египет потеряет 2 цели");
    expect(conditionText({ kind: "all_of", of: [{ kind: "hex_control", hex: [33, 18], side: 0 }, { kind: "nation_ceasefire", nation: "egypt" }] }, ru, names)).toBe(
      "Иерусалим будет у стороны «Израиль» и Египет выйдет из войны",
    );
    expect(conditionText({ kind: "unit_near" }, ru, names)).toBe("особое условие сценария");
  });

  it("`not` guards are left out: an all_of of a turn and guards is the date", () => {
    const guarded: EventsFile = {
      events: [
        {
          id: "jordan_date",
          trigger: {
            kind: "all_of",
            of: [
              { kind: "turn", turn: 6 },
              { kind: "not", of: { kind: "hex_control", hex: [33, 18], side: 0 } },
              { kind: "not", of: { kind: "nation_ceasefire", nation: "jordan" } },
            ],
          },
          effects: [{ kind: "nation_ceasefire", nation: "jordan" }],
        },
      ],
    };
    expect(nationExits(guarded, nations, ru, names)).toEqual([{ nation: "jordan", side: 1, turn: 6, conditions: [] }]);
  });

  it("per nation: the date (earliest plain turn) and the visible conditions; nations without an exit are left out", () => {
    const exits = nationExits(events, nations, ru, names);
    expect(exits).toEqual([
      { nation: "egypt", side: 1, turn: null, conditions: ["Египет потеряет 2 цели"] },
      {
        nation: "jordan",
        side: 1,
        turn: 6,
        conditions: ["Иордания потеряет 12 шагов", "Иордания потеряет все свои цели", "Иерусалим будет у стороны «Израиль» и Иордания потеряет 4 шага"],
      },
    ]);
    expect(nationExits(null, nations, ru, names)).toEqual([]);
  });

  it("the report's part «Выход из войны», with the date of the turn", () => {
    const exits = nationExits(events, nations, ru, names);
    const html = nationExitsHtml(exits, ru, names, (t) => (t === 6 ? "7 июня 1967" : null));
    expect(html).toContain("Выход из войны");
    expect(html).toContain("<b>Иордания</b> (Арабские страны) — не позже хода 6 (7 июня 1967); раньше, если Иордания потеряет 12 шагов или Иордания потеряет все свои цели или");
    expect(html).toContain("<b>Египет</b> (Арабские страны) — если Египет потеряет 2 цели");
    expect(nationExitsHtml([], ru, names, () => null)).toBe("");
    const report = warAimsHtml("Израиль", "<i></i>", "briefing.x.role.isr", { ...ru, "briefing.x.role.isr": "Роль." }, html);
    expect(report).toContain("Роль.");
    expect(report.indexOf("Выход из войны")).toBeGreaterThan(report.indexOf("Роль."));
  });
});
