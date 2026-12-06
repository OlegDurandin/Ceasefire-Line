// The JSON the tactical WASM bridge returns (crates/tactical-wasm) and the
// commands it takes (crates/tactical TacCommand), docs/tactical.md T-*.

export type Role = "attacker" | "defender";

export interface Axial {
  q: number;
  r: number;
}

export interface CellView {
  col: number;
  row: number;
  terrain: string;
  level: number;
  mine: boolean;
  key_point: boolean;
  control: Role | null;
  smoke: boolean;
  /** In sight of the player's units now (T-LOS-01); otherwise fogged. */
  seen: boolean;
}

export interface UnitView {
  id: number;
  role: Role;
  kind: string;
  name: string | null;
  col: number;
  row: number;
  steps: number;
  /** Steps at the start of the battle (the strength bar). */
  max_steps: number;
  damage: number;
  readiness_pct: number;
  exp_stars: number;
  entrench: number;
  armor: boolean;
  attack_soft: number;
  attack_hard: number;
  defense: number;
  move_points: number;
  range: number;
  on_map: boolean;
  arrives: number | null;
  suppressed: boolean;
  overwatch: boolean;
  activated: boolean;
}

export interface Calls {
  artillery: number;
  mortar: number;
  air: number;
  any: number;
}

export interface TacResult {
  attacker_points: number;
  defender_points: number;
  margin: number;
  key_points_taken: number;
  outcome: "attacker_decisive" | "attacker_victory" | "draw" | "attacker_defeat" | "attacker_rout";
  percentile: number;
  turns: number;
}

/** An enemy unit seen earlier, out of sight now: where it was last seen (T-LOS-02). */
export interface GhostView {
  id: number;
  kind: string;
  col: number;
  row: number;
  steps: number;
  turn: number;
}

export interface BattleView {
  turn: number;
  max_turns: number;
  night: boolean;
  /** T-TURN-01: the turn order — IGOUGO with overwatch by default (2026-12-06). */
  mode: "alternating" | "igougo_overwatch";
  /** Whose phase (IGOUGO) or activation it is. */
  active: Role;
  passed: [boolean, boolean];
  cols: number;
  rows: number;
  cells: CellView[];
  units: UnitView[];
  calls: [Calls, Calls];
  ghosts: GhostView[];
  score: TacResult;
  result: TacResult | null;
}

export interface MoveView {
  col: number;
  row: number;
  path: [number, number][];
}

export interface TargetView {
  id: number;
  fire: boolean;
  assault: boolean;
}

export interface FireForecast {
  params: { n: number; a: number; d: number; p: number };
  expected: number;
  low: number;
  high: number;
  p_suppress: number;
  ambush: boolean;
}

export interface ForecastView {
  shot: FireForecast;
  reply: FireForecast | null;
}

export type CallKind = "artillery" | "smoke" | "mortar" | "air";

export type SupportCall =
  | { kind: "artillery"; hex: Axial }
  | { kind: "smoke"; hex: Axial }
  | { kind: "mortar"; hex: Axial }
  | { kind: "illumination"; hex: Axial }
  | { kind: "air"; target: number };

export type Action =
  | { kind: "move"; path: Axial[] }
  | { kind: "fire"; target: number }
  | { kind: "assault"; target: number }
  | { kind: "overwatch" }
  | { kind: "entrench" }
  | { kind: "wait" };

export type TacCommand = { type: "act"; unit: number; support: SupportCall | null; action: Action } | { type: "pass" };

/** data/tactical/<id>/battle.json (the parts the client reads). */
export interface BattleFile {
  id: string;
  title: string;
  briefing: string;
  /** Locale key of the short on-screen briefing (2–3 lines). */
  summary?: string | null;
  reference: string;
  date: string;
  start_hour: number;
  turns?: number | null;
  seed: number;
  map: string | null;
  key_points: { cell: [number, number]; name: string; source: string }[];
  sides: { side: number; role: Role; nation: string; name: string }[];
  units: { role: Role; name: string; source: string; confirmed: boolean }[];
  /** The episode's sources («S1: …»), shown in the player's language (P2 2026-12-06). */
  sources?: string[];
  night?: boolean;
}

/** data/tactical/sprites.json. */
export interface TacSprites {
  /** `color` — the base and flags; `ring` — the bright side colour of rings and key-point flags on the map. */
  sides: Record<Role, { folder: string; color: string; ring: string; flag: [string, number][] }>;
  kinds: Record<Role, Record<string, string>>;
  /** Fallback fills when a texture is missing. */
  terrain: Record<string, string>;
  /** Terrain textures: assets/tactical/terrain/<id>.jpg (the desktop's, scaled down). */
  terrain_textures?: Record<string, string>;
}

/** The parts of data/tactical.json the screen reads (T-RES-01/02 numbers for the score's explanation). */
export interface TacRulesFile {
  result: { key_point: number; step: number; thresholds: { decisive: number; victory: number; defeat: number; rout: number } };
}

/** data/tactical/<id>/map.json (the parts the screen reads): mean elevation of each hex, rows top to bottom; the map's up bearing. */
export interface TacMapFile {
  elevation_m?: number[][];
  bearing_deg?: number;
}
