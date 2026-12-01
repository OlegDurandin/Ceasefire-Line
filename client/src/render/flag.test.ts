import { describe, expect, it } from "vitest";

import { flagCss, flagShapes, flagSvg, parseFlag, type FlagBook } from "./flag";

// A book of named flags like data/flags.json (empty for now: scenarios give
// their flags inline).
const book: FlagBook = {
  teal: { stripes: [["#1f5f6b", 0.3], ["#d8c48a", 0.4], ["#1f5f6b", 0.3]], emblem: { shape: "diamond", color: "#a33b2f", size: 0.5 } },
  ring: { stripes: [["#5b6168", 0.5], ["#7a1f2b", 0.5]], emblem: { shape: "ring", color: "#e0b648", size: 0.62 } },
  ochre: { stripes: [["#b8862f", 0.3], ["#2f5a3a", 0.4], ["#b8862f", 0.3]], vertical: true, emblem: { shape: "disc", color: "#f2efe6", size: 0.45 } },
};

describe("flags drawn by code (R-UI-03, GDD section 14)", () => {
  it("the old stripe list still parses as horizontal stripes", () => {
    const f = parseFlag([["#ffffff", 1], ["#2b59c3", 3]])!;
    expect(f).toEqual({ stripes: [["#ffffff", 0.25], ["#2b59c3", 0.75]], vertical: false, emblem: null });
    expect(flagCss(f, "#999")).toBe("linear-gradient(#ffffff 0% 25%, #2b59c3 25% 100%)");
  });

  it("named flags from the book have emblems", () => {
    for (const id of ["teal", "ring", "ochre"]) {
      const f = parseFlag(id, book);
      expect(f, id).not.toBeNull();
      expect(f!.emblem, id).not.toBeNull();
    }
    expect(parseFlag("ochre", book)!.vertical).toBe(true);
    expect(parseFlag("nowhere", book)).toBeNull();
  });

  it("vertical stripes run left to right; emblems sit in the centre", () => {
    const shapes = flagShapes(parseFlag("ochre", book)!, 30, 20);
    expect(shapes.slice(0, 3).map((s) => (s.kind === "rect" ? [s.x, s.w] : null))).toEqual([[0, 9], [9, 12], [21, 9]]);
    expect(shapes[3]).toMatchObject({ kind: "circle", cx: 15, cy: 10 });
    const star = flagShapes({ stripes: [["#000000", 1]], vertical: false, emblem: { shape: "star", color: "#ffffff", size: 0.5 } }, 30, 20)[1]!;
    expect(star.kind).toBe("poly");
    if (star.kind === "poly") {
      expect(star.pts).toHaveLength(24);
      expect(star.pts[0]).toBeCloseTo(15);
      expect(star.pts[1]).toBeCloseTo(5);
    }
  });

  it("crescent and star: a field-coloured circle cuts the crescent, the star points to the hoist", () => {
    const f = parseFlag({ stripes: [["#e30a17", 1]], emblem: { shape: "crescent_star", color: "#ffffff", size: 0.5 } })!;
    const s = flagShapes(f, 30, 20);
    expect(s.map((x) => x.kind)).toEqual(["rect", "circle", "circle", "poly"]);
    const [outer, inner, star] = [s[1]!, s[2]!, s[3]!];
    if (outer.kind !== "circle" || inner.kind !== "circle" || star.kind !== "poly") throw new Error("shapes");
    expect(inner.color).toBe("#e30a17");
    expect(inner.r).toBeLessThan(outer.r);
    expect(inner.cx).toBeGreaterThan(outer.cx);
    expect(star.pts).toHaveLength(20);
    // The first star point is its leftmost one, right of the crescent's centre.
    const xs = star.pts.filter((_, i) => i % 2 === 0);
    expect(star.pts[0]).toBeCloseTo(Math.min(...xs));
    expect(star.pts[0]).toBeGreaterThan(outer.cx);
  });

  it("the island of Cyprus is one copper polygon inside the flag", () => {
    const f = parseFlag({ stripes: [["#ffffff", 1]], emblem: { shape: "island_cyprus", color: "#c46f12", size: 0.42 } })!;
    const s = flagShapes(f, 30, 20);
    expect(s).toHaveLength(2);
    const island = s[1]!;
    expect(island).toMatchObject({ kind: "poly", color: "#c46f12" });
    if (island.kind === "poly") {
      expect(island.pts).toHaveLength(20);
      for (let i = 0; i < island.pts.length; i += 2) {
        expect(island.pts[i]).toBeGreaterThan(0);
        expect(island.pts[i]).toBeLessThan(30);
        expect(island.pts[i + 1]).toBeGreaterThan(0);
        expect(island.pts[i + 1]).toBeLessThan(20);
      }
    }
  });

  it("an emblem flag becomes an SVG background safe inside a style attribute", () => {
    const f = parseFlag("ring", book)!;
    expect(flagSvg(f)).toContain('stroke="#e0b648"');
    const css = flagCss(f, "#999");
    expect(css.startsWith("url('data:image/svg+xml,")).toBe(true);
    expect(css).not.toContain('"');
  });
});
