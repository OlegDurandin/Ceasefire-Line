import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { mapObjectDraws, type MapObjectData } from "./objects";

describe("map objects (R-UI-02)", () => {
  const objects: MapObjectData[] = [
    { hex: [12, 5], sprite: "obj_oil_field" },
    { hex: [17, 5], sprite: "obj_oil_field" },
    { hex: [3, 3], sprite: "obj_oil_field", state: "burning" },
  ];

  it("r_ui_02_objects_at_their_hexes", () => {
    expect(mapObjectDraws(objects, [])).toEqual([
      { col: 12, row: 5, sprite: "obj_oil_field", burning: false },
      { col: 17, row: 5, sprite: "obj_oil_field", burning: false },
      { col: 3, row: 3, sprite: "obj_oil_field", burning: true },
    ]);
  });

  it("r_eco_01_field_burns_while_its_income_is_cut", () => {
    const draws = mapObjectDraws(objects, [
      { hex: [12, 5], income_mod: { mult: 0, phases_left: 3 } },
      { hex: [17, 5], income_mod: { mult: 1.5, phases_left: 2 } },
    ]);
    expect(draws.map((d) => d.burning)).toEqual([true, false, true]);
    expect(mapObjectDraws(objects, [{ hex: [12, 5], income_mod: null }])[0]!.burning).toBe(false);
  });

  it("r_ui_02_oil_junction_fields_are_objectives_with_the_oil_field_sprite", () => {
    const s = JSON.parse(readFileSync(new URL("../../../data/scenarios/oil_junction/scenario.json", import.meta.url), "utf8")) as {
      map_objects: MapObjectData[];
      objectives: { hex: [number, number]; income?: number }[];
    };
    expect(s.map_objects).toHaveLength(4);
    for (const o of s.map_objects) {
      expect(o.sprite).toBe("obj_oil_field");
      expect(s.objectives.some((x) => x.hex[0] === o.hex[0] && x.hex[1] === o.hex[1] && (x.income ?? 0) > 0), String(o.hex)).toBe(true);
    }
  });
});
