import { readFileSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { SQRT3, hexCenter, offsetToAxial } from "../hex";
import { covered, labelPoint, layoutGlyphs, tokenBox } from "./labels";
import { allTexts } from "../test-texts";

// Common texts plus every scenario's own (designer 2026-12-07).
const ru = allTexts("ru");

describe("map text labels (R-UI-02, designer 2026-11-29)", () => {
  it("whole positions are hex centres, in between linear", () => {
    for (const [col, row] of [
      [0, 0],
      [1, 0],
      [4, 7],
      [7, 3],
    ] as [number, number][]) {
      const c = hexCenter(offsetToAxial({ col, row }), 48);
      const p = labelPoint([col, row], 48);
      expect(p.x).toBeCloseTo(c.x);
      expect(p.y).toBeCloseTo(c.y);
    }
    // Halfway between columns: a quarter of a row down.
    expect(labelPoint([0.5, 2], 48).y).toBeCloseTo(SQRT3 * 48 * 2.25);
    expect(labelPoint([1.5, 2], 48).y).toBeCloseTo(SQRT3 * 48 * 2.25);
  });

  it("letters are laid out along the rotated baseline, centred on the point", () => {
    const g = layoutGlyphs(["a", "b"], [10, 10], 4, { x: 100, y: 50 }, 90);
    expect(g[0]!.x).toBeCloseTo(100);
    expect(g[0]!.y).toBeCloseTo(43);
    expect(g[1]!.y).toBeCloseTo(57);
  });

  it("a letter under a unit token is covered", () => {
    const box = tokenBox({ x: 0, y: 0 }, 48);
    expect(covered({ x: 0, y: -30 }, 5, [box])).toBe(true);
    expect(covered({ x: 200, y: 0 }, 5, [box])).toBe(false);
  });

  it("the scenarios' labels have Russian texts", () => {
    for (const id of ["sinai67", "golan67"]) {
      const m = JSON.parse(readFileSync(new URL(`../../../data/scenarios/${id}/map.json`, import.meta.url), "utf8")) as { labels?: { key: string }[] };
      expect(m.labels?.length, id).toBeGreaterThan(0);
      for (const l of m.labels ?? []) expect(ru[l.key], l.key).toBeTruthy();
    }
  });
});
