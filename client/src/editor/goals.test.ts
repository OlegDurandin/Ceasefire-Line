import { describe, expect, it } from "vitest";

import { goalHexes, goalsAt, listOf, nationAt, removeRecord, setRecordField, setStepVp, setSuddenDeath, setThreshold, suddenDeathOf, toggleGoal } from "./goals";
import type { MapDoc, ScenarioDoc } from "./model";

type Doc = ScenarioDoc & Record<string, unknown>;

const scn = (): Doc => ({ id: "t", sides: [{ id: 0, key: "a" }, { id: 1, key: "b" }], sources: [], victory: [{ side: 0, decisive: 30, victory: 10 }], units: [] });
const map = (): MapDoc =>
  ({
    width: 3,
    height: 2,
    legend: { p: { terrain: "plain" } },
    terrain: ["ppp", "ppp"],
    control_legend: { "0": 0, "1": 1 },
    control: ["001", "011"],
    roads: [],
    canals: [],
    bridges: [],
    nation_legend: { j: "jordan" },
    nations: ["..j", ".jj"],
  }) as MapDoc;
const P = { side: 1, zone: "lebanon" };

describe("«Цели»: markers by click (stage 6 step 4, R-NM-01/02, R-MOVE-06)", () => {
  it("a click adds an objective with default VP and NM, a second click removes it; the list goes at its place", () => {
    const s = scn();
    expect(toggleGoal(s, map(), "objective", [1, 0], P)).toBe("added");
    expect(Object.keys(s)).toEqual(["id", "sides", "sources", "objectives", "victory", "units"]);
    expect(s.objectives).toEqual([{ hex: [1, 0], nm_value: 5, vp: 10 }]);
    expect(goalsAt(s, [1, 0])).toEqual({ objective: { vp: 10, nm_value: 5 } });
    expect(toggleGoal(s, map(), "objective", [1, 0], P)).toBe("removed");
    expect(s.objectives).toEqual([]);
  });

  it("cities and key hexes (with the tool's side)", () => {
    const s = scn();
    toggleGoal(s, map(), "city", [0, 1], P);
    toggleGoal(s, map(), "key_hex", [2, 1], P);
    expect(s.cities).toEqual([{ hex: [0, 1], value: 5 }]);
    expect(s.key_hexes).toEqual([{ hex: [2, 1], side: 1, nm_per_turn: 1 }]);
    expect(Object.keys(s)).toEqual(["id", "sides", "sources", "cities", "key_hexes", "victory", "units"]);
    expect(goalHexes(s)).toEqual([[0, 1], [2, 1]]);
  });

  it("exit hexes join the side's zone (closed, 1 VP a step); a click on one removes it from its zone", () => {
    const s = scn();
    toggleGoal(s, map(), "exit", [0, 0], P);
    toggleGoal(s, map(), "exit", [1, 0], P);
    toggleGoal(s, map(), "exit", [2, 0], { ...P, side: 0 });
    expect(s.exits).toEqual([
      { side: 1, hexes: [[0, 0], [1, 0]], vp_per_step: 1, open: false },
      { side: 0, hexes: [[2, 0]], vp_per_step: 1, open: false },
    ]);
    expect(Object.keys(s)).toEqual(["id", "sides", "sources", "victory", "exits", "units"]);
    expect(toggleGoal(s, map(), "exit", [0, 0], { ...P, side: 0 })).toBe("removed");
    expect((s.exits as { hexes: unknown }[])[0]!.hexes).toEqual([[1, 0]]);
  });

  it("neutral hexes go to the named zone and lose their owner; a bad zone id is refused", () => {
    const s = scn();
    const m = map();
    expect(toggleGoal(s, m, "neutral", [2, 0], P)).toBe("added");
    expect(s.neutral).toEqual([{ id: "lebanon", hexes: [[2, 0]] }]);
    expect(m.control[0]).toBe("00.");
    expect(toggleGoal(s, m, "neutral", [1, 1], { ...P, zone: "Bad Id" })).toBe("bad_zone");
    expect(toggleGoal(s, m, "neutral", [2, 0], P)).toBe("removed");
  });

  it("R-MOVE-06: a closed border is the side's to the nation of the clicked hex", () => {
    const s = scn();
    expect(nationAt(map(), [2, 0])).toBe("jordan");
    expect(toggleGoal(s, map(), "border", [0, 0], P)).toBe("no_nation");
    expect(toggleGoal(s, map(), "border", [1, 1], { ...P, side: 0 })).toBe("added");
    expect(s.closed_borders).toEqual([{ side: 0, nation: "jordan", open: false }]);
    expect(toggleGoal(s, map(), "border", [2, 1], { ...P, side: 0 })).toBe("removed");
  });
});

describe("«Победа»: thresholds, sudden death, VP per step, records (R-NM-02)", () => {
  it("thresholds: a field of an existing record in place; a new side gets both; empty removes", () => {
    const s = scn();
    setThreshold(s, 0, "victory", 12);
    expect(s.victory).toEqual([{ side: 0, decisive: 30, victory: 12 }]);
    setThreshold(s, 1, "decisive", -5);
    expect((s.victory as unknown[])[1]).toEqual({ side: 1, decisive: -5, victory: -5 });
    setThreshold(s, 0, "decisive", undefined);
    expect(s.victory).toEqual([{ side: 1, decisive: -5, victory: -5 }]);
  });

  it("sudden death: rules (no record), never (null), a number", () => {
    const s = scn();
    expect(suddenDeathOf(s, 0)).toBe("rules");
    setSuddenDeath(s, 0, "never");
    expect(s.sudden_death).toEqual([{ side: 0, threshold: null }]);
    expect(suddenDeathOf(s, 0)).toBe("never");
    setSuddenDeath(s, 0, 15);
    expect(suddenDeathOf(s, 0)).toBe(15);
    setSuddenDeath(s, 0, "rules");
    expect(s.sudden_death).toEqual([]);
    expect(Object.keys(s)).toEqual(["id", "sides", "sources", "victory", "sudden_death", "units"]);
  });

  it("VP per enemy step: per_steps 1 is left out", () => {
    const s = scn();
    setStepVp(s, 1, "per_steps", 2);
    expect(listOf(s, "vp_per_enemy_step")).toEqual([]);
    setStepVp(s, 1, "vp", 1);
    setStepVp(s, 1, "per_steps", 2);
    expect(s.vp_per_enemy_step).toEqual([{ side: 1, vp: 1, per_steps: 2 }]);
    setStepVp(s, 1, "per_steps", 1);
    expect(s.vp_per_enemy_step).toEqual([{ side: 1, vp: 1 }]);
    setStepVp(s, 1, "vp", undefined);
    expect(s.vp_per_enemy_step).toEqual([]);
  });

  it("record fields and removal", () => {
    const s = scn();
    toggleGoal(s, map(), "objective", [1, 0], P);
    setRecordField(s, "objectives", 0, "income", 3);
    setRecordField(s, "objectives", 0, "vp", 25);
    expect(s.objectives).toEqual([{ hex: [1, 0], nm_value: 5, vp: 25, income: 3 }]);
    setRecordField(s, "objectives", 0, "income", undefined);
    expect(s.objectives).toEqual([{ hex: [1, 0], nm_value: 5, vp: 25 }]);
    removeRecord(s, "objectives", 0);
    expect(s.objectives).toEqual([]);
  });
});
