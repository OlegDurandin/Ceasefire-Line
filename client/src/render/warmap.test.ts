import { describe, expect, it } from "vitest";

import { MIN_SCALE } from "../camera";
import { hexCenter, offsetToAxial } from "../hex";
import { parseFlag } from "./flag";
import { controlKey, dashes, terrainColor, viewAt, WAR_COLORS, WAR_HEX_PX, WAR_UNKNOWN, warControl, warLegendHtml, warMarks, warSwitch, warTerrain, warView } from "./warmap";

const SIZE = 48;

describe("war map (R-UI-02, R-UI-04)", () => {
  it("flat colours by terrain type, as on SC's war map", () => {
    expect(terrainColor("water")).toBe(WAR_COLORS.water);
    expect(terrainColor("dunes")).not.toBe(terrainColor("plain"));
    expect(terrainColor("forest")).not.toBe(terrainColor("plain"));
    expect(terrainColor("lava")).toBe(WAR_UNKNOWN);
    // City hexes keep the plain colour; the town is a marker.
    expect(terrainColor("city")).toBe(terrainColor("plain"));
  });

  it("auto-switch: a hex below 12 px on zoom-out opens it, any zoom-in closes it", () => {
    // 48 px hex: the threshold is the camera's lowest zoom.
    expect(WAR_HEX_PX / SIZE).toBe(MIN_SCALE);
    expect(warSwitch(false, 0.25, 0.9, SIZE, true)).toBe("war");
    expect(warSwitch(false, 0.3, 0.9, SIZE, true)).toBeNull();
    expect(warSwitch(false, 0.25, 1.1, SIZE, true)).toBeNull();
    expect(warSwitch(false, 0.25, 0.9, SIZE, false)).toBeNull();
    expect(warSwitch(true, 0.2, 1.1, SIZE, true)).toBe("normal");
    expect(warSwitch(true, 0.2, 1.1, SIZE, false)).toBe("normal");
    expect(warSwitch(true, 0.2, 0.9, SIZE, true)).toBeNull();
  });

  it("the war view fits the whole map into the free area with margins, below the zoom limit too", () => {
    const v = warView({ x: 0, y: 0, w: 4000, h: 2000 }, { x: 100, y: 50, w: 1024, h: 600 }, 12);
    expect(v.scale).toBeCloseTo(1000 / 4000);
    expect(v.x).toBeCloseTo(112);
    expect(v.y).toBeCloseTo(50 + 12 + (576 - 500) / 2);
    expect(warView({ x: 0, y: 0, w: 40000, h: 100 }, { x: 0, y: 0, w: 1024, h: 600 }, 12).scale).toBeLessThan(MIN_SCALE);
    const back = viewAt(500, 300, 800, 400, 0.5);
    expect(back.x + 500 * back.scale).toBe(800);
    expect(back.y + 300 * back.scale).toBe(400);
  });

  it("dashes cover the segment with gaps", () => {
    const d = dashes({ x: 0, y: 0 }, { x: 10, y: 0 }, 3, 2);
    expect(d.map(([a, b]) => [a.x, b.x])).toEqual([
      [0, 3],
      [5, 8],
    ]);
    expect(dashes({ x: 1, y: 1 }, { x: 1, y: 1 }, 3, 2)).toEqual([]);
  });

  it("draw list: terrain by colour, towns, types for the legend", () => {
    const t = warTerrain(
      [
        { col: 0, row: 0, terrain: "plain" },
        { col: 1, row: 0, terrain: "city" },
        { col: 2, row: 0, terrain: "water" },
      ],
      SIZE,
    );
    expect(t.fills.get(terrainColor("plain"))?.length).toBe(2);
    expect(t.fills.get(terrainColor("water"))?.length).toBe(1);
    expect(t.fills.get(terrainColor("plain"))![0]!.length).toBe(12);
    expect(t.cities).toEqual([hexCenter(offsetToAxial({ col: 1, row: 0 }), SIZE)]);
    expect(t.types).toEqual(["plain", "water", "city"]);
  });

  it("draw list: front between sides, dashed borders towards unowned land only", () => {
    const hexes = [
      { col: 0, row: 0, terrain: "plain" },
      { col: 1, row: 0, terrain: "plain" },
      { col: 2, row: 0, terrain: "plain" },
      { col: 0, row: 1, terrain: "water" },
    ];
    const owners = new Map([
      ["0,0", 0],
      ["1,0", 1],
    ]);
    const c = warControl(hexes, owners, [], SIZE);
    expect(c.front.length).toBe(1);
    expect(c.wash.map((w) => w.side).sort()).toEqual([0, 1]);
    // (1,0) borders unowned plain (2,0); (0,0) borders only water and side 1.
    expect(c.borders.map((b) => b.side)).toEqual([1]);
    expect(controlKey(owners, [])).toBe(controlKey(new Map([...owners].reverse()), []));
    expect(controlKey(owners, [])).not.toBe(controlKey(new Map([["0,0", 1]]), []));
  });

  it("draw list: one mark per hex (HQ first), a star beside a unit moves aside", () => {
    const m = warMarks(
      [
        { col: 3, row: 3, side: 0, hq: false },
        { col: 3, row: 3, side: 0, hq: true },
        { col: 5, row: 1, side: 1, hq: false },
      ],
      [
        { hex: [3, 3], owner: 0 },
        { hex: [7, 7], owner: null },
      ],
      SIZE,
    );
    expect(m.units.length).toBe(2);
    expect(m.units.find((u) => u.side === 0)?.hq).toBe(true);
    expect(m.objectives.map((o) => o.shifted)).toEqual([true, false]);
  });

  it("legend: terrain of this map, unit, HQ, objective, lines — texts from the locale", () => {
    const ru = { "terrain.plain": "Равнина", "terrain.water": "Вода", "ui.warmap.unit": "Юнит", "ui.warmap.hq": "Штаб", "ui.warmap.objective": "Цель", "ui.warmap.city": "Город" };
    const html = warLegendHtml(["plain", "water", "city"], parseFlag([["#ffffff", 1]]), 0x9fb3bf, ru);
    expect(html).toContain("Равнина");
    expect(html).toContain("Вода");
    expect(html).not.toContain("terrain.city");
    expect(html).toContain("Город");
    expect(html).toContain("Юнит");
    expect(html).toContain("Штаб");
    expect(html).toContain("Цель");
    expect(html).toContain("ui.warmap.front");
    expect(html).toContain(`background:#${terrainColor("water").toString(16)}`);
    expect(html).toContain("<svg width=");
    expect(warLegendHtml([], null, 0x9fb3bf, {})).toContain("#9fb3bf");
  });
});
