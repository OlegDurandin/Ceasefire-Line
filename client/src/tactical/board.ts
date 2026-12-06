// The tactical map on the PixiJS canvas (T-UI-01, readability redesign
// 2026-11-30). Drawn once per state change in world units (hex corner radius
// HEX); the camera (camera.ts) scales and pans it, so hexes are finger-sized
// (≥ 56 px across) and the 10 × 14 map pans instead of squeezing into the
// width. Layers: terrain textures (the desktop's, scaled down) with height
// shading and contour edges where the level drops, terrain marks (trenches
// and bunkers, houses, trees, wadis), known minefields, smoke; the enemy and
// entry edges; fog — a hatch on hexes out of the player's sight (T-LOS-01);
// highlights of moves and targets, the pending path; key points as big flags
// in the owner's colour; ghosts of enemy units last seen (T-LOS-02); the
// figures (tokens.ts). Labels (key points, edges) are returned separately and
// drawn in screen space, so they stay readable at any zoom.

import { Container, FillPattern, Graphics, Matrix, Text, Texture, type Texture as Tex } from "pixi.js";

import { axialToOffset, hexCenter, hexCorners, offsetToAxial, pixelToAxial, sharedSide, SQRT3, type Point } from "../hex";
import type { Pending } from "./gestures";
import { drawToken, type TacToken } from "./tokens";
import type { BattleView, CellView, MoveView, Role, TacSprites, TargetView } from "./types";

/** World corner radius of a hex; the camera's default zoom 1 makes it 64 px across. */
export const HEX = 32;

/** Bands above and below the map for the enemy and entry edges. */
const MARGIN_X = HEX * 0.6;
const BAND = HEX * 1.5;

export interface Layout {
  size: number;
  /** World offset of hex (0, 0)'s centre. */
  ox: number;
  oy: number;
  /** World size. */
  w: number;
  h: number;
}

export function layout(cols: number, rows: number, size = HEX): Layout {
  const mapW = size * (1.5 * (cols - 1) + 2);
  const mapH = size * SQRT3 * (rows + 0.5);
  const mx = (MARGIN_X / HEX) * size;
  const band = (BAND / HEX) * size;
  return { size, ox: mx + size, oy: band + (size * SQRT3) / 2, w: mapW + 2 * mx, h: mapH + 2 * band };
}

export function cellCenter(l: Layout, col: number, row: number): Point {
  const c = hexCenter(offsetToAxial({ col, row }), l.size);
  return { x: c.x + l.ox, y: c.y + l.oy };
}

/** The cell under a world point, or null off the map. */
export function cellAt(l: Layout, x: number, y: number, cols: number, rows: number): { col: number; row: number } | null {
  const o = axialToOffset(pixelToAxial({ x: x - l.ox, y: y - l.oy }, l.size));
  return o.col >= 0 && o.row >= 0 && o.col < cols && o.row < rows ? o : null;
}

/** The entry band below the map (the attacker enters from the bottom edge): world y from–to. */
export function entryBand(l: Layout, rows: number): { y0: number; y1: number } {
  return { y0: cellCenter(l, 0, rows - 1).y + l.size * SQRT3, y1: l.h };
}

/** A figure's box around its hex centre (the model rises above the hex), in hex radii. */
export const FIGURE_BOX = { left: -0.8, right: 0.8, top: -1.3, bottom: 0.95 };

/**
 * The cell a tap means. The hex under the finger if it holds a unit or is
 * actionable (a move or a target); otherwise a figure standing out of its
 * hex there (its head over the hex above), the nearest one.
 */
export function pickCell(
  l: Layout,
  x: number,
  y: number,
  cols: number,
  rows: number,
  units: { col: number; row: number }[],
  actionable: (col: number, row: number) => boolean,
): { col: number; row: number } | null {
  const cell = cellAt(l, x, y, cols, rows);
  if (cell && (units.some((u) => u.col === cell.col && u.row === cell.row) || actionable(cell.col, cell.row))) return cell;
  let best: { col: number; row: number } | null = null;
  let bestD = Infinity;
  for (const u of units) {
    const c = cellCenter(l, u.col, u.row);
    const dx = (x - c.x) / l.size;
    const dy = (y - c.y) / l.size;
    if (dx < FIGURE_BOX.left || dx > FIGURE_BOX.right || dy < FIGURE_BOX.top || dy > FIGURE_BOX.bottom) continue;
    const d = dx * dx + dy * dy;
    if (d < bestD) {
      bestD = d;
      best = { col: u.col, row: u.row };
    }
  }
  return best ?? cell;
}

const parse = (hex: string) => parseInt(hex.slice(1), 16);
const flat = (ps: Point[]) => ps.flatMap((p) => [p.x, p.y]);

export interface Marks {
  selected: number | null;
  moves: MoveView[];
  targets: TargetView[];
  pending: Pending | null;
}

/** A label drawn in screen space at a world point. */
export interface Label {
  x: number;
  y: number;
  text: string;
  kind: "key" | "edge";
  color: number;
}

export interface BoardInput {
  v: BattleView;
  l: Layout;
  sprites: TacSprites;
  player: Role;
  /** Terrain id → texture (null — the flat fallback colour). */
  terrain: Map<string, Tex | null>;
  /** Unit id → miniature and its anchor. */
  figures: Map<number, { tex: Texture | null; anchor: [number, number] }>;
  /** Kind → miniature of an enemy unit (for ghosts). */
  kindFigure: (kind: string) => { tex: Texture | null; anchor: [number, number] };
  /** Mean elevation of each hex [row][col] (map.json), for the relief shading. */
  elevation: number[][] | null;
  marks: Marks;
  names: Map<string, string>;
  edges: { enemy: string; entry: string };
  hatch: Texture;
}

const TILE_HEXES = 3;

function terrainMarks(g: Graphics, c: CellView, p: Point, s: number) {
  if (c.terrain === "fortified") {
    // A zigzag trench ring and two bunkers.
    const pts: number[] = [];
    for (let i = 0; i <= 18; i += 1) {
      const a = (i / 18) * Math.PI * 2;
      const r = s * (i % 2 ? 0.5 : 0.62);
      pts.push(p.x + Math.cos(a) * r, p.y + Math.sin(a) * r * 0.92);
    }
    g.moveTo(pts[0]!, pts[1]!);
    for (let i = 2; i < pts.length; i += 2) g.lineTo(pts[i]!, pts[i + 1]!);
    g.stroke({ width: s * 0.11, color: 0x2e2416, alpha: 0.9, join: "round" });
    for (const [dx, dy] of [
      [-0.22, -0.12],
      [0.2, 0.14],
    ] as const) {
      g.rect(p.x + dx * s - s * 0.11, p.y + dy * s - s * 0.09, s * 0.22, s * 0.18).fill(0x3a3227).stroke({ width: s * 0.04, color: 0xd9ccb0 });
    }
  }
  if (c.terrain === "village") {
    for (const [dx, dy, w] of [
      [-0.38, -0.3, 0.26],
      [0.08, -0.42, 0.22],
      [0.32, -0.05, 0.28],
      [-0.2, 0.2, 0.3],
      [0.15, 0.36, 0.22],
    ] as const) {
      const x = p.x + dx * s;
      const y = p.y + dy * s;
      g.rect(x, y, w * s, w * s * 0.8).fill(0xe2d6bc).stroke({ width: s * 0.03, color: 0x4a3c2a });
      g.rect(x, y, w * s * 0.5, w * s * 0.8).fill({ color: 0x8c5a3a, alpha: 0.75 });
    }
  }
  if (c.terrain === "orchard") {
    for (let i = 0; i < 3; i += 1)
      for (let j = 0; j < 3; j += 1) {
        const x = p.x + (i - 1) * s * 0.36 + (j % 2) * s * 0.12;
        const y = p.y + (j - 1) * s * 0.34;
        g.circle(x + s * 0.03, y + s * 0.04, s * 0.13).fill({ color: 0x1a1a10, alpha: 0.35 });
        g.circle(x, y, s * 0.13).fill(0x4f6a2c).stroke({ width: s * 0.03, color: 0x2c3a18 });
      }
  }
  if (c.terrain === "wadi") {
    const pts = [-0.85, -0.45, 0, 0.45, 0.85].map((k, i) => ({ x: p.x + k * s, y: p.y + (i % 2 ? 0.18 : -0.12) * s }));
    for (const [w, color, alpha] of [
      [0.34, 0x6f8592, 0.45],
      [0.12, 0x9fb6c2, 0.95],
    ] as const) {
      g.moveTo(pts[0]!.x, pts[0]!.y);
      for (const q of pts.slice(1)) g.lineTo(q.x, q.y);
      g.stroke({ width: s * w, color, alpha, join: "round", cap: "round" });
    }
  }
  if (c.terrain === "dunes") {
    for (const dy of [-0.3, 0.05, 0.38]) {
      g.moveTo(p.x - s * 0.5, p.y + dy * s)
        .quadraticCurveTo(p.x, p.y + (dy - 0.25) * s, p.x + s * 0.5, p.y + dy * s)
        .stroke({ width: s * 0.06, color: 0x8a744a, alpha: 0.8 });
    }
  }
  if (c.mine) {
    g.poly(flat(hexCorners(p, s * 0.78))).fill({ color: 0xc0392b, alpha: 0.18 }).stroke({ width: s * 0.08, color: 0xd23a2a, alpha: 0.95 });
    for (const [dx, dy] of [
      [-0.3, -0.2],
      [0.28, -0.25],
      [0, 0.25],
    ] as const) {
      const x = p.x + dx * s;
      const y = p.y + dy * s;
      for (let k = 0; k < 4; k += 1) {
        const a = (k / 4) * Math.PI + Math.PI / 4;
        g.moveTo(x - Math.cos(a) * s * 0.17, y - Math.sin(a) * s * 0.17)
          .lineTo(x + Math.cos(a) * s * 0.17, y + Math.sin(a) * s * 0.17)
          .stroke({ width: s * 0.04, color: 0x1c1a17 });
      }
      g.circle(x, y, s * 0.1).fill(0x2a2620).stroke({ width: s * 0.04, color: 0xd23a2a });
    }
  }
}

export function drawBoard(inp: BoardInput): { world: Container; labels: Label[] } {
  const { v, l, sprites, marks } = inp;
  const s = l.size;
  const world = new Container();
  const labels: Label[] = [];
  const ringOf = (role: Role | null) => (role ? parse(sprites.sides[role].ring) : 0x9a9488);
  const byCell = new Map(v.cells.map((c) => [`${c.col},${c.row}`, c]));
  const cellOf = (col: number, row: number) => byCell.get(`${col},${row}`);

  // Edge bands: the enemy's side at the top, the attacker's entry at the bottom.
  const bands = new Graphics();
  const top = cellCenter(l, 0, 0).y - (s * SQRT3) / 2;
  const bottom = entryBand(l, v.rows).y0;
  const enemyRole: Role = inp.player === "attacker" ? "defender" : "attacker";
  bands.rect(0, 0, l.w, top).fill({ color: ringOf(enemyRole), alpha: 0.28 });
  bands.rect(0, bottom, l.w, l.h - bottom).fill({ color: ringOf(inp.player), alpha: 0.24 });
  for (let i = 0; i < 5; i += 1) {
    const x = l.w * (0.1 + 0.2 * i);
    const y = bottom + (l.h - bottom) * 0.55;
    bands.poly([x - s * 0.3, y + s * 0.12, x, y - s * 0.2, x + s * 0.3, y + s * 0.12]).stroke({ width: s * 0.1, color: ringOf(inp.player), alpha: 0.9, join: "round" });
  }
  world.addChild(bands);
  labels.push({ x: l.w / 2, y: top / 2, text: inp.edges.enemy, kind: "edge", color: ringOf(enemyRole) });
  labels.push({ x: l.w / 2, y: bottom + (l.h - bottom) * 0.3, text: inp.edges.entry, kind: "edge", color: ringOf(inp.player) });

  // Terrain: textured hexes.
  const ground = new Graphics();
  const fills = new Map<string, FillPattern | number>();
  const fillOf = (terrain: string) => {
    let f = fills.get(terrain);
    if (f === undefined) {
      const tex = inp.terrain.get(terrain) ?? null;
      if (tex) {
        const pattern = new FillPattern({ texture: tex, repetition: "repeat" });
        const k = (TILE_HEXES * 2 * s) / tex.width;
        pattern.setTransform(new Matrix().scale(k, k));
        f = pattern;
      } else f = parse(sprites.terrain[terrain] ?? "#b9a77c");
      fills.set(terrain, f);
    }
    return f;
  };
  for (const c of v.cells) {
    const p = cellCenter(l, c.col, c.row);
    const f = fillOf(c.terrain);
    ground.poly(flat(hexCorners(p, s * 1.005)));
    if (typeof f === "number") ground.fill(f);
    else ground.fill(f);
  }
  world.addChild(ground);

  // Relief: lighter high ground, darker low; a light from the upper left by elevation; contour edges where the level drops.
  const relief = new Graphics();
  const elev = inp.elevation;
  for (const c of v.cells) {
    const p = cellCenter(l, c.col, c.row);
    const corners = flat(hexCorners(p, s));
    const lv = [0.2, 0.07, -0.06, -0.14][Math.min(3, c.level)] ?? 0;
    relief.poly(corners).fill(lv > 0 ? { color: 0x1a140c, alpha: lv } : { color: 0xfff6e0, alpha: -lv });
    if (elev) {
      const e = elev[c.row]?.[c.col];
      const n = [elev[c.row - 1]?.[c.col], elev[c.row]?.[c.col - 1]].filter((x): x is number => x !== undefined);
      if (e !== undefined && n.length) {
        const d = e - n.reduce((a, b) => a + b, 0) / n.length;
        const a = Math.min(0.16, (Math.abs(d) / 60) * 0.16);
        relief.poly(corners).fill(d < 0 ? { color: 0xfff3d6, alpha: a } : { color: 0x120c06, alpha: a });
      }
    }
  }
  for (const c of v.cells) {
    const a = offsetToAxial({ col: c.col, row: c.row });
    for (const [dq, dr] of [
      [1, 0],
      [1, -1],
      [0, -1],
      [-1, 0],
      [-1, 1],
      [0, 1],
    ] as const) {
      const b = { q: a.q + dq, r: a.r + dr };
      const o = axialToOffset(b);
      const n = cellOf(o.col, o.row);
      if (!n || n.level >= c.level) continue;
      const [p0, p1] = sharedSide(a, b, s);
      const q0 = { x: p0.x + l.ox, y: p0.y + l.oy };
      const q1 = { x: p1.x + l.ox, y: p1.y + l.oy };
      const drop = c.level - n.level;
      relief.moveTo(q0.x, q0.y).lineTo(q1.x, q1.y).stroke({ width: s * (0.07 + 0.04 * drop), color: 0x4a3720, alpha: 0.9, cap: "round" });
      // Hachures pointing downhill.
      const cb = cellCenter(l, o.col, o.row);
      const mid = { x: (q0.x + q1.x) / 2, y: (q0.y + q1.y) / 2 };
      const dx = (cb.x - mid.x) / (s * 0.866);
      const dy = (cb.y - mid.y) / (s * 0.866);
      for (const k of [0.25, 0.5, 0.75]) {
        const x = q0.x + (q1.x - q0.x) * k;
        const y = q0.y + (q1.y - q0.y) * k;
        relief.moveTo(x, y).lineTo(x + dx * s * 0.2, y + dy * s * 0.2).stroke({ width: s * 0.05, color: 0x4a3720, alpha: 0.75 });
      }
    }
  }
  world.addChild(relief);

  const marksG = new Graphics();
  for (const c of v.cells) terrainMarks(marksG, c, cellCenter(l, c.col, c.row), s);
  // Hex grid, faint.
  for (const c of v.cells) marksG.poly(flat(hexCorners(cellCenter(l, c.col, c.row), s))).stroke({ width: s * 0.03, color: 0x2a2116, alpha: 0.35 });
  world.addChild(marksG);

  // Fog: a hatch on hexes out of sight (the enemy may be there).
  const fog = new Graphics();
  const hatch = new FillPattern({ texture: inp.hatch, repetition: "repeat" });
  for (const c of v.cells.filter((x) => !x.seen)) {
    const corners = flat(hexCorners(cellCenter(l, c.col, c.row), s));
    fog.poly(corners).fill({ color: 0x14100a, alpha: 0.1 });
    fog.poly(corners).fill(hatch);
  }
  world.addChild(fog);

  // Smoke.
  const smoke = new Graphics();
  for (const c of v.cells.filter((x) => x.smoke)) {
    const p = cellCenter(l, c.col, c.row);
    for (const [dx, dy, r] of [
      [-0.3, -0.1, 0.45],
      [0.25, -0.2, 0.42],
      [0, 0.25, 0.5],
      [0.35, 0.25, 0.32],
    ] as const)
      smoke.circle(p.x + dx * s, p.y + dy * s, r * s).fill({ color: 0xeeeeee, alpha: 0.5 });
  }
  world.addChild(smoke);

  // Highlights: reachable hexes, targets, the pending step.
  const hi = new Graphics();
  for (const m of marks.moves) {
    const corners = flat(hexCorners(cellCenter(l, m.col, m.row), s * 0.9));
    hi.poly(corners).fill({ color: 0xffe27a, alpha: 0.2 }).stroke({ width: s * 0.06, color: 0xffe27a, alpha: 0.85 });
  }
  for (const tg of marks.targets) {
    const u = v.units.find((x) => x.id === tg.id);
    if (!u) continue;
    hi.poly(flat(hexCorners(cellCenter(l, u.col, u.row), s * 0.92))).fill({ color: TARGET_FILL, alpha: 0.18 }).stroke({ width: s * 0.1, color: TARGET_FILL });
  }
  const sel = v.units.find((u) => u.id === marks.selected);
  if (sel) hi.poly(flat(hexCorners(cellCenter(l, sel.col, sel.row), s * 0.95))).stroke({ width: s * 0.1, color: 0xffd76a });
  const pend = marks.pending;
  if (pend?.kind === "move") {
    const pts = pend.path.map(([c, r]) => cellCenter(l, c, r));
    if (sel) pts.unshift(cellCenter(l, sel.col, sel.row));
    if (pts.length > 1) {
      hi.moveTo(pts[0]!.x, pts[0]!.y);
      for (const q of pts.slice(1)) hi.lineTo(q.x, q.y);
      hi.stroke({ width: s * 0.3, color: 0x1c1a17, alpha: 0.5, cap: "round", join: "round" });
      hi.moveTo(pts[0]!.x, pts[0]!.y);
      for (const q of pts.slice(1)) hi.lineTo(q.x, q.y);
      hi.stroke({ width: s * 0.16, color: 0xffd76a, cap: "round", join: "round" });
      for (const q of pts.slice(1, -1)) hi.circle(q.x, q.y, s * 0.13).fill(0xffd76a);
    }
    const end = cellCenter(l, pend.col, pend.row);
    hi.poly(flat(hexCorners(end, s * 0.92))).stroke({ width: s * 0.14, color: 0xffd76a });
    hi.circle(end.x, end.y - s * 0.55, s * 0.3).fill(0x1c1a17).stroke({ width: s * 0.06, color: 0xffd76a });
  }
  if (pend?.kind === "fire" && sel) {
    const u = v.units.find((x) => x.id === pend.target);
    if (u) {
      const a = cellCenter(l, sel.col, sel.row);
      const b = cellCenter(l, u.col, u.row);
      const n = 10;
      for (let i = 0; i < n; i += 2) {
        hi.moveTo(a.x + ((b.x - a.x) * i) / n, a.y + ((b.y - a.y) * i) / n)
          .lineTo(a.x + ((b.x - a.x) * (i + 1)) / n, a.y + ((b.y - a.y) * (i + 1)) / n)
          .stroke({ width: s * 0.1, color: TARGET_FILL, cap: "round" });
      }
    }
  }
  if (pend?.kind === "support") {
    const p = cellCenter(l, pend.col, pend.row);
    hi.circle(p.x, p.y, s * 1.75).fill({ color: TARGET_FILL, alpha: 0.12 }).stroke({ width: s * 0.1, color: TARGET_FILL, alpha: 0.95 });
    hi.moveTo(p.x - s * 0.5, p.y).lineTo(p.x + s * 0.5, p.y).moveTo(p.x, p.y - s * 0.5).lineTo(p.x, p.y + s * 0.5).stroke({ width: s * 0.08, color: TARGET_FILL });
  }
  world.addChild(hi);
  if (pend?.kind === "move") {
    const end = cellCenter(l, pend.col, pend.row);
    const n = new Text({ text: String(pend.path.length), style: { fontFamily: "PT Sans, sans-serif", fontWeight: "700", fontSize: s * 0.4, fill: 0xffd76a } });
    n.anchor.set(0.5);
    n.position.set(end.x, end.y - s * 0.55);
    world.addChild(n);
  }

  // Key points: the hex outlined and a big flag in the owner's colour; the name as a screen label.
  const kp = new Graphics();
  for (const c of v.cells.filter((x) => x.key_point)) {
    const p = cellCenter(l, c.col, c.row);
    const color = ringOf(c.control);
    // A goal not yet the player's: a gold halo (the objective bar counts them, 2026-12-06).
    if (c.control !== inp.player) kp.poly(flat(hexCorners(p, s * 1.04))).stroke({ width: s * 0.2, color: 0xffd76a, alpha: 0.55 });
    kp.poly(flat(hexCorners(p, s * 0.96))).stroke({ width: s * 0.12, color, alpha: 0.95 });
    const x = p.x + s * 0.42;
    const y0 = p.y - s * 0.05;
    const y1 = p.y - s * 1.25;
    kp.ellipse(x, y0, s * 0.14, s * 0.07).fill(0x1c1a17);
    kp.rect(x - s * 0.04, y1, s * 0.08, y0 - y1).fill(0x1c1a17);
    kp.poly([x + s * 0.04, y1, x + s * 0.8, y1 + s * 0.24, x + s * 0.04, y1 + s * 0.48]).fill(color).stroke({ width: s * 0.06, color: 0xffffff });
    const name = inp.names.get(`${c.col},${c.row}`);
    if (name) labels.push({ x: p.x, y: y1 - s * 0.12, text: name, kind: "key", color });
  }
  world.addChild(kp);

  // Ghosts of enemy units last seen, then the figures in painter's order.
  const tokens: TacToken[] = [];
  for (const gh of v.ghosts) {
    const p = cellCenter(l, gh.col, gh.row);
    const f = inp.kindFigure(gh.kind);
    const role: Role = inp.player === "attacker" ? "defender" : "attacker";
    tokens.push({ x: p.x, y: p.y, ring: ringOf(role), tex: f.tex, anchor: f.anchor, facing: role === "attacker" ? "right" : "left", steps: gh.steps, maxSteps: gh.steps, damage: 0, state: null, suppressed: false, overwatch: false, selected: false, target: false, ghost: true });
  }
  for (const u of v.units.filter((x) => x.on_map)) {
    const p = cellCenter(l, u.col, u.row);
    const f = inp.figures.get(u.id) ?? { tex: null, anchor: [0.5, 0.88] as [number, number] };
    const own = u.role === inp.player;
    tokens.push({
      x: p.x,
      y: p.y,
      ring: ringOf(u.role),
      tex: f.tex,
      anchor: f.anchor,
      facing: u.role === "attacker" ? "right" : "left",
      steps: u.steps,
      maxSteps: u.max_steps,
      damage: u.damage,
      state: own && v.active === inp.player ? (u.activated ? "spent" : "ready") : null,
      suppressed: u.suppressed,
      overwatch: u.overwatch,
      selected: u.id === marks.selected,
      target: marks.targets.some((t) => t.id === u.id),
    });
  }
  tokens.sort((a, b) => a.y - b.y || a.x - b.x);
  const figures = new Container();
  for (const tk of tokens) figures.addChild(drawToken(tk, s));
  world.addChild(figures);
  return { world, labels };
}

const TARGET_FILL = 0xff4a3a;

/** The fog's hatch: thin diagonal strokes on a transparent tile. */
export function hatchTexture(): Texture {
  const c = document.createElement("canvas");
  c.width = 16;
  c.height = 16;
  const g = c.getContext("2d");
  if (g) {
    g.strokeStyle = "rgba(24, 18, 10, 0.3)";
    g.lineWidth = 2;
    for (const o of [-16, 0, 16]) {
      g.beginPath();
      g.moveTo(o, 16);
      g.lineTo(o + 16, 0);
      g.stroke();
    }
  }
  return Texture.from(c);
}

/** Screen labels: created once per board, placed on every camera move. */
export function makeLabels(labels: Label[]): { layer: Container; place: (toScreen: (p: Point) => Point) => void } {
  const layer = new Container();
  const items = labels.map((lb) => {
    const t = new Text({
      text: lb.text,
      style: {
        fontFamily: "PT Sans, sans-serif",
        fontWeight: "700",
        fontSize: lb.kind === "key" ? 15 : 13,
        fill: lb.kind === "key" ? 0xffffff : 0xf1e6cc,
        stroke: { color: 0x14110c, width: 4, join: "round" },
        letterSpacing: lb.kind === "edge" ? 0.5 : 0,
      },
    });
    t.anchor.set(0.5, lb.kind === "key" ? 1 : 0.5);
    const holder = new Container();
    if (lb.kind === "key") {
      // A colour chip of the owner before the name.
      const chip = new Graphics().roundRect(-t.width / 2 - 16, -t.height + 3, 11, 11, 2).fill(lb.color).stroke({ width: 1.5, color: 0x14110c });
      holder.addChild(chip);
    }
    holder.addChild(t);
    layer.addChild(holder);
    return { lb, holder };
  });
  return {
    layer,
    place: (toScreen) => {
      for (const { lb, holder } of items) {
        const p = toScreen({ x: lb.x, y: lb.y });
        holder.position.set(Math.round(p.x), Math.round(p.y));
      }
    },
  };
}
