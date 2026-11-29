import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { APP6_RATIO, app6Shapes, app6Svg } from "./app6";
import { app6TokenHtml } from "../ui/token-svg";

const units = JSON.parse(readFileSync(new URL("../../../data/units.json", import.meta.url), "utf8")) as { units: { id: string }[] };

describe("APP-6 symbols drawn by code (R-UI-03, R-UI-06)", () => {
  it("every unit class of data/units.json has its own icon inside the frame", () => {
    const seen = new Set<string>();
    for (const { id } of units.units) {
      const shapes = app6Shapes(id, 60, 40);
      expect(shapes.length, id).toBeGreaterThan(0);
      const sig = JSON.stringify(shapes);
      expect(seen.has(sig), `${id} looks like another class`).toBe(false);
      seen.add(sig);
    }
    expect(app6Shapes("lava", 60, 40)).toEqual([]);
  });

  it("infantry is the ✕ corner to corner, armour a track oval, mechanised both", () => {
    expect(app6Shapes("infantry", 60, 40)).toEqual([
      { kind: "line", pts: [0, 0, 60, 40] },
      { kind: "line", pts: [0, 40, 60, 0] },
    ]);
    const tank = app6Shapes("tank", 60, 40);
    expect(tank).toHaveLength(1);
    expect(tank[0]).toMatchObject({ kind: "oval", cx: 30, cy: 20, fill: false });
    expect(app6Shapes("mech", 60, 40)).toEqual([...app6Shapes("infantry", 60, 40), ...tank]);
    expect(app6Shapes("artillery", 60, 40)[0]).toMatchObject({ kind: "oval", cx: 30, cy: 20, fill: true });
  });

  it("SVG: a 3 : 2 frame in the side colour, the icon in black", () => {
    const svg = app6Svg("tank", 60, 0x9fb3bf);
    expect(APP6_RATIO).toBe(1.5);
    expect(svg).toContain('<rect x="0" y="0" width="60" height="40" fill="#9fb3bf"');
    expect(svg).toContain("<ellipse");
    // HQ: the staff below the frame makes the picture taller.
    expect(app6Svg("hq", 60, 0x9fb3bf)).toMatch(/height="(\d+(\.\d)?)"/);
    const h = (s: string) => Number(/ height="([\d.]+)"/.exec(s)![1]);
    expect(h(app6Svg("hq", 60, 0))).toBeGreaterThan(h(app6Svg("tank", 60, 0)));
  });

  it("the options preview: symbol, flag and strength as on the map", () => {
    const html = app6TokenHtml("tank", 84, 0xb59c63, null, "10");
    expect(html).toContain('fill="#b59c63"');
    expect(html).toContain(">10</span>");
  });
});
