// Hex control (R-MOVE-06, R-UI-02): a translucent wash of the owner's colour
// over its hexes and a front line along sides where two sides' hexes meet;
// neutral closed territory under a grey veil (not a side colour).

import { Graphics } from "pixi.js";

import { axialToOffset, hexCenter, hexCorners, offsetToAxial, sharedSide, type Point } from "../hex";

const WASH_ALPHA = 0.14;
const NEUTRAL = 0x8a8a86;
const NEUTRAL_ALPHA = 0.5;
const NEUTRAL_EDGE = 0xd9d6cf;
const FRONT = 0xf4efe2;
const FRONT_EDGE = 0x1c1a17;

const flat = (pts: Point[]) => pts.flatMap((p) => [p.x, p.y]);
const DIRS: [number, number][] = [
  [1, 0],
  [1, -1],
  [0, -1],
  [-1, 0],
  [-1, 1],
  [0, 1],
];

/** Sides between hexes owned by different sides, each pair once. */
export function frontSides(owners: Map<string, number>): [[number, number], [number, number]][] {
  const out: [[number, number], [number, number]][] = [];
  for (const [key, side] of owners) {
    const [col, row] = key.split(",").map(Number) as [number, number];
    const ax = offsetToAxial({ col, row });
    for (const [dq, dr] of DIRS) {
      const n = axialToOffset({ q: ax.q + dq, r: ax.r + dr });
      const nk = `${n.col},${n.row}`;
      const other = owners.get(nk);
      if (other !== undefined && other !== side && key < nk) out.push([[col, row], [n.col, n.row]]);
    }
  }
  return out;
}

/** `wash` — R-UI-02 «Цвета сторон»: the owner colour over its hexes (off: only the front line and neutral veil). */
export function drawControl(g: Graphics, size: number, owners: Map<string, number>, colors: number[], neutral: [number, number][] = [], wash = true) {
  g.clear();
  const closed = new Set(neutral.map(([c, r]) => `${c},${r}`));
  for (const [col, row] of neutral) {
    g.poly(flat(hexCorners(hexCenter(offsetToAxial({ col, row }), size), size))).fill({ color: NEUTRAL, alpha: NEUTRAL_ALPHA });
  }
  // Border of the neutral territory: sides towards hexes that are not neutral.
  for (const [col, row] of neutral) {
    const ax = offsetToAxial({ col, row });
    for (const [dq, dr] of DIRS) {
      const n = axialToOffset({ q: ax.q + dq, r: ax.r + dr });
      if (closed.has(`${n.col},${n.row}`)) continue;
      const [p, q] = sharedSide(ax, { q: ax.q + dq, r: ax.r + dr }, size);
      g.moveTo(p.x, p.y).lineTo(q.x, q.y);
    }
  }
  if (neutral.length) g.stroke({ width: size * 0.05, color: NEUTRAL_EDGE, alpha: 0.8, cap: "round" });
  for (const [key, side] of wash ? owners : new Map<string, number>()) {
    const [col, row] = key.split(",").map(Number) as [number, number];
    const color = colors[side];
    if (color === undefined) continue;
    g.poly(flat(hexCorners(hexCenter(offsetToAxial({ col, row }), size), size))).fill({ color, alpha: WASH_ALPHA });
  }
  const front = frontSides(owners);
  const seg = (w: number, color: number) => {
    for (const [a, b] of front) {
      const [p, q] = sharedSide(offsetToAxial({ col: a[0], row: a[1] }), offsetToAxial({ col: b[0], row: b[1] }), size);
      g.moveTo(p.x, p.y).lineTo(q.x, q.y);
    }
    g.stroke({ width: w, color, cap: "round", join: "round" });
  };
  seg(size * 0.16, FRONT_EDGE);
  seg(size * 0.08, FRONT);
}

// ---------------------------------------------------------------- stage 4b

/** WASM `state().ceasefires[]` (R-EVT-01 `nation_ceasefire`). */
export interface CeasefireView {
  nation: string;
  side: number;
  turn: number;
  hexes: [number, number][];
}

/** WASM `state().closed_borders[]` (R-MOVE-06). */
export interface ClosedBorderView {
  side: number;
  nation: string;
  open: boolean;
}

/**
 * R-UI-02, R-EVT-01: the hexes under the grey veil — neutral territory and
 * the frozen hexes of every nation in ceasefire, each hex once (the same
 * veil as the neutral closed territory).
 */
export function veilHexes(neutral: [number, number][], ceasefires: CeasefireView[]): [number, number][] {
  const seen = new Set<string>();
  const out: [number, number][] = [];
  for (const h of [...neutral, ...ceasefires.flatMap((c) => c.hexes)]) {
    const k = `${h[0]},${h[1]}`;
    if (seen.has(k)) continue;
    seen.add(k);
    out.push([h[0], h[1]]);
  }
  return out;
}

/** The ceasefire nation of each frozen hex ("col,row" → nation id). */
export function ceasefireAt(ceasefires: CeasefireView[]): Map<string, string> {
  return new Map(ceasefires.flatMap((c) => c.hexes.map((h) => [`${h[0]},${h[1]}`, c.nation] as const)));
}

/**
 * R-MOVE-06: the hexes `viewer`'s ground units may not enter because of a
 * closed border — the nation's hexes its own side holds ("col,row" → nation);
 * a nation in ceasefire is left out (its hexes are under the veil).
 * `viewer` null — none.
 */
export function closedHexes(
  viewer: number | null,
  borders: ClosedBorderView[],
  nationHexes: Map<string, string>,
  nationSide: Map<string, number>,
  owners: Map<string, number>,
  ceasefires: CeasefireView[] = [],
): Map<string, string> {
  const out = new Map<string, string>();
  if (viewer === null) return out;
  const outOfWar = new Set(ceasefires.map((c) => c.nation));
  const shut = new Set(borders.filter((b) => b.side === viewer && !b.open && !outOfWar.has(b.nation)).map((b) => b.nation));
  if (!shut.size) return out;
  for (const [k, nation] of nationHexes) {
    if (shut.has(nation) && owners.get(k) === nationSide.get(nation)) out.set(k, nation);
  }
  return out;
}

/**
 * R-MOVE-06: the hexes behind every closed border, whichever side it is
 * closed to — the dashed line is seen by both sides (designer decision
 * 2026-11-29), not only by the side that may not enter.
 */
export function closedBorderHexes(
  borders: ClosedBorderView[],
  nationHexes: Map<string, string>,
  nationSide: Map<string, number>,
  owners: Map<string, number>,
  ceasefires: CeasefireView[] = [],
): Map<string, string> {
  const out = new Map<string, string>();
  for (const side of new Set(borders.map((b) => b.side))) {
    for (const [k, nation] of closedHexes(side, borders, nationHexes, nationSide, owners, ceasefires)) out.set(k, nation);
  }
  return out;
}

/**
 * Sides of the closed hexes towards hexes that are not closed and where
 * `across(from, to)` holds (the play: on the map and not held by the closed
 * nation's own side — the border with the viewer, not between allies).
 */
export function closedBorderSides(closed: Map<string, string>, across: (from: string, to: string) => boolean): [[number, number], [number, number]][] {
  const out: [[number, number], [number, number]][] = [];
  for (const key of closed.keys()) {
    const [col, row] = key.split(",").map(Number) as [number, number];
    const ax = offsetToAxial({ col, row });
    for (const [dq, dr] of DIRS) {
      const n = axialToOffset({ q: ax.q + dq, r: ax.r + dr });
      const nk = `${n.col},${n.row}`;
      if (!closed.has(nk) && across(key, nk)) out.push([[col, row], [n.col, n.row]]);
    }
  }
  return out;
}

const BORDER = 0xd8342c;

/** R-MOVE-06: a dashed red line along a closed border, a little inside the closed hexes. */
export function drawClosedBorder(g: Graphics, size: number, sides: [[number, number], [number, number]][]) {
  if (!sides.length) return;
  const dashes = 3;
  const k = 0.12;
  for (const [a, b] of sides) {
    const ax = offsetToAxial({ col: a[0], row: a[1] });
    const [p, q] = sharedSide(ax, offsetToAxial({ col: b[0], row: b[1] }), size);
    // Pulled towards the closed hex's centre, so the front line on the side stays visible.
    const c = hexCenter(ax, size);
    const p2 = { x: p.x + (c.x - p.x) * k, y: p.y + (c.y - p.y) * k };
    const q2 = { x: q.x + (c.x - q.x) * k, y: q.y + (c.y - q.y) * k };
    for (let i = 0; i < dashes; i++) {
      const s = (i + 0.15) / dashes;
      const e = (i + 0.75) / dashes;
      g.moveTo(p2.x + (q2.x - p2.x) * s, p2.y + (q2.y - p2.y) * s).lineTo(p2.x + (q2.x - p2.x) * e, p2.y + (q2.y - p2.y) * e);
    }
  }
  g.stroke({ width: size * 0.09, color: BORDER, alpha: 0.95, cap: "round" });
}
