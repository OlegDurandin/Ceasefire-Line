// Figures of the tactical map (T-UI-01, readability redesign 2026-11-30):
// the desktop's painted miniatures, bigger than the hex, on a base ringed in
// the side's bright colour; a strength bar of pips under the base (one pip a
// step, a half-orange pip — carried damage, dark pips — lost steps); state
// badges instead of tiny text: green «ready», grey tick «acted», orange «!»
// suppressed, blue eye overwatch; selected — a yellow halo, target — a red
// ring with sight ticks. Ghosts (T-LOS-02) — a faded figure on a dashed ring
// with «?». Sizes are in hex radii `s` (world units).

import { Container, Graphics, Sprite, Text, type Texture } from "pixi.js";

export interface TacToken {
  x: number;
  y: number;
  ring: number;
  tex: Texture | null;
  anchor: [number, number];
  facing: "left" | "right";
  steps: number;
  maxSteps: number;
  damage: number;
  /** Own units in the player's activation: can act (`ready`) or acted (`spent`); null — no mark. */
  state: "ready" | "spent" | null;
  suppressed: boolean;
  overwatch: boolean;
  selected: boolean;
  target: boolean;
  /** Last seen here, out of sight now. */
  ghost?: boolean;
}

const DARK = 0x15130f;
const PIP = 0xf4ecda;
const PIP_DAMAGE = 0xe8892a;
const PIP_LOST = 0x3b342b;
const SELECTED = 0xffd76a;
const TARGET = 0xff4a3a;
const READY = 0x5fd04a;
const SPENT = 0x8c857a;
const SUPPRESSED = 0xe8572a;
const OVERWATCH = 0x2f7fd8;

/** Strength bar geometry: width of the bar for `n` pips (the pick box and tests use it). */
export function barWidth(n: number, s: number): number {
  const pw = s * 0.34;
  const gap = s * 0.07;
  return n * pw + Math.max(0, n - 1) * gap + s * 0.16;
}

/** Pip states of the strength bar: full, half (damage carried), lost. */
export function pips(steps: number, maxSteps: number, damage: number): ("full" | "half" | "lost")[] {
  const n = Math.max(maxSteps, steps);
  return Array.from({ length: n }, (_, i) => (i >= steps ? "lost" : i === steps - 1 && damage > 0 ? "half" : "full"));
}

function badge(g: Graphics, x: number, y: number, r: number, color: number) {
  g.circle(x, y, r + r * 0.18).fill(DARK);
  g.circle(x, y, r).fill(color);
}

export function drawToken(u: TacToken, s: number): Container {
  const c = new Container();
  c.position.set(u.x, u.y);
  const base = new Graphics();
  const by = s * 0.28;
  // Shadow, halo, base and the side ring.
  base.ellipse(s * 0.08, by + s * 0.08, s * 0.86, s * 0.4).fill({ color: 0x000000, alpha: 0.3 });
  if (u.selected) {
    base.ellipse(0, by, s * 1.02, s * 0.52).stroke({ width: s * 0.3, color: SELECTED, alpha: 0.35 });
    base.ellipse(0, by, s * 1.02, s * 0.52).stroke({ width: s * 0.1, color: SELECTED });
  }
  if (u.target) {
    base.ellipse(0, by, s * 1.0, s * 0.5).stroke({ width: s * 0.1, color: TARGET });
    for (const dx of [-1, 1]) base.moveTo(dx * s * 0.86, by).lineTo(dx * s * 1.18, by).stroke({ width: s * 0.09, color: TARGET });
    base.moveTo(0, by + s * 0.42).lineTo(0, by + s * 0.62).stroke({ width: s * 0.09, color: TARGET });
  }
  base.ellipse(0, by, s * 0.78, s * 0.38).fill({ color: 0x2a2620, alpha: u.ghost ? 0.25 : 0.55 });
  if (u.ghost) {
    const n = 14;
    for (let i = 0; i < n; i += 1) {
      const a0 = (i / n) * Math.PI * 2;
      const a1 = a0 + (Math.PI * 2) / n / 2;
      base.moveTo(Math.cos(a0) * s * 0.78, by + Math.sin(a0) * s * 0.38);
      for (let k = 1; k <= 4; k += 1) {
        const a = a0 + ((a1 - a0) * k) / 4;
        base.lineTo(Math.cos(a) * s * 0.78, by + Math.sin(a) * s * 0.38);
      }
      base.stroke({ width: s * 0.09, color: u.ring, alpha: 0.85 });
    }
  } else {
    base.ellipse(0, by, s * 0.78, s * 0.38).stroke({ width: s * 0.13, color: u.ring });
  }
  c.addChild(base);
  // The model: bigger than the hex, standing on the base.
  if (u.tex) {
    const m = new Sprite(u.tex);
    m.anchor.set(u.anchor[0], u.anchor[1]);
    m.width = s * 1.85;
    m.height = s * 1.85;
    if (u.facing === "right") m.scale.x = -Math.abs(m.scale.x);
    m.position.set(0, by + s * 0.05);
    if (u.ghost) {
      m.alpha = 0.42;
      m.tint = 0x9a9a9a;
    } else if (u.state === "spent") {
      m.tint = 0x8f8a82;
    }
    c.addChild(m);
  } else {
    c.addChild(new Graphics().roundRect(-s * 0.5, -s * 0.5, s, s * 0.7, s * 0.1).fill({ color: u.ring, alpha: 0.8 }).stroke({ width: 2, color: DARK }));
  }
  // Strength bar.
  const bar = new Graphics();
  const states = pips(u.steps, u.maxSteps, u.damage);
  const pw = s * 0.34;
  const ph = s * 0.22;
  const gap = s * 0.07;
  const w = barWidth(states.length, s);
  const yb = by + s * 0.36;
  bar.roundRect(-w / 2, yb, w, ph + s * 0.16, s * 0.1).fill({ color: DARK, alpha: 0.92 }).stroke({ width: s * 0.05, color: u.ring });
  states.forEach((st, i) => {
    const x = -w / 2 + s * 0.08 + i * (pw + gap);
    const y = yb + s * 0.08;
    if (st === "lost") bar.rect(x, y, pw, ph).fill(PIP_LOST);
    else if (st === "half") bar.rect(x, y, pw / 2, ph).fill(PIP).rect(x + pw / 2, y, pw / 2, ph).fill(PIP_DAMAGE);
    else bar.rect(x, y, pw, ph).fill(PIP);
  });
  bar.alpha = u.ghost ? 0.55 : 1;
  c.addChild(bar);
  // Badges: the state on the bar's left, conditions at the top right.
  const g = new Graphics();
  const r = s * 0.22;
  const lx = -w / 2 - r * 1.15;
  const ly = yb + (ph + s * 0.16) / 2;
  if (u.state === "ready") {
    badge(g, lx, ly, r, READY);
    g.circle(lx, ly, r * 0.38).fill(0xffffff);
  } else if (u.state === "spent") {
    badge(g, lx, ly, r, SPENT);
    g.moveTo(lx - r * 0.5, ly).lineTo(lx - r * 0.1, ly + r * 0.45).lineTo(lx + r * 0.55, ly - r * 0.45).stroke({ width: r * 0.32, color: 0xffffff, cap: "round", join: "round" });
  }
  let bx = s * 0.66;
  const byy = -s * 0.98;
  if (u.suppressed) {
    // A burst with «!».
    const pts: number[] = [];
    for (let i = 0; i < 16; i += 1) {
      const a = (i / 16) * Math.PI * 2;
      const rr = i % 2 ? r * 1.0 : r * 1.35;
      pts.push(bx + Math.cos(a) * rr, byy + Math.sin(a) * rr);
    }
    g.poly(pts).fill(SUPPRESSED).stroke({ width: s * 0.05, color: DARK });
    g.roundRect(bx - r * 0.14, byy - r * 0.62, r * 0.28, r * 0.78, r * 0.1).fill(0xffffff);
    g.circle(bx, byy + r * 0.48, r * 0.16).fill(0xffffff);
    bx += r * 2.6;
  }
  if (u.overwatch) {
    badge(g, bx, byy, r * 1.1, OVERWATCH);
    g.ellipse(bx, byy, r * 0.8, r * 0.48).stroke({ width: r * 0.2, color: 0xffffff });
    g.circle(bx, byy, r * 0.26).fill(0xffffff);
  }
  c.addChild(g);
  if (u.ghost) {
    const q = new Graphics();
    badge(q, s * 0.62, -s * 0.7, r * 1.1, 0x6d665c);
    c.addChild(q);
    const t = new Text({ text: "?", style: { fontFamily: "PT Sans, sans-serif", fontWeight: "700", fontSize: s * 0.36, fill: 0xffffff } });
    t.anchor.set(0.5);
    t.position.set(s * 0.62, -s * 0.7);
    c.addChild(t);
  }
  return c;
}
