// R-UI-02 (designer, 2026-11-29, as in SC): text labels of seas and regions
// (map.json `labels`). Italic serif, pale; regions in spaced capitals. Drawn
// under the units, letter by letter, and a letter that a unit token (or a
// place name) would cover is faded out, so labels never show between tokens.

import { Container, Text } from "pixi.js";

import { SQRT3, type Point } from "../hex";
import { tokenGeom } from "./token-geom";
import { TOKEN_W } from "./units";

export type LabelSize = "sea" | "region" | "small";

/** map.json `labels[]`. */
export interface MapLabel {
  key: string;
  /** Fractional offset `[col, row]`: whole numbers are hex centres, linear in between. */
  pos: [number, number];
  /** Degrees, clockwise on screen. */
  rotation?: number;
  size: LabelSize;
}

/** Font size (in hex sizes), letter spacing (in font sizes), capitals, fill, opacity. */
export const LABEL_STYLE: Record<LabelSize, { font: number; spacing: number; caps: boolean; fill: number; alpha: number }> = {
  sea: { font: 0.95, spacing: 0.1, caps: false, fill: 0xdde9ee, alpha: 0.85 },
  region: { font: 0.7, spacing: 0.3, caps: true, fill: 0xf4ead2, alpha: 0.8 },
  small: { font: 0.46, spacing: 0.04, caps: false, fill: 0xe6ecee, alpha: 0.85 },
};

/** Opacity of a letter that a token or a place name covers. */
export const COVERED_ALPHA = 0.12;

/**
 * World point of a label position. Integer `[col, row]` is that hex's centre
 * (flat-top, odd-q: odd columns half a row lower); between columns the half-row
 * shift changes linearly, so the mapping is continuous.
 */
export function labelPoint([col, row]: [number, number], size: number): Point {
  const f = ((col % 2) + 2) % 2;
  const shift = f <= 1 ? f : 2 - f;
  return { x: 1.5 * size * col, y: SQRT3 * size * (row + shift / 2) };
}

export interface Box {
  x0: number;
  y0: number;
  x1: number;
  y1: number;
}

/** The screen box a unit token takes around its hex centre (the miniature stands up from the base). */
export function tokenBox(c: Point, size: number): Box {
  const g = tokenGeom(TOKEN_W * size);
  return { x0: c.x - g.w / 2, y0: c.y - g.cy, x1: c.x + g.w / 2, y1: c.y + (g.h - g.cy) };
}

/** The box of a place's name and lines under its hex centre (render/layers drawPlaces). */
export function placeBox(c: Point, size: number): Box {
  return { x0: c.x - size * 1.2, y0: c.y + size * 0.6, x1: c.x + size * 1.2, y1: c.y + size * 1.5 };
}

export interface Glyph {
  ch: string;
  /** Centre of the letter in world px. */
  x: number;
  y: number;
}

/**
 * Letters laid out along a baseline through `at`, rotated by `deg`; `widths`
 * are the letters' advances (px), `spacing` the extra gap between them.
 */
export function layoutGlyphs(chars: string[], widths: number[], spacing: number, at: Point, deg: number): Glyph[] {
  const total = widths.reduce((s, w) => s + w, 0) + spacing * Math.max(0, chars.length - 1);
  const a = (deg * Math.PI) / 180;
  const ux = Math.cos(a);
  const uy = Math.sin(a);
  let d = -total / 2;
  return chars.map((ch, i) => {
    const w = widths[i] ?? 0;
    const mid = d + w / 2;
    d += w + spacing;
    return { ch, x: at.x + ux * mid, y: at.y + uy * mid };
  });
}

/** Is a letter of radius `r` at (x, y) under any of the boxes? */
export function covered(g: Point, r: number, boxes: Box[]): boolean {
  return boxes.some((b) => g.x + r > b.x0 && g.x - r < b.x1 && g.y + r > b.y0 && g.y - r < b.y1);
}

/** R-UI-02: the labels layer; `units` and `places` are hex centres (world px) that labels give way to. */
export function drawLabels(size: number, labels: MapLabel[], ru: Record<string, string>, units: Point[], places: Point[]): Container {
  const layer = new Container();
  const boxes = [...units.map((c) => tokenBox(c, size)), ...places.map((c) => placeBox(c, size))];
  for (const l of labels) {
    const st = LABEL_STYLE[l.size];
    const raw = ru[l.key] ?? l.key;
    const text = st.caps ? raw.toLocaleUpperCase("ru") : raw;
    const fontSize = size * st.font;
    const style = {
      fill: st.fill,
      fontSize,
      fontStyle: "italic" as const,
      fontFamily: "'PT Serif', Georgia, serif",
      stroke: { color: 0x1d1a14, width: fontSize * 0.14, join: "round" as const, alpha: 0.55 },
    };
    const letters = [...text].map((ch) => {
      const t = new Text({ text: ch, style, resolution: 2 });
      t.anchor.set(0.5);
      return t;
    });
    // A space has no glyph box of its own: measure it as a third of the font size.
    const widths = letters.map((t, i) => ([...text][i] === " " ? fontSize * 0.33 : t.width - fontSize * 0.14));
    const glyphs = layoutGlyphs([...text], widths, fontSize * st.spacing, labelPoint(l.pos, size), l.rotation ?? 0);
    glyphs.forEach((g, i) => {
      const t = letters[i]!;
      if (g.ch === " ") {
        t.destroy();
        return;
      }
      t.position.set(g.x, g.y);
      t.rotation = ((l.rotation ?? 0) * Math.PI) / 180;
      t.alpha = covered(g, fontSize * 0.4, boxes) ? COVERED_ALPHA : st.alpha;
      layer.addChild(t);
    });
  }
  return layer;
}
