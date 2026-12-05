// JSON returned by the core's Core.scenarioView (crates/wasm).

export interface HexView {
  col: number;
  row: number;
  q: number;
  r: number;
  terrain: string;
  pass: boolean;
  owner: number | null;
}

export interface EdgeView {
  a: [number, number];
  b: [number, number];
}

export const RIVER_RANKS = ["stream", "river", "major"] as const;
export type RiverRank = typeof RIVER_RANKS[number];
export interface RiverView extends EdgeView {
  rank: RiverRank;
}

export interface BridgeView extends EdgeView {
  state: "built" | "destroyed" | "ferry" | "ferry_destroyed";
}

export interface UnitView {
  index: number;
  class: string;
  side: number;
  col: number;
  row: number;
  strength: number;
  exp: number;
  hq_rating: number | null;
  nation: string | null;
  model?: string | null;
}

export interface ScenarioView {
  hex_km: number | null;
  hexes: HexView[];
  roads: EdgeView[];
  /** R-MOVE-01: dirt roads. */
  tracks: EdgeView[];
  canals: EdgeView[];
  rivers: RiverView[];
  rails: EdgeView[];
  bridges: BridgeView[];
  sides: { id: number; tech: Record<string, number> }[];
  units: UnitView[];
  /** `validate()` output: `{kind, ...fields}`, hexes in offset coordinates. */
  issues: Record<string, unknown>[];
  /** R-MOVE-06: neutral closed territory. */
  neutral: [number, number][];
  /** Stage 4b: the nation of each tagged hex (map.json `nations`), offset hexes. */
  nation_hexes?: [[number, number], string][];
  /** R-UI-02: pictures on the map (`scenario.json` `map_objects`). */
  map_objects?: { hex: [number, number]; sprite: string; state?: string | null }[];
}
