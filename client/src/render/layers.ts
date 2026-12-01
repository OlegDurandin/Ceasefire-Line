// Map layers (GDD R-UI-02): supply heat map 0–10, enemy ZOC, HQ subordination
// lines, AA umbrellas, scenario objectives; the border of the movement range.

import { Container, Graphics, Text } from "pixi.js";

import { axialToOffset, hexCenter, hexCorners, offsetToAxial, sharedSide, type Point } from "../hex";
import type { TrailMark } from "../trail";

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

/** R-SUP-02 bands: 0 none, 1–3 low (AP penalty), 4–6 middle, 7–10 good. */
export function supplyColor(v: number): number {
  if (v <= 3) return 0xc4473a;
  if (v <= 6) return 0xd9a23a;
  return 0x5f9e57;
}

export function drawSupply(size: number, cells: [number, number, number][]): Container {
  const layer = new Container();
  const g = new Graphics();
  layer.addChild(g);
  for (const [col, row, v] of cells) {
    g.poly(flat(hexCorners(center(col, row, size), size * 0.97))).fill({ color: supplyColor(v), alpha: 0.32 });
    const t = new Text({ text: String(v), style: { fill: 0xf4efe2, fontSize: size * 0.3, fontWeight: "700", stroke: { color: 0x1c1a17, width: 3 } } });
    t.anchor.set(0.5);
    const c = center(col, row, size);
    t.position.set(c.x, c.y - size * 0.62);
    layer.addChild(t);
  }
  return layer;
}

/** R-MOVE-03: hexes in the enemy's ZOC, as in SC: orange diagonal hatching and a «ZOC» label. */
export function drawZoc(size: number, hexes: [number, number][]): Container {
  const layer = new Container();
  const g = new Graphics();
  layer.addChild(g);
  for (const [col, row] of hexes) {
    const c = center(col, row, size);
    g.poly(flat(hexCorners(c, size * 0.98))).fill({ color: 0xd98a2a, alpha: 0.12 });
    // Stripes clipped to the inscribed circle (no mask: cheap and crisp at any zoom).
    const r = size * 0.85;
    for (let d = -r; d <= r; d += size * 0.22) {
      const half = Math.sqrt(Math.max(0, r * r - d * d));
      const ox = c.x + d / Math.SQRT2;
      const oy = c.y + d / Math.SQRT2;
      g.moveTo(ox - half / Math.SQRT2, oy + half / Math.SQRT2).lineTo(ox + half / Math.SQRT2, oy - half / Math.SQRT2);
    }
    g.stroke({ width: size * 0.07, color: 0xe0902e, alpha: 0.42 });
    const t = new Text({ text: "ZOC", style: { fill: 0xf4e3b0, fontSize: size * 0.3, fontWeight: "700", fontFamily: "'Oswald', 'PT Sans', sans-serif", stroke: { color: 0x3a2a12, width: size * 0.05 } }, resolution: 2 });
    t.alpha = 0.8;
    t.anchor.set(0.5);
    t.position.set(c.x, c.y - size * 0.5);
    layer.addChild(t);
  }
  return layer;
}

/** A named place of the scenario: city (value), supply source, objective. */
export interface MapPlace {
  hex: [number, number];
  name: string | null;
  /** scenario.json `cities[].value`. */
  city: number | null;
  /** scenario.json `sources[].value`. */
  source: number | null;
  objective: { nm: number; vp: number } | null;
}

/** The lines under a place's name, as in SC: objective (red), supply source (orange). */
export function placeLines(p: MapPlace, ru: Record<string, string>): { text: string; kind: "objective" | "source" }[] {
  const out: { text: string; kind: "objective" | "source" }[] = [];
  const fillIn = (k: string, args: Record<string, number>) => Object.entries(args).reduce((s, [a, v]) => s.replace(`{${a}}`, String(v)), ru[k] ?? k);
  if (p.objective) out.push({ text: fillIn(p.objective.nm === 0 ? "ui.map.objective_without_nm" : "ui.map.objective", { nm: p.objective.nm, vp: p.objective.vp }), kind: "objective" });
  if (p.source !== null) out.push({ text: fillIn("ui.map.source", { value: p.source }), kind: "source" });
  return out;
}

/** R-UI-02, as in SC: place names white with a dark outline under the city, the objective and
 * supply-source lines under them, and a small plate with the city's value in the holder's colour. */
export function drawPlaces(size: number, places: MapPlace[], owners: Map<string, number>, colors: number[], ru: Record<string, string>, part: "plates" | "names"): Container {
  const layer = new Container();
  const font = "'PT Sans', Arial, sans-serif";
  for (const p of places) {
    const c = center(p.hex[0], p.hex[1], size);
    const owner = owners.get(`${p.hex[0]},${p.hex[1]}`);
    // Plates go under the tokens; names and lines over them, below the token's strength plate.
    let y = c.y + size * 0.64;
    if (part === "plates" && p.city !== null) {
      const color = owner === undefined ? 0x6b6862 : (colors[owner] ?? 0xb08d57);
      const t = new Text({ text: String(p.city), style: { fill: 0xffffff, fontSize: size * 0.22, fontWeight: "700", fontFamily: font }, resolution: 3 });
      const w = Math.max(size * 0.26, t.width + size * 0.1);
      const h = size * 0.27;
      const plate = new Graphics().roundRect(c.x - w / 2, c.y + size * 0.18, w, h, size * 0.04).fill(darken(color)).stroke({ width: size * 0.025, color: 0x111111, alpha: 0.9 });
      t.anchor.set(0.5);
      t.position.set(c.x, c.y + size * 0.18 + h / 2);
      layer.addChild(plate, t);
    }
    if (part === "plates") continue;
    if (p.name) {
      const t = new Text({
        text: p.name,
        style: { fill: 0xf7f3ea, fontSize: size * 0.34, fontFamily: font, stroke: { color: 0x1a1712, width: size * 0.09, join: "round" }, letterSpacing: size * 0.005 },
        resolution: 3,
      });
      t.anchor.set(0.5, 0);
      t.position.set(c.x, y);
      layer.addChild(t);
      y += t.height * 0.86;
    }
    for (const line of placeLines(p, ru)) {
      const t = new Text({
        text: line.text,
        style: { fill: line.kind === "objective" ? 0xff5a3c : 0xf0a03a, fontSize: size * 0.28, fontFamily: font, stroke: { color: 0x1a1712, width: size * 0.08, join: "round" } },
        resolution: 3,
      });
      t.anchor.set(0.5, 0);
      t.position.set(c.x, y);
      layer.addChild(t);
      y += t.height * 0.86;
    }
  }
  return layer;
}

/** The plate's fill: the side's colour, darkened so that white digits read on it. */
function darken(c: number, k = 0.55): number {
  const m = (s: number) => Math.round(((c >> s) & 0xff) * k);
  return (m(16) << 16) | (m(8) << 8) | m(0);
}

/** R-HQ-01: a line from each attached unit to its HQ, in the side's colour. */
export function drawHqLinks(
  size: number,
  units: { col: number; row: number; side: number; id: number; attached_hq: number | null }[],
  colors: number[],
): Graphics {
  const g = new Graphics();
  const byId = new Map(units.map((u) => [u.id, u]));
  for (const u of units) {
    const hq = u.attached_hq === null ? undefined : byId.get(u.attached_hq);
    if (!hq) continue;
    const a = center(u.col, u.row, size);
    const b = center(hq.col, hq.row, size);
    g.moveTo(a.x, a.y).lineTo(b.x, b.y).stroke({ width: size * 0.09, color: 0x1c1a17, alpha: 0.6, cap: "round" });
    g.moveTo(a.x, a.y).lineTo(b.x, b.y).stroke({ width: size * 0.05, color: colors[u.side] ?? 0xb08d57, cap: "round" });
    g.circle(a.x, a.y, size * 0.07).fill(colors[u.side] ?? 0xb08d57);
  }
  return g;
}

/** R-NM-01: objective badges — a star in the holder's colour and its VP. */
export function drawObjectives(size: number, objectives: { hex: [number, number]; vp: number; owner: number | null }[], colors: number[]): Container {
  const layer = new Container();
  for (const o of objectives) {
    const c = center(o.hex[0], o.hex[1], size);
    const x = c.x - size * 0.62;
    const y = c.y - size * 0.55;
    const color = o.owner === null ? 0x8a8a86 : (colors[o.owner] ?? 0xb08d57);
    layer.addChild(
      new Graphics()
        .circle(x, y, size * 0.3)
        .fill(0x1c1a17)
        .stroke({ width: size * 0.06, color })
        .star(x, y, 5, size * 0.21, size * 0.1)
        .fill(0xe8c25a),
    );
    const t = new Text({ text: `${o.vp}`, style: { fill: 0xf4efe2, fontSize: size * 0.3, fontWeight: "800", stroke: { color: 0x1c1a17, width: 3 } } });
    t.anchor.set(0.5, 0);
    t.position.set(x, y + size * 0.3);
    layer.addChild(t);
  }
  return layer;
}

/** R-UI-02: the border of the movement range (sides towards hexes outside it). */
export function reachBorder(g: Graphics, size: number, reach: { col: number; row: number }[], color: number) {
  const inside = new Set(reach.map((h) => `${h.col},${h.row}`));
  for (const h of reach) {
    const ax = offsetToAxial(h);
    for (const [dq, dr] of DIRS) {
      const n = { q: ax.q + dq, r: ax.r + dr };
      const o = axialToOffset(n);
      if (inside.has(`${o.col},${o.row}`)) continue;
      const [p, q] = sharedSide(ax, n, size);
      g.moveTo(p.x, p.y).lineTo(q.x, q.y);
    }
  }
  g.stroke({ width: size * 0.06, color, cap: "round" });
}

/** R-AIR-03: SAM umbrellas — a circle of each SAM unit's radius (after technology). */
export function drawUmbrellas(
  size: number,
  units: { col: number; row: number; side: number; sam_radius_hexes: number | null }[],
  colors: number[],
): Graphics {
  const g = new Graphics();
  // Neighbouring hex centres are √3·size apart.
  const perHex = Math.sqrt(3) * size;
  for (const u of units) {
    if (!u.sam_radius_hexes) continue;
    const c = center(u.col, u.row, size);
    const color = colors[u.side] ?? 0xb08d57;
    g.circle(c.x, c.y, u.sam_radius_hexes * perHex).fill({ color, alpha: 0.1 }).stroke({ width: size * 0.06, color, alpha: 0.9 });
  }
  return g;
}

/** R-UI-05 «следы хода»: moves (lines with a dot at the end), attacks (red
 * arrows) and retreats (dashed) of the last phase, in the side's colour. */
export function drawTrail(size: number, marks: TrailMark[], colors: number[]): Graphics {
  const g = new Graphics();
  const pt = ([c, r]: [number, number]) => center(c, r, size);
  for (const m of marks) {
    const color = colors[m.side] ?? 0xb08d57;
    if (m.kind === "attack") {
      const a = pt(m.from);
      const b = pt(m.to);
      const k = 0.62; // stop short of the target's centre
      const tip = { x: a.x + (b.x - a.x) * k, y: a.y + (b.y - a.y) * k };
      g.moveTo(a.x, a.y).lineTo(tip.x, tip.y).stroke({ width: size * 0.1, color: 0x1c1a17, alpha: 0.6, cap: "round" });
      g.moveTo(a.x, a.y).lineTo(tip.x, tip.y).stroke({ width: size * 0.06, color: 0xc4401e, cap: "round" });
      const ang = Math.atan2(b.y - a.y, b.x - a.x);
      const h = size * 0.22;
      g.poly([
        tip.x + Math.cos(ang) * h, tip.y + Math.sin(ang) * h,
        tip.x + Math.cos(ang + 2.4) * h, tip.y + Math.sin(ang + 2.4) * h,
        tip.x + Math.cos(ang - 2.4) * h, tip.y + Math.sin(ang - 2.4) * h,
      ]).fill(0xc4401e);
      continue;
    }
    const pts = m.path.map(pt);
    if (pts.length < 2) continue;
    const dashed = m.kind === "retreat";
    for (let i = 1; i < pts.length; i++) {
      const a = pts[i - 1]!;
      const b = pts[i]!;
      if (dashed) {
        for (let t = 0; t < 1; t += 0.25) {
          const u = Math.min(1, t + 0.14);
          g.moveTo(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t).lineTo(a.x + (b.x - a.x) * u, a.y + (b.y - a.y) * u);
        }
        g.stroke({ width: size * 0.06, color, alpha: 0.9, cap: "round" });
      } else {
        g.moveTo(a.x, a.y).lineTo(b.x, b.y).stroke({ width: size * 0.09, color: 0x1c1a17, alpha: 0.5, cap: "round" });
        g.moveTo(a.x, a.y).lineTo(b.x, b.y).stroke({ width: size * 0.05, color, alpha: 0.95, cap: "round" });
      }
    }
    const end = pts[pts.length - 1]!;
    g.circle(end.x, end.y, size * 0.09).fill(color);
  }
  return g;
}

/** R-AI-01 «Намерения ИИ»: the AI's last plan. */
export interface AiPlanView {
  pockets: { hexes: [number, number][]; value: number; cut: number[] }[];
  envelop: [number, [number, number]][];
  hold: number[];
  pin: [number, [number, number]][];
  /** Step 7 item 5: reserves to own chokepoints; units leaving a closing pocket. */
  guard?: [number, [number, number]][];
  withdraw?: [number, [number, number]][];
}

/** Chokepoints (yellow rings with V), arrows from the units sent there,
 * holders (yellow dot), pinning units (thin lines), cut-off units (red rings),
 * reserves to own chokepoints (blue arrows) and withdrawals (red arrows). */
export function drawIntent(size: number, plan: AiPlanView, units: { id: number; col: number; row: number }[]): Container {
  const layer = new Container();
  const g = new Graphics();
  layer.addChild(g);
  const at = new Map(units.map((u) => [u.id, center(u.col, u.row, size)] as const));
  for (const p of plan.pockets) {
    for (const id of p.cut) {
      const c = at.get(id);
      if (c) g.circle(c.x, c.y, size * 0.62).stroke({ width: size * 0.06, color: 0xd2402a, alpha: 0.9 });
    }
    for (const [col, row] of p.hexes) {
      const c = center(col, row, size);
      g.circle(c.x, c.y, size * 0.7).stroke({ width: size * 0.1, color: 0x1c1a17, alpha: 0.6 });
      g.circle(c.x, c.y, size * 0.7).stroke({ width: size * 0.06, color: 0xf2c94c });
      const label = new Text({ text: String(Math.round(p.value)), style: { fontFamily: "sans-serif", fontSize: size * 0.32, fill: 0xf2c94c, stroke: { color: 0x1c1a17, width: size * 0.06 } } });
      label.anchor.set(0.5);
      label.position.set(c.x, c.y - size * 0.95);
      layer.addChild(label);
    }
  }
  for (const [id, [col, row]] of plan.envelop) {
    const a = at.get(id);
    if (!a) continue;
    const b = center(col, row, size);
    g.moveTo(a.x, a.y).lineTo(b.x, b.y).stroke({ width: size * 0.09, color: 0x1c1a17, alpha: 0.5, cap: "round" });
    g.moveTo(a.x, a.y).lineTo(b.x, b.y).stroke({ width: size * 0.05, color: 0xf2c94c, cap: "round" });
    g.circle(b.x, b.y, size * 0.12).fill(0xf2c94c);
  }
  for (const [id, [col, row]] of plan.pin) {
    const a = at.get(id);
    if (!a) continue;
    const b = center(col, row, size);
    g.moveTo(a.x, a.y).lineTo(b.x, b.y).stroke({ width: size * 0.03, color: 0xe8d9b0, alpha: 0.7 });
  }
  const arrows = (list: [number, [number, number]][] | undefined, color: number) => {
    for (const [id, [col, row]] of list ?? []) {
      const a = at.get(id);
      if (!a) continue;
      const b = center(col, row, size);
      g.moveTo(a.x, a.y).lineTo(b.x, b.y).stroke({ width: size * 0.09, color: 0x1c1a17, alpha: 0.5, cap: "round" });
      g.moveTo(a.x, a.y).lineTo(b.x, b.y).stroke({ width: size * 0.05, color, cap: "round" });
      g.circle(b.x, b.y, size * 0.12).fill(color);
    }
  };
  arrows(plan.guard, 0x6fb3e0);
  arrows(plan.withdraw, 0xd2402a);
  for (const id of plan.hold) {
    const a = at.get(id);
    if (a) g.circle(a.x, a.y - size * 0.5, size * 0.12).fill(0xf2c94c);
  }
  return layer;
}
