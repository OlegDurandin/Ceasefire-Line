// R-UI-02 / R-UI-04 «Карта войны» (as Strategic Command's War Map): the whole
// theatre fitted into the free area, flat terrain colours by type, dashed
// control borders of the sides and the front line, units as small side flags,
// HQs as a flag in a frame, objectives as stars, a small legend. A click opens
// the normal map at that point; zooming out past the threshold opens it by
// itself (designer, 2026-11-29).
//
// Pure parts (colours, draw lists, the switch threshold, the legend) are
// tested; `WarMap` turns the draw lists into PixiJS graphics: the terrain is
// one Graphics built once, the control layer is rebuilt only when control
// changes, the marks when units or objectives change.

import { drawTerrainEdges, RIVER_STYLES } from "./map";
import { RIVER_RANKS, type ScenarioView } from "../view";

import { Container, Graphics } from "pixi.js";

import type { Box, View } from "../camera";
import { axialToOffset, hexCenter, hexCorners, offsetToAxial, sharedSide, type Point } from "../hex";
import { flagShapes, flagSvg, plainFlag, type FlagSpec } from "./flag";

/** R-UI-01: the land of the map (map.json `geo.biome`); maps without it are desert. */
export type Biome = "desert" | "temperate" | "steppe";
export const BIOMES: Biome[] = ["desert", "temperate", "steppe"];

/** map.json `geo.biome` → the war map's biome; none or unknown — desert (the 1967/1973 theatres). */
export function biomeOf(geo: { biome?: unknown } | undefined | null): Biome {
  const b = geo?.biome;
  // R-UI-01: mountain and highland art sets share the temperate war palette.
  if (b === "foothills" || b === "temperate_highland") return "temperate";
  return BIOMES.includes(b as Biome) ? (b as Biome) : "desert";
}

/**
 * Flat colours by terrain type and biome, as on SC's war map (designer,
 * 2026-11-29): the plain is sand in the desert, olive in the temperate belt,
 * yellow-olive in the steppe; dunes light sand, hills and mountains darker
 * than the biome's plain, forest dark green, water blue; a city hex keeps the
 * plain's colour (the town is a neutral marker).
 */
export const WAR_COLORS: Record<Biome, Record<string, number>> = {
  desert: { plain: 0xc4ab78, hills: 0x9e865a, mountains: 0x76634a, fortified: 0xa99670 },
  temperate: { plain: 0x7d8748, hills: 0x636b3a, mountains: 0x564b37, fortified: 0x77704a },
  steppe: { plain: 0xaba45c, hills: 0x878046, mountains: 0x675b3f, fortified: 0x8f8656 },
};
/** The same in every biome. */
const COMMON: Record<string, number> = { dunes: 0xe2cf9c, marsh: 0x5e7656, forest: 0x3e5a2c, jungle: 0x254837, scrub: 0x818450, wadi: 0xb48e6b, plateau: 0x91786e, high_mountains: 0x575766, depression: 0xbdad87, water: 0x36607f, sea: 0x30536f };
/** Unknown terrain: neutral grey. */
export const WAR_UNKNOWN = 0x777771;
/** Order of terrain types in the legend. */
const LEGEND_ORDER = ["plain", "dunes", "wadi", "depression", "hills", "plateau", "mountains", "high_mountains", "scrub", "forest", "jungle", "marsh", "fortified", "water", "city"];

export function terrainColor(terrain: string, biome: Biome = "desert"): number {
  const b = WAR_COLORS[biome];
  return (terrain === "city" ? b.plain : (b[terrain] ?? COMMON[terrain])) ?? WAR_UNKNOWN;
}

/**
 * Hex size on screen (corner radius = side, px) below which zooming out opens
 * the war map. With the map's hex of 48 world px it is the camera's lowest
 * zoom (0.25): one more step out opens the war map.
 */
export const WAR_HEX_PX = 12;
/** A click on the war map opens the normal map at least this zoomed in. */
export const WAR_CLICK_SCALE = 0.5;
/** After a switch, wheel / pinch steps are ignored this long (a trackpad's inertia). */
export const WAR_SWITCH_PAUSE_MS = 400;
/** Screen px kept free around the war map. */
export const WAR_MARGIN = 12;

/**
 * The auto-switch: a zoom by `factor` at `scale` (map hex `size` world px).
 * On the normal map, zooming out so that a hex would be smaller than
 * WAR_HEX_PX opens the war map (only when the setting is on); on the war map
 * any zoom in returns to the normal map.
 */
export function warSwitch(war: boolean, scale: number, factor: number, size: number, auto: boolean): "war" | "normal" | null {
  if (war) return factor > 1 ? "normal" : null;
  return auto && factor < 1 && size * scale * factor < WAR_HEX_PX ? "war" : null;
}

/** The war map's view: the whole map fitted into the free area with margins (no zoom limits). */
export function warView(map: Box, area: Box, margin = WAR_MARGIN): View {
  const w = Math.max(1, area.w - 2 * margin);
  const h = Math.max(1, area.h - 2 * margin);
  const scale = Math.min(w / map.w, h / map.h);
  return { scale, x: area.x + margin + (w - map.w * scale) / 2 - map.x * scale, y: area.y + margin + (h - map.h * scale) / 2 - map.y * scale };
}

/** Normal view at `scale` with world point (wx, wy) at screen point (sx, sy). */
export function viewAt(wx: number, wy: number, sx: number, sy: number, scale: number): View {
  return { scale, x: sx - wx * scale, y: sy - wy * scale };
}

/** Sub-segments of p→q: dashes `dash` long with gaps `gap` (world units). */
export function dashes(p: Point, q: Point, dash: number, gap: number): [Point, Point][] {
  const len = Math.hypot(q.x - p.x, q.y - p.y);
  if (len === 0 || dash <= 0) return [];
  const ux = (q.x - p.x) / len;
  const uy = (q.y - p.y) / len;
  const out: [Point, Point][] = [];
  for (let t = 0; t < len; t += dash + gap) {
    const e = Math.min(len, t + dash);
    out.push([
      { x: p.x + ux * t, y: p.y + uy * t },
      { x: p.x + ux * e, y: p.y + uy * e },
    ]);
  }
  return out;
}

export interface WarHex {
  col: number;
  row: number;
  terrain: string;
}

/** Static part: hex polygons by colour, city markers. */
export interface WarTerrain {
  /** colour → flat polygon points of all its hexes. */
  fills: Map<number, number[][]>;
  cities: Point[];
  /** Terrain types on the map (for the legend). */
  types: string[];
}

const flat = (pts: Point[]) => pts.flatMap((p) => [p.x, p.y]);
const center = (col: number, row: number, size: number) => hexCenter(offsetToAxial({ col, row }), size);
const DIRS: [number, number][] = [
  [1, 0],
  [1, -1],
  [0, -1],
  [-1, 0],
  [-1, 1],
  [0, 1],
];

export function warTerrain(hexes: WarHex[], size: number, biome: Biome = "desert"): WarTerrain {
  const fills = new Map<number, number[][]>();
  const cities: Point[] = [];
  const types = new Set<string>();
  for (const h of hexes) {
    const c = center(h.col, h.row, size);
    const color = terrainColor(h.terrain, biome);
    let list = fills.get(color);
    if (!list) fills.set(color, (list = []));
    // A hair larger than the hex: no seams between neighbours of one colour.
    list.push(flat(hexCorners(c, size * 1.02)));
    types.add(h.terrain);
    if (h.terrain === "city") cities.push(c);
  }
  return { fills, cities, types: LEGEND_ORDER.filter((t) => types.has(t)).concat([...types].filter((t) => !LEGEND_ORDER.includes(t))) };
}

/** Control: washes, neutral veil, dashed side borders and the front line (world segments). */
export interface WarControl {
  wash: { side: number; pts: number[] }[];
  neutral: number[][];
  /** Sides between a side's hex and unowned land (dashed, side colour). */
  borders: { side: number; a: Point; b: Point }[];
  /** Sides between hexes of two sides. */
  front: [Point, Point][];
}

export function warControl(hexes: WarHex[], owners: Map<string, number>, neutral: [number, number][], size: number): WarControl {
  const terrain = new Map<string, string>(hexes.map((h) => [`${h.col},${h.row}`, h.terrain]));
  const closed = new Set(neutral.map(([c, r]) => `${c},${r}`));
  const out: WarControl = { wash: [], neutral: [], borders: [], front: [] };
  for (const [c, r] of neutral) out.neutral.push(flat(hexCorners(center(c, r, size), size)));
  for (const [k, side] of owners) {
    const [col, row] = k.split(",").map(Number) as [number, number];
    const ax = offsetToAxial({ col, row });
    out.wash.push({ side, pts: flat(hexCorners(hexCenter(ax, size), size)) });
    for (const [dq, dr] of DIRS) {
      const nax = { q: ax.q + dq, r: ax.r + dr };
      const n = axialToOffset(nax);
      const nk = `${n.col},${n.row}`;
      const t = terrain.get(nk);
      if (t === undefined) continue; // off the map
      const other = owners.get(nk);
      if (other !== undefined) {
        if (other !== side && k < nk) out.front.push(sharedSide(ax, nax, size));
      } else if (t !== "water" || closed.has(nk)) {
        const [a, b] = sharedSide(ax, nax, size);
        out.borders.push({ side, a, b });
      }
    }
  }
  return out;
}

/** Marks: objectives (stars), units (flags), HQs (flag in a frame), air bases (a plane by the flag); world centres. */
export interface WarMarks {
  objectives: { x: number; y: number; owner: number | null; shifted: boolean }[];
  units: { x: number; y: number; side: number; hq: boolean }[];
  /** R-AIR-01: one plane per base hex however many aircraft are there; `flag` — no ground unit, the base draws its own flag. */
  air: { x: number; y: number; side: number; flag: boolean }[];
}

export function warMarks(
  units: { col: number; row: number; side: number; hq: boolean }[],
  objectives: { hex: [number, number]; owner: number | null }[],
  size: number,
  air: { col: number; row: number; side: number }[] = [],
): WarMarks {
  const occupied = new Set(units.map((u) => `${u.col},${u.row}`));
  // One mark per hex: an HQ wins over a combat unit in the same hex.
  const byHex = new Map<string, { x: number; y: number; side: number; hq: boolean }>();
  for (const u of units) {
    const k = `${u.col},${u.row}`;
    const prev = byHex.get(k);
    if (!prev || (u.hq && !prev.hq)) byHex.set(k, { ...center(u.col, u.row, size), side: u.side, hq: u.hq });
  }
  const bases = new Map<string, { x: number; y: number; side: number; flag: boolean }>();
  for (const a of air) {
    const k = `${a.col},${a.row}`;
    if (!bases.has(k)) bases.set(k, { ...center(a.col, a.row, size), side: a.side, flag: !occupied.has(k) });
  }
  const flagged = (c: number, r: number) => occupied.has(`${c},${r}`) || bases.has(`${c},${r}`);
  return {
    objectives: objectives.map((o) => ({ ...center(o.hex[0], o.hex[1], size), owner: o.owner, shifted: flagged(o.hex[0], o.hex[1]) })),
    units: [...byHex.values()],
    air: [...bases.values()],
  };
}

/** A small plane seen from above, nose up, in a 14 × 14 px box around (0, 0). */
export const PLANE: number[] = [0, -7, 1, -5, 1, -1.5, 6.5, 1.5, 6.5, 3, 1, 1.8, 1, 4.6, 3.2, 6, 3.2, 7, 0, 6.2, -3.2, 7, -3.2, 6, -1, 4.6, -1, 1.8, -6.5, 3, -6.5, 1.5, -1, -1.5, -1, -5];

/** A cheap signature of control, to rebuild the control layer only on change. */
export function controlKey(owners: Map<string, number>, neutral: [number, number][]): string {
  return [...owners].map(([k, s]) => `${k}:${s}`).sort().join(";") + "|" + neutral.map((n) => n.join(",")).join(";");
}

const css = (c: number) => `#${c.toString(16).padStart(6, "0")}`;
const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

/** R-UI-04: the legend — terrain colours of this map, unit, HQ, objective, control lines. */
export function warLegendHtml(types: string[], flag: FlagSpec | null, color: number, ru: Record<string, string>, biome: Biome = "desert", air = false, edges?: TerrainEdgeLayers): string {
  const t = (k: string) => ru[k] ?? k;
  const f = flag ?? plainFlag(css(color));
  const svgFlag = (w: number, h: number) => flagSvg(f, w, h).replace("<svg ", `<svg width="${w}" height="${h}" `);
  const row = (mark: string, key: string) => `<li><span class="wl-mark">${mark}</span>${esc(t(key))}</li>`;
  const terrain = types
    .filter((ty) => ty !== "city")
    .map((ty) => row(`<i class="wl-sw" style="background:${css(terrainColor(ty, biome))}"></i>`, `terrain.${ty}`))
    .join("");
  const layers = edges ? [
    ...RIVER_RANKS.filter(rank => edges.rivers.some(e => e.rank === rank)).map(rank => {
      const style = RIVER_STYLES[rank];
      return row(`<i class="wl-sw" style="border-top:${Math.round(style.width * 38)}px solid ${css(style.color)};height:0"></i>`, `edge.${rank}`);
    }),
    ...(edges.rails.length ? [row('<i class="wl-sw" style="border-top:3px dashed currentColor;height:0"></i>', "edge.rail")] : []),
  ].join("") : "";
  const city = types.includes("city") ? row(`<i class="wl-city"></i>`, "ui.warmap.city") : "";
  return `<div class="wl-title">${esc(t("ui.warmap.legend"))}</div><ul>${terrain}${city}${layers}
    ${row(`<i class="wl-flag">${svgFlag(15, 10)}</i>`, "ui.warmap.unit")}
    ${row(`<i class="wl-flag wl-hq">${svgFlag(15, 10)}</i>`, "ui.warmap.hq")}
    ${air ? row(`<i class="wl-plane">${planeSvg(16)}</i>`, "ui.warmap.air") : ""}
    ${row(`<i class="wl-star">★</i>`, "ui.warmap.objective")}
    ${row(`<i class="wl-front"></i>`, "ui.warmap.front")}
    ${row(`<i class="wl-border"></i>`, "ui.warmap.border")}</ul>
    <div class="wl-hint">${esc(t("ui.warmap.hint"))}</div>`;
}

/** The plane as inline SVG (legend). */
function planeSvg(px: number): string {
  const pts = PLANE.map((v) => String(v)).join(" ");
  return `<svg width="${px}" height="${px}" viewBox="-8 -8 16 16" aria-hidden="true"><polygon points="${pts}" fill="#f4efe2" stroke="#1c1a17" stroke-width="1.1" stroke-linejoin="round"/></svg>`;
}

const DARK = 0x1c1a17;
const FRONT = 0xf4efe2;
const NEUTRAL = 0x8a8a86;
const CITY = 0xd9d6cf;
const FRAME = 0xe8c25a;
const NO_OWNER = 0xd9d6cf;
const STAR = 0xe8c25a;
const WASH_ALPHA = 0.16;

/** Marks in screen px (the war map has one fixed zoom per window size). */
const FLAG_W = 15;
const FLAG_H = 10;
const STAR_R = 7;
/** The plane's offset from the hex centre (left of the flag; the shifted star is at the upper right), screen px. */
const PLANE_DX = -15;
const PLANE_DY = 0;
/** The plane's scale (its box is 14 px). */
const PLANE_SCALE = 1.25;
const PLANE_FILL = 0xf4efe2;

export interface WarData {
  owners: Map<string, number>;
  neutral: [number, number][];
  units: { col: number; row: number; side: number; hq: boolean }[];
  objectives: { hex: [number, number]; owner: number | null }[];
  /** R-AIR-01: aircraft at map bases (off-map bases are not drawn). */
  air?: { col: number; row: number; side: number }[];
}

/** The war map's PixiJS layers (world coordinates, the camera's transform). */
export type TerrainEdgeLayers = Pick<ScenarioView, "rivers" | "rails">;

export class WarMap {
  readonly root = new Container();
  private terrainG = new Graphics();
  private controlG = new Graphics();
  private marksG = new Graphics();
  private key = "";
  private marksKey = "";
  readonly terrain: WarTerrain;

  constructor(
    private hexes: WarHex[],
    private size: number,
    private colors: number[],
    private flags: (FlagSpec | null)[],
    readonly biome: Biome = "desert",
    edges?: TerrainEdgeLayers,
  ) {
    this.terrain = warTerrain(hexes, size, biome);
    for (const [color, polys] of this.terrain.fills) for (const p of polys) this.terrainG.poly(p).fill(color);
    // Towns: a small neutral square, as SC marks cities on its war map.
    const s = size * 0.2;
    for (const c of this.terrain.cities) this.terrainG.rect(c.x - s, c.y - s, 2 * s, 2 * s).fill(CITY).stroke({ width: size * 0.06, color: DARK });
    this.root.addChild(this.terrainG);
    if (edges) this.root.addChild(drawTerrainEdges(edges.rivers, edges.rails, size));
    this.root.addChild(this.controlG, this.marksG);
    this.root.visible = false;
  }

  /** Redraws what changed; `scale` — the war view's zoom (marks keep their screen size). */
  update(d: WarData, scale: number) {
    const k = `${controlKey(d.owners, d.neutral)}@${scale}`;
    if (k !== this.key) {
      this.key = k;
      this.drawControl(warControl(this.hexes, d.owners, d.neutral, this.size), scale);
    }
    const m = warMarks(d.units, d.objectives, this.size, d.air);
    const mk = `${JSON.stringify(m)}@${scale}`;
    if (mk !== this.marksKey) {
      this.marksKey = mk;
      this.drawMarks(m, scale);
    }
  }

  private drawControl(c: WarControl, scale: number) {
    const g = this.controlG.clear();
    const px = 1 / scale;
    for (const p of c.neutral) g.poly(p).fill({ color: NEUTRAL, alpha: 0.5 });
    for (const w of c.wash) {
      const color = this.colors[w.side];
      if (color !== undefined) g.poly(w.pts).fill({ color, alpha: WASH_ALPHA });
    }
    // Dashed borders of each side's territory: a dark casing under the side colour.
    const bySide = new Map<number, [Point, Point][]>();
    for (const b of c.borders) {
      let l = bySide.get(b.side);
      if (!l) bySide.set(b.side, (l = []));
      l.push(...dashes(b.a, b.b, 5 * px, 3.5 * px));
    }
    for (const [side, segs] of bySide) {
      for (const [w, color] of [
        [3 * px, DARK],
        [1.5 * px, this.colors[side] ?? FRONT],
      ] as const) {
        for (const [a, b] of segs) g.moveTo(a.x, a.y).lineTo(b.x, b.y);
        g.stroke({ width: w, color, alpha: color === DARK ? 0.6 : 1, cap: "butt" });
      }
    }
    // The front line: solid, light on dark, as on the normal map but thin.
    for (const [w, color] of [
      [4.5 * px, DARK],
      [2 * px, FRONT],
    ] as const) {
      for (const [a, b] of c.front) g.moveTo(a.x, a.y).lineTo(b.x, b.y);
      g.stroke({ width: w, color, cap: "round", join: "round" });
    }
  }

  private flag(g: Graphics, side: number, x: number, y: number, px: number) {
    const w = FLAG_W * px;
    const h = FLAG_H * px;
    const f = this.flags[side] ?? plainFlag(css(this.colors[side] ?? 0xb08d57));
    const x0 = x - w / 2;
    const y0 = y - h / 2;
    for (const s of flagShapes(f, w, h)) {
      const color = s.color;
      switch (s.kind) {
        case "rect":
          g.rect(x0 + s.x, y0 + s.y, s.w, s.h).fill(color);
          break;
        case "poly":
          g.poly(s.pts.map((v, i) => v + (i % 2 ? y0 : x0))).fill(color);
          break;
        case "circle":
          g.circle(x0 + s.cx, y0 + s.cy, s.r).fill(color);
          break;
        case "ring":
          g.circle(x0 + s.cx, y0 + s.cy, s.r).stroke({ width: s.width, color });
          break;
      }
    }
    g.rect(x0, y0, w, h).stroke({ width: 1.2 * px, color: DARK });
  }

  private drawMarks(m: WarMarks, scale: number) {
    const g = this.marksG.clear();
    const px = 1 / scale;
    const star = (o: WarMarks["objectives"][number], dx: number, dy: number) => {
      // As the objectives layer of the normal map: a gold star on a disc of the holder's colour.
      const color = o.owner === null ? NO_OWNER : (this.colors[o.owner] ?? NO_OWNER);
      const [x, y] = [o.x + dx * px, o.y + dy * px];
      g.circle(x, y, (STAR_R + 1.5) * px).fill(color).stroke({ width: 1.3 * px, color: DARK });
      g.star(x, y, 5, STAR_R * px, STAR_R * 0.45 * px).fill(STAR).stroke({ width: 0.8 * px, color: DARK });
    };
    for (const o of m.objectives) if (!o.shifted) star(o, 0, 0);
    for (const u of m.units) {
      if (u.hq) {
        const w = (FLAG_W + 6) * px;
        const h = (FLAG_H + 6) * px;
        g.rect(u.x - w / 2, u.y - h / 2, w, h).fill(FRAME).stroke({ width: 1.2 * px, color: DARK });
      }
      this.flag(g, u.side, u.x, u.y, px);
    }
    // Air bases: the side's flag where no ground unit stands, a small plane at its left.
    for (const a of m.air) {
      if (a.flag) this.flag(g, a.side, a.x, a.y, px);
      const [x, y] = [a.x + PLANE_DX * px, a.y + PLANE_DY * px];
      g.poly(PLANE.map((v, i) => (i % 2 ? y : x) + v * PLANE_SCALE * px)).fill(PLANE_FILL).stroke({ width: 1.2 * px, color: DARK, join: "round" });
    }
    // A star sharing its hex with a unit: at the hex's upper right, over the flag.
    for (const o of m.objectives) if (o.shifted) star(o, 9, -8);
  }
}
