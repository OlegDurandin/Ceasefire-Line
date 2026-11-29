// R-UI-02: map objects of the scenario (`scenario.json` `map_objects`) — a
// picture per hex above the baked tiles and under the units (oil fields).
// A field whose income is cut by an event (R-ECO-01 `objective_income_mod`,
// «Промыслы горят») burns: the same sprite with smoke drawn in code.

import { Container, Graphics, Sprite, type Texture } from "pixi.js";

import { hexCenter, offsetToAxial } from "../hex";

/** `scenario.json` `map_objects[]`, as the core's scenario view passes it. */
export interface MapObjectData {
  hex: [number, number];
  sprite: string;
  state?: string | null;
}

/** The live state's objectives (only what the objects need). */
export interface ObjectiveState {
  hex: [number, number];
  income_mod?: { mult: number; phases_left: number } | null;
}

export interface MapObjectDraw {
  col: number;
  row: number;
  sprite: string;
  burning: boolean;
}

/**
 * What to draw: every object at its hex; burning while the objective there
 * has an income modifier below ×1 in force, else as `state` says (the
 * scenario's starting look).
 */
export function mapObjectDraws(objects: MapObjectData[], objectives: ObjectiveState[]): MapObjectDraw[] {
  const cut = new Set(objectives.filter((o) => o.income_mod && o.income_mod.mult < 1 && o.income_mod.phases_left > 0).map((o) => `${o.hex[0]},${o.hex[1]}`));
  return objects.map((o) => ({
    col: o.hex[0],
    row: o.hex[1],
    sprite: o.sprite,
    burning: cut.has(`${o.hex[0]},${o.hex[1]}`) || o.state === "burning",
  }));
}

/** Object size on the map, in hex radii. */
const OBJECT_SIZE = 1.25;
/** Smoke puffs over a burning object: offset (hex radii), radius, phase. */
const PUFFS: [number, number, number, number][] = [
  [-0.18, -0.1, 0.22, 0],
  [0.12, -0.2, 0.26, 0.33],
  [-0.02, -0.38, 0.3, 0.66],
  [0.2, -0.5, 0.24, 0.15],
  [-0.2, -0.56, 0.28, 0.5],
];
/** One rise of a puff, ms. */
const SMOKE_PERIOD_MS = 3200;

/** Smoke over a burning object; `t` — time in ms (animation; 0 draws a still). */
export function drawSmoke(g: Graphics, size: number, t: number) {
  g.clear();
  // Flame glow at the base.
  g.circle(0, size * 0.05, size * 0.22).fill({ color: 0xe0601e, alpha: 0.35 });
  g.circle(0, size * 0.05, size * 0.12).fill({ color: 0xffb040, alpha: 0.45 });
  for (const [dx, dy, r, phase] of PUFFS) {
    const k = (t / SMOKE_PERIOD_MS + phase) % 1;
    const y = (dy - k * 0.35) * size;
    const x = (dx + Math.sin((k + phase) * Math.PI * 2) * 0.04) * size;
    const rr = r * size * (0.8 + 0.5 * k);
    const fade = 0.75 * (1 - k * 0.7);
    g.circle(x, y, rr).fill({ color: 0x2a2622, alpha: fade });
    g.circle(x - rr * 0.25, y - rr * 0.25, rr * 0.55).fill({ color: 0x4a4440, alpha: fade * 0.6 });
  }
}

/** The objects layer; `smoke` collects the burning objects' smoke for the animation. */
export function drawMapObjects(list: MapObjectDraw[], textures: Map<string, Texture>, size: number, smoke: Graphics[] = []): Container {
  const layer = new Container();
  for (const o of list) {
    const c = hexCenter(offsetToAxial({ col: o.col, row: o.row }), size);
    const t = textures.get(o.sprite);
    if (t) {
      const s = new Sprite(t);
      s.anchor.set(0.5);
      s.position.set(c.x, c.y);
      s.width = size * OBJECT_SIZE;
      s.height = size * OBJECT_SIZE;
      if (o.burning) s.tint = 0x8a7a6a;
      layer.addChild(s);
    }
    if (o.burning) {
      const g = new Graphics();
      g.position.set(c.x, c.y);
      drawSmoke(g, size, 0);
      layer.addChild(g);
      smoke.push(g);
    }
  }
  return layer;
}
