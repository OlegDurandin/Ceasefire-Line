import { describe, expect, it } from "vitest";

import {
  addUnit,
  cycleEdge,
  deleteUnit,
  duplicateUnit,
  edgeState,
  moveUnit,
  nationsOf,
  newUnit,
  nextSelection,
  paintControl,
  paintEdge,
  paintTerrain,
  parseWhen,
  placeUnit,
  terrainAt,
  updateUnit,
  type MapDoc,
  type ScenarioDoc,
} from "./model";

const map = (): MapDoc => ({
  width: 3,
  height: 2,
  legend: { p: { terrain: "plain" }, h: { terrain: "hills" } },
  terrain: ["ppp", "ppp"],
  control_legend: { "0": 0 },
  control: ["0..", "0.."],
  roads: [[[0, 0], [1, 0], [2, 0]]],
  canals: [],
  bridges: [],
});

describe("editor model", () => {
  it("paints terrain, adding legend characters when needed", () => {
    const m = map();
    paintTerrain(m, [1, 1], "hills");
    paintTerrain(m, [2, 1], "water");
    paintTerrain(m, [0, 1], "mountains", true);
    expect(m.terrain[1]).toBe(`${Object.keys(m.legend).find((k) => m.legend[k]!.terrain === "mountains")}hw`);
    expect(terrainAt(m, [2, 1])).toEqual({ terrain: "water", pass: false });
    expect(terrainAt(m, [0, 1])).toEqual({ terrain: "mountains", pass: true });
  });

  it("paints control and nobody", () => {
    const m = map();
    paintControl(m, [2, 0], 1);
    paintControl(m, [0, 0], null);
    expect(m.control[0]).toBe("..1");
    expect(m.control_legend["1"]).toBe(1);
  });

  it("cycles a hex side through road, dirt road, canal, bridge, destroyed bridge", () => {
    const m = map();
    const a: [number, number] = [0, 0];
    const b: [number, number] = [1, 0];
    expect(edgeState(m, a, b)).toBe("road");
    expect(cycleEdge(m, a, b)).toBe("track");
    expect(m.tracks).toEqual([[a, b]]);
    expect(cycleEdge(m, a, b)).toBe("canal");
    expect(m.tracks).toHaveLength(0);
    expect(cycleEdge(m, a, b)).toBe("bridge");
    expect(m.bridges).toHaveLength(1);
    expect(cycleEdge(m, a, b)).toBe("destroyed");
    expect(m.destroyed_bridges).toHaveLength(1);
    expect(m.bridges).toHaveLength(0);
    expect(cycleEdge(m, a, b)).toBe("none");
    expect(m.canals).toHaveLength(0);
    // The other road segment of the original polyline survived normalisation.
    expect(edgeState(m, [1, 0], [2, 0])).toBe("road");
  });

  it("edits rail, river rank and crossing independently (R-UI-01)", () => {
    const m = map();
    const a: [number, number] = [0, 0];
    const b: [number, number] = [1, 0];
    paintEdge(m, a, b, "rail");
    paintEdge(m, a, b, "stream");
    paintEdge(m, b, a, "major");
    paintEdge(m, a, b, "river_bridge");
    expect(m.schema_version).toBe(1);
    expect(m.rails).toEqual([[a, b]]);
    expect(m.rivers).toEqual([{ a: b, b: a, rank: "major" }]);
    expect(m.bridges).toEqual([[a, b]]);
    paintEdge(m, a, b, "major");
    expect(m.rivers).toEqual([]);
    expect(m.bridges).toEqual([]);
    expect(m.rails).toEqual([[a, b]]);
    expect(edgeState(m, a, b)).toBe("road");
  });

  it("places, replaces and removes units", () => {
    const scn: ScenarioDoc = { sides: [{ id: 0, key: "isr" }], units: [] };
    placeUnit(scn, [1, 1], { class: "tank", side: 0, hex: [0, 0], morale_pct: 85 });
    placeUnit(scn, [1, 1], { class: "infantry", side: 0, hex: [0, 0], morale_pct: 85 });
    expect(scn.units).toEqual([{ class: "infantry", side: 0, hex: [1, 1], morale_pct: 85 }]);
    placeUnit(scn, [1, 1], null);
    expect(scn.units).toHaveLength(0);
  });

  const scenario = (): ScenarioDoc => ({
    sides: [
      { id: 0, key: "isr" },
      { id: 1, key: "syr" },
    ],
    units: [
      { class: "tank", side: 0, hex: [1, 1], exp: 100, morale_pct: 85, nation: "israel", source: "a book", confirmed: false, _comment: "keep me" },
      { class: "infantry", side: 0, hex: [2, 1], morale_pct: 85, nation: "israel" },
      { class: "infantry", side: 1, hex: [5, 5], morale_pct: 70, nation: "syria", when: { first_strike: "free" } },
      { class: "infantry", side: 1, hex: [5, 5], morale_pct: 70, nation: "syria", when: { first_strike: "none" } },
    ],
  });

  it("R-UI-01: selects units on a hex in turn, then nothing", () => {
    const s = scenario();
    expect(nextSelection(s, [1, 1], null)).toBe(0);
    expect(nextSelection(s, [1, 1], 0)).toBe(null);
    expect(nextSelection(s, [1, 1], 1)).toBe(0);
    expect(nextSelection(s, [5, 5], null)).toBe(2);
    expect(nextSelection(s, [5, 5], 2)).toBe(3);
    expect(nextSelection(s, [5, 5], 3)).toBe(null);
    expect(nextSelection(s, [0, 0], 1)).toBe(null);
  });

  it("R-UI-01: moves a unit only to an empty hex", () => {
    const s = scenario();
    expect(moveUnit(s, 0, [2, 1])).toBe(false);
    expect(s.units[0]!.hex).toEqual([1, 1]);
    expect(moveUnit(s, 0, [3, 4])).toBe(true);
    expect(s.units[0]!.hex).toEqual([3, 4]);
  });

  it("R-UI-01: duplicates every field next to the original, deletes", () => {
    const s = scenario();
    expect(duplicateUnit(s, 0, [2, 1])).toBe(null);
    expect(duplicateUnit(s, 0, [0, 0])).toBe(1);
    expect(s.units[1]).toEqual({ ...s.units[0], hex: [0, 0] });
    s.units[1]!.hex[0] = 9;
    expect(s.units[0]!.hex).toEqual([1, 1]);
    deleteUnit(s, 1);
    expect(s.units).toHaveLength(4);
    expect(s.units[1]!.class).toBe("infantry");
  });

  it("R-UI-01: edits keep field order and fields the editor does not know", () => {
    const s = scenario();
    const before = Object.keys(s.units[0]!);
    updateUnit(s, 0, "morale_pct", 90);
    updateUnit(s, 0, "exp", undefined);
    updateUnit(s, 0, "strength", 7);
    updateUnit(s, 0, "morale_pct", null); // required: kept
    moveUnit(s, 0, [4, 4]);
    // What the save endpoint writes: the document through JSON.
    const saved = JSON.parse(JSON.stringify(s, null, 2)) as ScenarioDoc;
    expect(Object.keys(saved.units[0]!)).toEqual([...before.filter((k) => k !== "exp"), "strength"]);
    expect(saved.units[0]).toMatchObject({ morale_pct: 90, hex: [4, 4], source: "a book", confirmed: false, _comment: "keep me", strength: 7 });
    expect(saved.units.slice(1)).toEqual(scenario().units.slice(1));
  });

  it("R-UI-01: when is a JSON object of strings or empty", () => {
    expect(parseWhen("")).toEqual({ ok: true, value: null });
    expect(parseWhen("{}")).toEqual({ ok: true, value: null });
    expect(parseWhen('{"first_strike": "free"}')).toEqual({ ok: true, value: { first_strike: "free" } });
    expect(parseWhen('{"a": 1}').ok).toBe(false);
    expect(parseWhen("[1]").ok).toBe(false);
    expect(parseWhen("{oops").ok).toBe(false);
  });

  it("R-UI-01: a new unit takes the side's nation and usual morale", () => {
    const s = scenario();
    expect(newUnit(s, "hq", 1, [0, 1], 6)).toEqual({ class: "hq", side: 1, hex: [0, 1], morale_pct: 70, nation: "syria", hq_rating: 6 });
    const empty: ScenarioDoc = { sides: [{ id: 0, key: "isr" }], units: [], nations: [{ id: "israel", side: 0 }] };
    expect(newUnit(empty, "tank", 0, [0, 0])).toEqual({ class: "tank", side: 0, hex: [0, 0], morale_pct: 80, nation: "israel" });
    expect(nationsOf(s)).toEqual(["israel", "syria"]);
    expect(addUnit(s, newUnit(s, "tank", 0, [1, 1]))).toBe(null);
    expect(addUnit(s, newUnit(s, "tank", 0, [0, 0]))).toBe(4);
  });
});
