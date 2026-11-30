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
}

export interface UnitView {
  id: number;
  role: Role;
  kind: string;
  name: string | null;
  col: number;
  row: number;
  steps: number;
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

export interface BattleView {
  turn: number;
  max_turns: number;
  night: boolean;
  active: Role;
  passed: [boolean, boolean];
  cols: number;
  rows: number;
  cells: CellView[];
  units: UnitView[];
  calls: [Calls, Calls];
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
  reference: string;
  date: string;
  start_hour: number;
  seed: number;
  map: string | null;
  key_points: { cell: [number, number]; name: string; source: string }[];
  sides: { side: number; role: Role; nation: string; name: string }[];
  units: { name: string; source: string; confirmed: boolean }[];
}

/** data/tactical/sprites.json. */
export interface TacSprites {
  sides: Record<Role, { folder: string; color: string; flag: [string, number][] }>;
  kinds: Record<Role, Record<string, string>>;
  terrain: Record<string, string>;
}
