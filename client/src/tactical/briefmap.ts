// The briefing's map of objectives (T-UI-01, designer's decision 2026-12-06):
// the whole battlefield in small flat-top hexes — terrain colours, the key
// points numbered with flags in their holder's colour, the enemy's half and
// the player's entry band at the bottom. A pure SVG string, so it is tested
// without a browser and drawn before PixiJS starts.

import { SQRT3 } from "../hex";
import type { CellView, Role } from "./types";

export interface BriefMapInput {
  cols: number;
  rows: number;
  cells: CellView[];
  /** Key points in the order they are listed under the map (1, 2, 3…). */
  points: { col: number; row: number }[];
  /** Fallback terrain fills (sprites.json `terrain`). */
  terrain: Record<string, string>;
  /** Side colours (rings). */
  ring: Record<Role, string>;
  /** Hex corner radius, px. */
  size: number;
}

/** Centre of an offset (odd-q, flat-top) hex in the small map. */
export function briefCenter(col: number, row: number, s: number): { x: number; y: number } {
  return { x: s + 1.5 * s * col, y: (SQRT3 / 2) * s + SQRT3 * s * (row + (col & 1 ? 0.5 : 0)) };
}

export function briefMapSize(cols: number, rows: number, s: number): { w: number; h: number } {
  return { w: s * (1.5 * (cols - 1) + 2), h: SQRT3 * s * (rows + 0.5) };
}

const r1 = (x: number) => Math.round(x * 10) / 10;

export function objectiveMapSvg(m: BriefMapInput): string {
  const s = m.size;
  const { w, h } = briefMapSize(m.cols, m.rows, s);
  const hex = (cx: number, cy: number, k = 1) =>
    [0, 1, 2, 3, 4, 5]
      .map((i) => {
        const a = (Math.PI / 3) * i;
        return `${r1(cx + s * k * Math.cos(a))},${r1(cy + s * k * Math.sin(a))}`;
      })
      .join(" ");
  const out: string[] = [];
  for (const c of m.cells) {
    const p = briefCenter(c.col, c.row, s);
    out.push(`<polygon points="${hex(p.x, p.y, 0.97)}" fill="${m.terrain[c.terrain] ?? "#a99a86"}" stroke="#1c1a17" stroke-opacity="0.25" stroke-width="0.6"/>`);
  }
  // The player's entry band (the bottom two rows) and the enemy's edge.
  const bandTop = briefCenter(0, m.rows - 2, s).y - (SQRT3 / 2) * s;
  out.push(`<rect x="0" y="${r1(bandTop)}" width="${r1(w)}" height="${r1(h - bandTop)}" fill="${m.ring.attacker}" fill-opacity="0.22"/>`);
  out.push(`<path d="M${r1(w / 2)} ${r1(h - 4)} V${r1(bandTop - s * 1.6)} m-${r1(s * 0.7)} ${r1(s * 0.9)} l${r1(s * 0.7)} -${r1(s * 0.9)} l${r1(s * 0.7)} ${r1(s * 0.9)}" stroke="${m.ring.attacker}" stroke-width="${r1(s * 0.28)}" fill="none" stroke-linecap="round" stroke-linejoin="round"/>`);
  out.push(`<rect x="0" y="0" width="${r1(w)}" height="${r1(s * 0.5)}" fill="${m.ring.defender}" fill-opacity="0.6"/>`);
  m.points.forEach((pt, i) => {
    const c = m.cells.find((x) => x.col === pt.col && x.row === pt.row);
    const color = c?.control ? m.ring[c.control] : "#ffd76a";
    const p = briefCenter(pt.col, pt.row, s);
    out.push(`<polygon class="kp" points="${hex(p.x, p.y, 1.05)}" fill="none" stroke="#ffd76a" stroke-width="${r1(s * 0.3)}"/>`);
    out.push(`<polygon points="${hex(p.x, p.y, 0.9)}" fill="none" stroke="${color}" stroke-width="${r1(s * 0.18)}"/>`);
    out.push(`<circle cx="${r1(p.x)}" cy="${r1(p.y)}" r="${r1(s * 0.62)}" fill="#1c1a17"/>`);
    out.push(`<text x="${r1(p.x)}" y="${r1(p.y + s * 0.3)}" text-anchor="middle" font-size="${r1(s * 0.85)}" font-weight="700" fill="#ffd76a" font-family="PT Sans, sans-serif">${i + 1}</text>`);
  });
  return `<svg id="br-map-svg" viewBox="0 0 ${r1(w)} ${r1(h)}" width="${r1(w)}" height="${r1(h)}" role="img" xmlns="http://www.w3.org/2000/svg">${out.join("")}</svg>`;
}
