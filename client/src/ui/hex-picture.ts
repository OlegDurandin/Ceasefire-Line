// R-UI-04, as in SC («Neustettin (Town)»): the hexagonal thumbnail of a hex
// card shows what is in the hex — the baked painted map cut around it (town
// art, roads, rivers), not just the terrain texture. The cut is CSS: one
// background layer per baked tile the hex overlaps, sized and shifted so the
// hex's bounding box fills the thumbnail.

import type { TileSource, TilesMeta } from "../render/tiles";
import { sourceUrl, worldPerBakePx } from "../render/tiles";

/** Level-0 bake pixels of the hex width that are enough for a sharp thumbnail. */
const SHARP_PX = 180;

/**
 * Inline CSS for a thumbnail of `w` CSS px (flat-top hex, height w·√3/2)
 * showing the hex centred at world point `c` (world px, hexes of corner radius
 * `hexSize`). Null when the hex lies outside the baked picture.
 */
export function hexPictureCss(meta: TilesMeta, baseUrl: TileSource, hexSize: number, c: { x: number; y: number }, w = 104): string | null {
  const wpb = worldPerBakePx(meta, hexSize);
  const k = hexSize / meta.hex_radius_km;
  const ox = meta.top_left_from_hex00_km[0] * k;
  const oy = meta.top_left_from_hex00_km[1] * k;
  // The hex's bounding box in world px and in level-0 bake px.
  const hw = 2 * hexSize;
  const hh = Math.sqrt(3) * hexSize;
  const x0 = c.x - hw / 2;
  const y0 = c.y - hh / 2;
  const bx0 = (x0 - ox) / wpb;
  const by0 = (y0 - oy) / wpb;
  const bx1 = bx0 + hw / wpb;
  const by1 = by0 + hh / wpb;
  if (bx1 <= 0 || by1 <= 0 || bx0 >= meta.width_px || by0 >= meta.height_px) return null;
  // The coarsest level that still has SHARP_PX pixels across the hex.
  let z = 0;
  while (z + 1 < meta.levels.length && hw / wpb / 2 ** (z + 1) >= SHARP_PX) z++;
  const level = meta.levels[z]!;
  const step = 2 ** z;
  const T = meta.tile_px;
  /** CSS px per world px. */
  const s = w / hw;
  const clampT = (v: number, n: number) => Math.max(0, Math.min(n - 1, v));
  const tx0 = clampT(Math.floor(bx0 / step / T), level.cols);
  const tx1 = clampT(Math.floor(bx1 / step / T), level.cols);
  const ty0 = clampT(Math.floor(by0 / step / T), level.rows);
  const ty1 = clampT(Math.floor(by1 / step / T), level.rows);
  const urls: string[] = [];
  const sizes: string[] = [];
  const pos: string[] = [];
  const px = (v: number) => `${Math.round(v * 100) / 100}px`;
  for (let ty = ty0; ty <= ty1; ty++) {
    for (let tx = tx0; tx <= tx1; tx++) {
      // Edge tiles are narrower: the level's size is not a multiple of the tile.
      const tw = Math.min(T, level.width - tx * T);
      const th = Math.min(T, level.height - ty * T);
      const worldX = ox + tx * T * step * wpb;
      const worldY = oy + ty * T * step * wpb;
      urls.push(`url('${sourceUrl(baseUrl, `tiles/${z}/${tx}_${ty}.${meta.format}`)}')`);
      sizes.push(`${px(tw * step * wpb * s)} ${px(th * step * wpb * s)}`);
      pos.push(`${px((worldX - x0) * s)} ${px((worldY - y0) * s)}`);
    }
  }
  return `background-image: ${urls.join(", ")}; background-size: ${sizes.join(", ")}; background-position: ${pos.join(", ")}; background-repeat: no-repeat`;
}
