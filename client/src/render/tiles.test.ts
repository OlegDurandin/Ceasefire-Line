import { describe, expect, it } from "vitest";

import { evictions, pickLevel, tilePath, visibleTiles, worldPerBakePx, type TilesMeta } from "./tiles";

const meta: TilesMeta = {
  format: "webp",
  tile_px: 512,
  px_per_km: 24,
  hex_radius_km: 2.886751345948129,
  top_left_from_hex00_km: [-2.886751345948129, -2.5],
  width_px: 2350,
  height_px: 2269,
  levels: [0, 1, 2, 3].map((z) => ({ z, width: 1, height: 1, cols: 1, rows: 1 })),
};

describe("baked tiles (R-UI-01)", () => {
  it("maps level-0 pixels to world pixels", () => {
    // 48 px hex radius / 2.887 km = 16.63 world px per km; 24 bake px per km.
    expect(worldPerBakePx(meta, 48)).toBeCloseTo(0.6928, 4);
  });

  it("picks finer levels when zooming in and clamps to the pyramid", () => {
    expect(pickLevel(meta, 48, 3)).toBe(0);
    expect(pickLevel(meta, 48, 1)).toBe(0);
    expect(pickLevel(meta, 48, 0.6)).toBe(1);
    expect(pickLevel(meta, 48, 0.25)).toBe(2);
    expect(pickLevel(meta, 48, 0.01)).toBe(3);
  });
});

// «Шестидневная война»: 10 km hexes, 12 px/km, 4901 × 4922 px in 512 px tiles.
const r = 10 / Math.sqrt(3);
const sixday: TilesMeta = {
  format: "webp",
  quality: 85,
  tile_px: 512,
  px_per_km: 12,
  hex_radius_km: r,
  top_left_from_hex00_km: [-r, -5],
  width_px: 4901,
  height_px: 4922,
  levels: [10, 5, 3, 2, 1].map((n, z) => ({ z, width: Math.ceil(4901 / 2 ** z), height: Math.ceil(4922 / 2 ** z), cols: n, rows: n })),
};
const keys = (t: { tx: number; ty: number }[]) => t.map(({ tx, ty }) => `${tx}_${ty}`);

describe("tiles by view and zoom (R-UI-02)", () => {
  it("loads only the tiles under the screen", () => {
    // Level-0 tile = 512 × 0.693 = 354.7 world px; level 0 starts at world (−48, −41.6).
    const v = { scale: 1, x: 0, y: 0 };
    expect(keys(visibleTiles(sixday, 48, v, 1000, 600, 0, 0))).toEqual(["0_0", "1_0", "2_0", "0_1", "1_1", "2_1"]);
    // The margin adds a ring of tiles on the open sides.
    expect(visibleTiles(sixday, 48, v, 1000, 600, 0, 160)).toHaveLength(12);
  });

  it("follows the pan and clamps to the level's grid", () => {
    // World (2000, 2000) at the screen's top-left corner: tiles 5–8 × 5–7.
    const v = { scale: 1, x: -2000, y: -2000 };
    const t = visibleTiles(sixday, 48, v, 1000, 600, 0, 0);
    expect(t[0]).toEqual({ tx: 5, ty: 5 });
    expect(t[t.length - 1]).toEqual({ tx: 8, ty: 7 });
    // Far past the bottom-right edge: only the last column and row exist.
    expect(visibleTiles(sixday, 48, { scale: 1, x: -3200, y: -3200 }, 1000, 600, 0, 0)).toEqual([{ tx: 9, ty: 9 }]);
  });

  it("uses the coarser grid when zoomed out", () => {
    const v = { scale: 0.5, x: 0, y: 0 };
    expect(pickLevel(sixday, 48, 0.5)).toBe(1);
    expect(visibleTiles(sixday, 48, v, 1000, 600, 1, 0)).toHaveLength(6);
    // The whole map at the coarsest level is one tile.
    expect(visibleTiles(sixday, 48, { scale: 0.1, x: 0, y: 0 }, 1600, 1000, 4)).toEqual([{ tx: 0, ty: 0 }]);
  });

  it("names tiles by level and position with the bake's extension", () => {
    expect(tilePath(sixday, 2, 1, 0)).toBe("tiles/2/1_0.webp");
  });

  it("evicts the least recently used tiles beyond the limit, never the wanted ones", () => {
    const used = new Map([
      ["0/0_0", 1],
      ["0/1_0", 2],
      ["0/2_0", 3],
      ["0/3_0", 4],
    ]);
    expect(evictions(used, new Set(["0/0_0"]), 2)).toEqual(["0/1_0", "0/2_0"]);
    expect(evictions(used, new Set(), 4)).toEqual([]);
  });
});
