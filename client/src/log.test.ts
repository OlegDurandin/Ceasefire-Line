import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { fill, formatEvent, type LogContext } from "./log";
import { allTexts } from "./test-texts";

// Common texts plus every scenario's own (designer 2026-12-07).
const ru = allTexts("ru");
const ctx: LogContext = {
  ru,
  units: new Map([
    [0, { class: "tank", side: 0 }],
    [7, { class: "infantry", side: 1 }],
  ]),
  sideName: (id) => (id === null ? "—" : ["Израиль", "Сирия"][id]!),
};

describe("event log (R-UI-04)", () => {
  it("stage 4b: a decision taken (R-EVT-02), a nation out of the war (R-EVT-01), a border opened (R-MOVE-06)", () => {
    const c = { ...ctx, ru: { ...ru, "nation.jordan": "Иордания", "dec.storm": "Штурм Голан" }, decisionTitle: (id: string) => (id === "storm" ? "dec.storm" : undefined) };
    expect(formatEvent({ type: "decision_taken", id: "storm", side: 0, cost: { nm: 5, mpp: 0, last_turn_shift: -1 }, effects: [] }, c)).toBe("Израиль: принято решение «Штурм Голан»");
    expect(formatEvent({ type: "decision_taken", id: "other", side: 0 }, c)).toBe("Израиль: принято решение «other»");
    expect(formatEvent({ type: "nation_ceasefire", nation: "jordan", side: 1, hexes: [] }, c)).toBe("Перемирие: Иордания выходит из войны");
    expect(formatEvent({ type: "border_opened", side: 0, nation: "syria" }, c)).toBe("Израиль: граница (Сирия) открыта для наземных частей");
  });

  it("r_mode_01_move_stopped_at_detected_enemy", () => {
    expect(formatEvent({ type: "move_stopped", unit: 0, at: { q: 7, r: 3 }, detected: [7] }, ctx)).toBe(
      "Танковая бригада (Израиль): движение остановлено в [7, 6] — обнаружен противник",
    );
  });

  it("fills templates and leaves unknown fields", () => {
    expect(fill("{a} и {b}", { a: 1 })).toBe("1 и {b}");
  });

  it("names units, sides and offset hexes", () => {
    expect(formatEvent({ type: "combat_resolved", attacker: 0, defender: 7, attacker_losses: 1, defender_losses: 3 }, ctx)).toBe(
      "Атака: Танковая бригада (Израиль) → Пехотная бригада (Сирия), −1 | −3",
    );
    // R-UI-04 (designer 2026-12-07): names stay nominative — after a colon, an arrow or as the subject.
    expect(formatEvent({ type: "bombarded", unit: 0, target: 7, losses: 2 }, ctx)).toBe("Обстрел: Танковая бригада (Израиль) → Пехотная бригада (Сирия), −2");
    expect(formatEvent({ type: "naval_landing_repelled", unit: 7, to: { q: 7, r: 3 } }, ctx)).toBe("Пехотная бригада (Сирия): высадка в гексе [7, 6] отбита");
    // Axial (7, 3) is offset [7, 6] (Kuneitra).
    expect(formatEvent({ type: "objective_changed", hex: { q: 7, r: 3 }, from: 1, to: 0 }, ctx)).toBe("Цель [7, 6]: Сирия → Израиль");
  });

  it("r_eco_01_objective_income_under_a_modifier", () => {
    expect(formatEvent({ type: "objective_income_modified", hex: { q: 7, r: 3 }, side: 0, base: 5, income: 0, phases_left: 3 }, ctx)).toBe(
      "Цель [7, 6] (Израиль): доход 0 из 5 MPP, фаз со сниженным доходом осталось: 3",
    );
  });

  it("shows scenario messages and hides routine events", () => {
    expect(formatEvent({ type: "message", key: "event.golan67.kuneitra_falls" }, ctx)).toBe(ru["event.golan67.kuneitra_falls"]);
    expect(formatEvent({ type: "unit_moved", unit: 0, path: [] }, ctx)).toBeNull();
  });

  it("has a Russian line for every key the log uses", () => {
    const src = readFileSync(new URL("./log.ts", import.meta.url), "utf8");
    const keys = [...new Set(src.match(/"(log|ui)\.[a-z_]+"/g)!.map((k) => k.slice(1, -1)))];
    expect(keys.length).toBeGreaterThan(25);
    for (const k of keys) expect(ru[k], k).toBeTypeOf("string");
  });
});
