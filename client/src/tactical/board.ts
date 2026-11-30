// The tactical map on the PixiJS canvas (T-UI-01): 10 × 14 flat-top hexes
// filling the portrait window, terrain fills shaded by height level, key
// points, known mines, smoke, highlights of moves and targets, the pending
// path; units — the desktop's miniatures on bases (render/units.ts), the
// plate showing steps.

import { Container, Graphics, Text, type Texture } from "pixi.js";

import { hexCenter, hexCorners, offsetToAxial, pixelToAxial, axialToOffset, SQRT3 } from "../hex";
import type { FlagStripes } from "../render/token-geom";
import { drawUnits, type Token } from "../render/units";
import type { Pending } from "./gestures";
import type { BattleView, MoveView, TacSprites, TargetView } from "./types";

/** Hex corner radius that fits cols × rows into w × h. */
export function fitSize(cols: number, rows: number, w: number, h: number): number {
  return Math.max(4, Math.min(w / (1.5 * (cols - 1) + 2), h / (SQRT3 * (rows + 0.5))));
}

export interface Layout {
  size: number;
  /** Screen offset of hex (0, 0)'s centre. */
  ox: number;
  oy: number;
}

export function layout(cols: number, rows: number, w: number, h: number): Layout {
  const size = fitSize(cols, rows, w, h);
  const mapW = size * (1.5 * (cols - 1) + 2);
  const mapH = size * SQRT3 * (rows + 0.5);
  return { size, ox: (w - mapW) / 2 + size, oy: (h - mapH) / 2 + (size * SQRT3) / 2 };
}

export function cellCenter(l: Layout, col: number, row: number): { x: number; y: number } {
  const c = hexCenter(offsetToAxial({ col, row }), l.size);
  return { x: c.x + l.ox, y: c.y + l.oy };
}

/** The cell under a screen point, or null off the map. */
export function cellAt(l: Layout, x: number, y: number, cols: number, rows: number): { col: number; row: number } | null {
  const o = axialToOffset(pixelToAxial({ x: x - l.ox, y: y - l.oy }, l.size));
  return o.col >= 0 && o.row >= 0 && o.col < cols && o.row < rows ? o : null;
}

function shade(hex: string, level: number): number {
  const v = parseInt(hex.slice(1), 16);
  const k = 0.82 + 0.09 * level;
  const ch = (s: number) => Math.min(255, Math.round(((v >> s) & 255) * k));
  return (ch(16) << 16) | (ch(8) << 8) | ch(0);
}

export interface Marks {
  selected: number | null;
  moves: MoveView[];
  targets: TargetView[];
  pending: Pending | null;
}

export function drawBoard(
  v: BattleView,
  l: Layout,
  sprites: TacSprites,
  textures: Map<number, Texture | null>,
  anchors: Map<number, [number, number]>,
  flags: (FlagStripes | null)[],
  marks: Marks,
  names: Map<string, string>,
): Container {
  const root = new Container();
  const ground = new Graphics();
  for (const c of v.cells) {
    const p = cellCenter(l, c.col, c.row);
    const corners = hexCorners(p, l.size).flatMap((q) => [q.x, q.y]);
    ground.poly(corners).fill(shade(sprites.terrain[c.terrain] ?? "#b9a77c", c.level)).stroke({ width: 1, color: 0x3a3226, alpha: 0.35 });
    if (c.terrain === "fortified") ground.poly(hexCorners(p, l.size * 0.62).flatMap((q) => [q.x, q.y])).stroke({ width: 2, color: 0x4a3c28, alpha: 0.8 });
    if (c.terrain === "village") for (const [dx, dy] of [[-0.3, -0.2], [0.2, -0.25], [0, 0.2]] as const) ground.rect(p.x + dx * l.size - 3, p.y + dy * l.size - 3, 6, 6).fill(0x6b5d4a);
    if (c.terrain === "orchard") for (const [dx, dy] of [[-0.35, 0], [0, -0.3], [0.35, 0], [0, 0.3]] as const) ground.circle(p.x + dx * l.size, p.y + dy * l.size, l.size * 0.12).fill(0x55683a);
    if (c.terrain === "hill") {
      // A new sub-path at the arc's start: no line from the previous shape.
      const [cx, cy, r, a0] = [p.x, p.y + l.size * 0.25, l.size * 0.45, Math.PI * 1.15];
      ground.moveTo(cx + r * Math.cos(a0), cy + r * Math.sin(a0)).arc(cx, cy, r, a0, Math.PI * 1.85).stroke({ width: 2, color: 0x5d4f33, alpha: 0.7 });
    }
    if (c.terrain === "wadi") ground.moveTo(p.x - l.size * 0.6, p.y + l.size * 0.1).lineTo(p.x + l.size * 0.6, p.y - l.size * 0.1).stroke({ width: 2, color: 0x6a7f8a, alpha: 0.7 });
    if (c.smoke) ground.circle(p.x, p.y, l.size * 0.8).fill({ color: 0xdddddd, alpha: 0.55 });
    if (c.mine) ground.poly(hexCorners(p, l.size * 0.4).flatMap((q) => [q.x, q.y])).fill({ color: 0xc0392b, alpha: 0.55 });
  }
  root.addChild(ground);
  // Highlights: reachable hexes, targets, the pending path.
  const hi = new Graphics();
  for (const m of marks.moves) {
    const p = cellCenter(l, m.col, m.row);
    hi.poly(hexCorners(p, l.size * 0.92).flatMap((q) => [q.x, q.y])).fill({ color: 0xfff2b0, alpha: 0.28 });
  }
  if (marks.pending?.kind === "move") {
    const pts = marks.pending.path.map(([c, r]) => cellCenter(l, c, r));
    const sel = v.units.find((u) => u.id === marks.selected);
    if (sel) pts.unshift(cellCenter(l, sel.col, sel.row));
    if (pts.length > 1) {
      hi.moveTo(pts[0]!.x, pts[0]!.y);
      for (const q of pts.slice(1)) hi.lineTo(q.x, q.y);
      hi.stroke({ width: 4, color: 0xffd76a, alpha: 0.95 });
    }
    const end = cellCenter(l, marks.pending.col, marks.pending.row);
    hi.poly(hexCorners(end, l.size * 0.92).flatMap((q) => [q.x, q.y])).stroke({ width: 3, color: 0xffd76a });
  }
  if (marks.pending?.kind === "support") {
    const p = cellCenter(l, marks.pending.col, marks.pending.row);
    hi.circle(p.x, p.y, l.size * 1.6).stroke({ width: 3, color: 0xe0483c, alpha: 0.9 });
  }
  root.addChild(hi);
  // Key points: a flag pole in the controller's colour, with the place name.
  const kp = new Graphics();
  for (const c of v.cells.filter((x) => x.key_point)) {
    const p = cellCenter(l, c.col, c.row);
    const color = c.control === "attacker" ? parseInt(sprites.sides.attacker.color.slice(1), 16) : parseInt(sprites.sides.defender.color.slice(1), 16);
    const x = p.x + l.size * 0.5;
    const y = p.y - l.size * 0.55;
    kp.rect(x - 1, y, 2, l.size * 0.55).fill(0x1c1a17);
    kp.poly([x + 1, y, x + l.size * 0.42, y + l.size * 0.12, x + 1, y + l.size * 0.24]).fill(color).stroke({ width: 1, color: 0x1c1a17 });
    const name = names.get(`${c.col},${c.row}`);
    if (name) {
      const label = new Text({ text: name, style: { fontFamily: "PT Sans, sans-serif", fontSize: Math.max(9, l.size * 0.42), fill: 0xffffff, stroke: { color: 0x1c1a17, width: 3 } } });
      label.anchor.set(0.5, 1);
      label.position.set(p.x, p.y - l.size * 0.62);
      root.addChild(label);
    }
  }
  root.addChild(kp);
  // Units (the defender's only where the player sees them — the bridge filters).
  const tokens: Token[] = v.units
    .filter((u) => u.on_map)
    .map((u) => ({
      key: u.id,
      side: u.role === "attacker" ? 0 : 1,
      col: u.col,
      row: u.row,
      label: String(u.steps),
      stars: u.exp_stars,
      dim: u.activated && u.role === v.active,
      ready: u.role === "attacker" && v.active === "attacker" && !u.activated ? "fresh" : null,
      style: textures.get(u.id) ? "miniature" : "app6",
      cls: u.kind,
      anchor: anchors.get(u.id) ?? [0.5, 0.88],
      facing: u.role === "attacker" ? "right" : "left",
      selected: u.id === marks.selected,
      target: marks.targets.some((t) => t.id === u.id),
    }));
  const colors = [parseInt(sprites.sides.attacker.color.slice(1), 16), parseInt(sprites.sides.defender.color.slice(1), 16)];
  const units = drawUnits(tokens, textures, l.size, colors, flags);
  units.position.set(l.ox, l.oy);
  root.addChild(units);
  // Suppression and overwatch marks.
  const st = new Graphics();
  for (const u of v.units.filter((x) => x.on_map)) {
    const p = cellCenter(l, u.col, u.row);
    if (u.suppressed) st.circle(p.x - l.size * 0.55, p.y - l.size * 0.45, l.size * 0.16).fill(0xe0483c).stroke({ width: 1, color: 0x1c1a17 });
    if (u.overwatch) st.circle(p.x + l.size * 0.55, p.y - l.size * 0.45, l.size * 0.16).fill(0x3a8ee0).stroke({ width: 1, color: 0x1c1a17 });
  }
  root.addChild(st);
  return root;
}
