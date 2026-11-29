// data/sprites.json: which picture stands for a unit class, nation and tech level.

import { ROOT } from "./paths";

export interface SpriteTier {
  tech_min: number;
  sprite: string;
  variants?: string[];
  year_min?: number;
  year_max?: number;
  nations?: string[];
  /** Preferred source when a model has no medallion. */
  dir?: string;
  model_only?: boolean;
  /** Sprite folder of another side (e.g. a Soviet model for a western-equipped nation). */
  side?: string;
}

export interface SpriteClass {
  tech_branch: string | null;
  isr: SpriteTier[];
  egy_syr: SpriteTier[];
  jor?: SpriteTier[];
}

/** A unit picture style (data/sprites.json `styles`). */
export interface StyleDef {
  dir: string;
  anchor: [number, number];
  manifest?: string;
}

/** R-UI-03: miniature on a base (default), medallion, plate with the APP-6 symbol. */
export type UnitStyle = "miniature" | "medallion" | "app6";
export const UNIT_STYLES: UnitStyle[] = ["miniature", "medallion", "app6"];

/** A stored or URL unit style (`?units=`), or null. */
export function parseUnitStyle(v: unknown): UnitStyle | null {
  return UNIT_STYLES.includes(v as UnitStyle) ? (v as UnitStyle) : null;
}

/** R-UI-05 hotkey U: the next style in the cycle miniature → medallion → APP-6 → miniature. */
export function nextUnitStyle(s: UnitStyle): UnitStyle {
  return UNIT_STYLES[(UNIT_STYLES.indexOf(s) + 1) % UNIT_STYLES.length]!;
}

/** `side/id` → anchor of the miniatures that exist (assets/units_minis/manifest.json). */
export type MiniIndex = Map<string, [number, number]>;

export function miniIndex(manifest: { id: string; side: string; anchor: [number, number] }[]): MiniIndex {
  return new Map(manifest.map((e) => [`${e.side}/${e.id}`, e.anchor] as const));
}

export interface StyledSprite extends SpriteRef {
  style: UnitStyle;
  /** Contact point of the picture, as a share of its size. */
  anchor: [number, number];
}

/**
 * R-UI-03, R-UI-06: the picture in the wanted style; a sprite without a
 * miniature falls back to its medallion. APP-6 needs no picture (drawn by
 * code); a unit with no sprite at all is drawn as APP-6 too.
 */
export function styledSprite(ref: SpriteRef, style: UnitStyle, sprites: SpritesFile, minis: MiniIndex): StyledSprite {
  if (style === "app6") return { ...ref, style, anchor: [0.5, 0.5] };
  const def = sprites.styles?.miniature;
  const anchor = minis.get(`${ref.side}/${ref.id}`);
  if (style === "miniature" && def && anchor) {
    return { ...ref, url: `${ROOT}assets/${def.dir}/${ref.side}/${ref.id}.png`, style, anchor };
  }
  if (ref.url.includes("/units_minis/") && anchor) return { ...ref, style: "miniature", anchor };
  return { ...ref, style: "medallion", anchor: sprites.styles?.medallion?.anchor ?? [0.5, 0.5] };
}

export interface SpritesFile {
  sprite_sides: Record<string, { nations: string[] }>;
  styles?: Record<string, StyleDef>;
  default_style?: UnitStyle;
  terrain: Record<string, string>;
  units: Record<string, SpriteClass>;
  helicopter_transfer: Record<string, string>;
  map_objects: Record<string, string>;
}

export type TechLevels = Record<string, number>;

export interface SpriteRef {
  side: string;
  id: string;
  url: string;
}

/** Sprite side folder for a nation, or null if none lists it. */
export function spriteSide(sprites: SpritesFile, nation: string | null | undefined): string | null {
  if (!nation) return null;
  for (const [side, def] of Object.entries(sprites.sprite_sides)) {
    if (def.nations.includes(nation)) return side;
  }
  return null;
}

/** Highest tier whose tech_min the side's level reaches; null → draw APP-6 instead. */
export function pickSprite(
  sprites: SpritesFile,
  unitClass: string,
  nation: string | null | undefined,
  tech: TechLevels,
  year?: number,
  model?: string | null,
): SpriteRef | null {
  const side = spriteSide(sprites, nation);
  const cls = sprites.units[unitClass];
  if (!side || !cls) return null;
  const tiers = (cls as unknown as Record<string, SpriteTier[] | undefined>)[side] ?? [];
  const level = cls.tech_branch ? (tech[cls.tech_branch] ?? 1) : 1;
  let best: SpriteTier | null = null;
  const inPeriod = (t: SpriteTier) =>
    (year === undefined || ((t.year_min === undefined || year >= t.year_min) && (t.year_max === undefined || year <= t.year_max))) &&
    (!t.nations || (nation != null && t.nations.includes(nation)));
  // An explicit model overrides technology within its nation and historical period.
  if (model) {
    const tier = tiers.find((t) => inPeriod(t) && (t.sprite === model || t.variants?.includes(model)));
    if (tier) return ref(tier, model);
  }
  // Highest technology first; at the same level a tier for the unit's nation beats a general one.
  const rank = (t: SpriteTier) => t.tech_min * 2 + (t.nations ? 1 : 0);
  for (const t of tiers) {
    if (!t.model_only && inPeriod(t) && t.tech_min <= level && (!best || rank(t) >= rank(best))) best = t;
  }
  return best ? ref(best, best.sprite) : null;
  function ref(t: SpriteTier, id: string): SpriteRef {
    const folder = t.side ?? side!;
    return { side: folder, id, url: `${ROOT}assets/${t.dir ?? "units"}/${folder}/${id}.png` };
  }
}

export function terrainTextureUrl(sprites: SpritesFile, terrain: string): string | null {
  const id = sprites.terrain[terrain];
  return id ? `${ROOT}assets/terrain/${id}.png` : null;
}
