// The painted map baked by `mapgen bake` (R-UI-01, R-UI-02): a pyramid of
// tiles under the live layers. The level follows the camera's zoom so a
// tile pixel stays close to a screen pixel, and only the tiles of the visible
// area (with a small margin) are loaded. The coarsest level — one tile, the
// whole map — is loaded first and stays under everything as the placeholder
// while finer tiles arrive; a bounded cache keeps recently seen tiles.

import { Assets, Container, Sprite, type Texture } from "pixi.js";

export interface TilesMeta {
  format: string;
  /** Lossy WebP quality of the tiles (absent in lossless bakes before 2026-11-29). */
  quality?: number;
  tile_px: number;
  px_per_km: number;
  hex_radius_km: number;
  /** Top-left of level 0 relative to the centre of hex (0, 0), in km. */
  top_left_from_hex00_km: [number, number];
  width_px: number;
  height_px: number;
  levels: { z: number; width: number; height: number; cols: number; rows: number }[];
}

/** The camera: world point (0, 0) at screen (x, y), `scale` screen px per world px. */
export interface TileView {
  scale: number;
  x: number;
  y: number;
}

/** Screen px loaded beyond each edge of the screen, so a short pan shows no gaps. */
export const TILE_MARGIN_PX = 160;
/** Tiles kept besides the coarsest level (about 1 MB of GPU memory each). */
export const TILE_CACHE = 96;

/** World pixels per level-0 pixel for hexes of corner radius `hexSize`. */
export function worldPerBakePx(meta: TilesMeta, hexSize: number): number {
  return hexSize / meta.hex_radius_km / meta.px_per_km;
}

/**
 * Coarsest level whose pixels are still at most one screen pixel (level z
 * has pixels 2^z times bigger than level 0), so the map stays sharp.
 */
export function pickLevel(meta: TilesMeta, hexSize: number, cameraScale: number): number {
  const screenPerBakePx = cameraScale * worldPerBakePx(meta, hexSize);
  const z = Math.floor(Math.log2(1 / screenPerBakePx));
  return Math.max(0, Math.min(meta.levels.length - 1, z));
}

/**
 * The scenario folder the tiles are read from: a URL folder (a built-in
 * scenario), or a function from a path to its URL (stage 6: a user
 * scenario's files are object URLs).
 */
export type TileSource = string | ((path: string) => string);

/** URL of a file of the scenario folder. */
export function sourceUrl(src: TileSource, path: string): string {
  return typeof src === "string" ? `${src}/${path}` : src(path);
}

/**
 * What Pixi loads for a texture URL: an object URL has no extension to pick
 * the loader by, so it names the texture parser.
 */
export function textureAsset(url: string): string | { src: string; parser: string } {
  return url.startsWith("blob:") ? { src: url, parser: "texture" } : url;
}

/** Path of a tile relative to the scenario folder. */
export function tilePath(meta: TilesMeta, z: number, tx: number, ty: number): string {
  return `tiles/${z}/${tx}_${ty}.${meta.format}`;
}

/**
 * Tiles of level `z` that cover the screen (`width` × `height` px) for this
 * camera, plus `margin` screen px around it; clamped to the level's grid.
 */
export function visibleTiles(
  meta: TilesMeta,
  hexSize: number,
  view: TileView,
  width: number,
  height: number,
  z: number,
  margin = TILE_MARGIN_PX,
): { tx: number; ty: number }[] {
  const level = meta.levels[z];
  if (!level) return [];
  const k = hexSize / meta.hex_radius_km;
  const ox = meta.top_left_from_hex00_km[0] * k;
  const oy = meta.top_left_from_hex00_km[1] * k;
  /** Level-z tile size in world px. */
  const tw = meta.tile_px * 2 ** z * worldPerBakePx(meta, hexSize);
  const range = (s0: number, s1: number, o: number, n: number) => {
    const w0 = (s0 - margin - o) / view.scale;
    const w1 = (s1 + margin - o) / view.scale;
    return [Math.max(0, Math.floor(w0 / tw)), Math.min(n - 1, Math.floor(w1 / tw))] as const;
  };
  const [x0, x1] = range(0, width, view.x + ox * view.scale, level.cols);
  const [y0, y1] = range(0, height, view.y + oy * view.scale, level.rows);
  const out: { tx: number; ty: number }[] = [];
  for (let ty = y0; ty <= y1; ty++) for (let tx = x0; tx <= x1; tx++) out.push({ tx, ty });
  return out;
}

/** Keys of cached tiles to drop: the least recently used beyond `limit`, never the wanted ones. */
export function evictions(lastUsed: Map<string, number>, wanted: Set<string>, limit: number): string[] {
  const over = lastUsed.size - limit;
  if (over <= 0) return [];
  return [...lastUsed]
    .filter(([key]) => !wanted.has(key))
    .sort((a, b) => a[1] - b[1])
    .slice(0, over)
    .map(([key]) => key);
}

interface Tile {
  z: number;
  url: string;
  sprite: Sprite | null;
}

export class BakedMap {
  readonly container = new Container();
  /** Level z's sprites in `layers[z]`; coarser levels are drawn below finer ones. */
  private layers: Container[] = [];
  private tiles = new Map<string, Tile>();
  private lastUsed = new Map<string, number>();
  private tick = 0;
  private top: number;
  private z = -1;
  private wanted = new Set<string>();
  private pending: TileView | null = null;
  private frame = 0;
  private destroyed = false;

  constructor(
    private meta: TilesMeta,
    private baseUrl: TileSource,
    private hexSize: number,
    private screen: () => { width: number; height: number } = () => ({ width: window.innerWidth, height: window.innerHeight }),
  ) {
    const k = hexSize / meta.hex_radius_km;
    this.container.position.set(meta.top_left_from_hex00_km[0] * k, meta.top_left_from_hex00_km[1] * k);
    this.container.scale.set(worldPerBakePx(meta, hexSize));
    this.top = meta.levels.length - 1;
    this.layers = meta.levels.map(() => new Container());
    // Coarsest at the bottom, level 0 on top.
    for (let z = this.top; z >= 0; z--) this.container.addChild(this.layers[z]!);
  }

  /** Loads the coarsest level (the placeholder under everything). */
  async ready(): Promise<void> {
    const level = this.meta.levels[this.top]!;
    const jobs: Promise<void>[] = [];
    for (let ty = 0; ty < level.rows; ty++) for (let tx = 0; tx < level.cols; tx++) jobs.push(this.load(this.top, tx, ty));
    await Promise.all(jobs);
  }

  /** The camera moved: the visible tiles of the level for this zoom are loaded on the next frame. */
  view(v: TileView) {
    this.pending = v;
    if (this.frame) return;
    this.frame = requestAnimationFrame(() => {
      this.frame = 0;
      const p = this.pending;
      this.pending = null;
      if (p) this.update(p);
    });
  }

  /** Loads and shows what `v` needs now (no frame wait). */
  update(v: TileView) {
    if (this.destroyed) return;
    const { width, height } = this.screen();
    const z = pickLevel(this.meta, this.hexSize, v.scale);
    this.z = z;
    this.wanted = new Set();
    const t = ++this.tick;
    for (const { tx, ty } of visibleTiles(this.meta, this.hexSize, v, width, height, z)) {
      const key = `${z}/${tx}_${ty}`;
      this.wanted.add(key);
      if (z !== this.top) this.lastUsed.set(key, t);
      if (!this.tiles.has(key)) void this.load(z, tx, ty);
    }
    for (const key of evictions(this.lastUsed, this.wanted, TILE_CACHE)) this.drop(key);
    this.layout();
  }

  /** Levels coarser than the current one stay visible as placeholders; finer ones only until it is complete. */
  private layout() {
    const complete = [...this.wanted].every((k) => this.tiles.get(k)?.sprite);
    this.layers.forEach((layer, z) => {
      layer.visible = z >= this.z || !complete;
    });
  }

  private async load(z: number, tx: number, ty: number) {
    const key = `${z}/${tx}_${ty}`;
    const url = sourceUrl(this.baseUrl, tilePath(this.meta, z, tx, ty));
    const tile: Tile = { z, url, sprite: null };
    this.tiles.set(key, tile);
    let tex: Texture;
    try {
      tex = await Assets.load<Texture>(textureAsset(url));
    } catch {
      this.tiles.delete(key);
      return;
    }
    // Dropped (evicted or destroyed) while loading.
    if (this.tiles.get(key) !== tile || this.destroyed) {
      if (![...this.tiles.values()].some((o) => o.url === url)) void Assets.unload(url);
      return;
    }
    const step = 2 ** z;
    const s = new Sprite(tex);
    s.position.set(tx * this.meta.tile_px * step, ty * this.meta.tile_px * step);
    s.scale.set(step);
    tile.sprite = s;
    this.layers[z]!.addChild(s);
    this.layout();
  }

  private drop(key: string) {
    const tile = this.tiles.get(key);
    this.lastUsed.delete(key);
    if (!tile) return;
    this.tiles.delete(key);
    if (tile.sprite) {
      tile.sprite.destroy();
      void Assets.unload(tile.url);
    }
  }

  /** Number of tiles loaded or loading (tests, diagnostics). */
  get size(): number {
    return this.tiles.size;
  }

  destroy() {
    this.destroyed = true;
    if (this.frame) cancelAnimationFrame(this.frame);
    for (const key of [...this.tiles.keys()]) this.drop(key);
    this.container.destroy({ children: true });
  }
}
