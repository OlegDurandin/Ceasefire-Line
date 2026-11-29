import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { placeLines, type MapPlace } from "./layers";

const ru = JSON.parse(readFileSync(new URL("../../../data/locale/ru.json", import.meta.url), "utf8")) as Record<string, string>;

describe("map labels, as in SC (R-UI-02)", () => {
  const p: MapPlace = { hex: [17, 4], name: "Эль-Ариш", city: 3, source: 6, objective: { nm: 10, vp: 15 } };

  it("an objective (red) and a supply source (orange) under the name", () => {
    expect(placeLines(p, ru)).toEqual([
      { text: "Цель NM 10", kind: "objective" },
      { text: "Источник снабжения", kind: "source" },
    ]);
  });

  it("a plain city has no lines", () => {
    expect(placeLines({ ...p, source: null, objective: null }, ru)).toEqual([]);
  });

  it("the scenarios' cities, sources and objectives have Russian names", () => {
    for (const id of ["sinai67", "golan67"]) {
      const s = JSON.parse(readFileSync(new URL(`../../../data/scenarios/${id}/scenario.json`, import.meta.url), "utf8")) as {
        cities: { hex: [number, number] }[];
        objectives: { hex: [number, number] }[];
      };
      for (const { hex } of [...s.cities, ...s.objectives]) expect(ru[`place.${id}.${hex[0]}_${hex[1]}`], `${id} ${hex}`).toBeTruthy();
    }
  });
});
