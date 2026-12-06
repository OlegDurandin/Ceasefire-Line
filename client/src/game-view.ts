// JSON returned by Game.state() and friends (crates/wasm).

import type { CeasefireView, ClosedBorderView } from "./render/control";
import type { ReadinessUnit } from "./explain";
import type { DecisionView } from "./ui/decisions";

export type { CeasefireView, ClosedBorderView, DecisionView };

export interface LiveUnit extends ReadinessUnit {
  fog_contact?: boolean;
  /** R-MODE-01 (2026-12-05): turn of the shown strength/experience when not current. */
  intel_turn?: number | null;
  naval?: "ship" | "transport";
  fortify_class?: boolean;
  landing_ready?: boolean;
  id: number;
  class: string;
  side: number;
  col: number;
  row: number;
  strength: number;
  morale_pct: number;
  exp: number;
  entrenchment: number;
  supply: number;
  ap_halves: number;
  strikes_left: number;
  can_move: boolean;
  acted: boolean;
  hq_rating: number | null;
  nation: string | null;
  model?: string | null;
  formation: string | null;
  /** R-UI-04: the formation's name, a locale key (`formation.*`); null — show the class. */
  name: string | null;
  /** R-HQ-01: HQ the unit is attached to (set at the start of its phase). */
  attached_hq: number | null;
  /** R-HQ-01: manual pin, applied from the next own phase. */
  pinned_hq: number | null;
  terrain: string;
  /** Supply of the unit's side in its hex now; 0 = encircled. */
  hex_supply: number;
  /** R-SUP-03 variant `pocket_desertion`: may lose a step at its next phase start. */
  desertion_risk?: boolean;
  /** R-AIR-03 umbrella radius in hexes, for SAM units. */
  sam_radius_hexes: number | null;
}

export interface Outcome {
  winner: number | null;
  level: "decisive" | "victory" | "draw";
  reason: "sudden_death" | "date" | "ceasefire";
  vp: [number, number][];
}

/** R-TURN-02: `Game.turnTime(turn)` and `GameStateView.time`. */
export interface TurnTime {
  day: number;
  hour: number;
  night: boolean;
}

export interface PortView {
  hex: [number, number];
  blockade_income_pct: number;
  blockaded: boolean;
  supply: number | null;
}

export interface FogView {
  viewer: number;
  visible_hexes: [number, number][];
  last_known: { id: number; side: number; class: string; hex: [number, number]; strength: number | null; exp: number | null; intel_turn?: number | null; air: boolean; sam_radius_hexes: number | null }[];
}

export interface GameStateView {
  fog?: FogView;
  turn: number;
  active_side: number;
  night: boolean;
  /** R-TURN-02: the core's clock — day since the first date, hour the turn begins, day/night. */
  time: TurnTime;
  /** R-TURN-02: hours of one turn (12; 6 at company scale). */
  turn_hours: number;
  last_turn: number | null;
  sides: { id: number; mpp: number; national_morale_pct: number; tech: Record<string, number> }[];
  units: LiveUnit[];
  naval?: LiveUnit[];
  ports?: PortView[];
  fortifications?: { hex: [number, number]; completed: boolean; max_entrench: number }[];
  sources?: { hex: [number, number]; value: number }[];
  control: [[number, number], number][];
  pending_advance: [number, [number, number]] | null;
  outcome: Outcome | null;
  bridges: { a: [number, number]; b: [number, number]; state: "built" | "destroyed" | "ferry" | "ferry_destroyed" }[];
  /** R-MOVE-02: bridges being built (ready at the builder's next phase). */
  pending_bridges: { a: [number, number]; b: [number, number]; side: number; engineer: number }[];
  /** R-MOVE-06: neutral closed territory. */
  neutral: [number, number][];
  /** `income_mod`: R-ECO-01 `objective_income_mod` in force (multiplier, owner phases left). */
  objectives: { hex: [number, number]; vp: number; nm_value: number; owner: number | null; income_mod?: { mult: number; phases_left: number } | null }[];
  /** R-AIR-01: aircraft, airfields and off-map bases. */
  air: AirUnitView[];
  airfields: [number, number][];
  offmap_bases: { id: string; side: number; edge: "north" | "south" | "east" | "west"; distance_km: number }[];
  /** R-EVT-01 (stage 4b): nations out of the war and their frozen hexes (the grey veil). */
  ceasefires: CeasefireView[];
  /** R-MOVE-06 (stage 4b): borders, open or closed. */
  closed_borders: ClosedBorderView[];
  /** R-EVT-02 (stage 4b): decisions and whether they can be taken now. */
  decisions: DecisionView[];
}

export type BaseView = { kind: "hex"; hex: [number, number] } | { kind: "off_map"; id: string };

export interface AirUnitView {
  fog_contact?: boolean;
  intel_turn?: number | null;
  id: number;
  class: string;
  side: number;
  base: BaseView;
  strength: number;
  readiness_pct: number;
  exp: number;
  fatigue_pct: number;
  sorties: number;
  rebased: boolean;
  /** R-AIR-01: the fighter is ordered «on the ground» (no interception, no escort). */
  on_ground?: boolean;
  /** R-AIR-01: intercepts or escorts — can be ordered «on the ground». */
  fighter?: boolean;
  nation: string | null;
  model?: string | null;
  name: string | null;
  radius_hexes: number;
}

/** R-AIR-02: what an aircraft can strike now. */
export type AirTarget = { kind: "unit"; target: number } | { kind: "airfield"; hex: [number, number] } | { kind: "source"; hex: [number, number] } | { kind: "bridge"; a: [number, number]; b: [number, number] };

export interface AirDuel {
  a: number;
  b: number;
  a_fire: FireParamsView;
  b_fire: FireParamsView;
}

export interface FireParamsView {
  n: number;
  a: number;
  d: number;
  p: number;
}

export interface AirForecast {
  known_sams?: boolean;
  escorts: number[];
  interceptors: number[];
  escort_duels: AirDuel[];
  group_duels: AirDuel[];
  strike: FireParamsView;
  strike_losses: { expected: number; low: number; high: number };
  return_fire: FireParamsView | null;
  /** R-AIR-03: the SAM umbrella over the target fires before the strike (empty without SAMs). */
  umbrella: UmbrellaForecast;
  source_impact?: { before: number; after: number };
}

/** R-AIR-03 forecast of the umbrella's fire at a sortie (or a landing, R-AIR-04). */
export interface UmbrellaForecast {
  fire: { sam: number; params: FireParamsView }[];
  losses: { expected: number; low: number; high: number };
  /** R-TECH-01: EW subtracted from each SAM's chance. */
  ew_penalty: number;
  /** R-AIR-02 «подавление ПВО»: the barrage is halved. */
  sead: boolean;
}

/** Game.heliTargets() (R-AIR-04). */
export interface HeliTarget {
  hex: [number, number];
  /** Expected steps lost to SAMs at the landing hex. */
  sam_losses: number;
}

/** Game.economy(): what the active side can buy (R-ECO-02, R-ECO-03, R-TECH-02). */
export interface EconomyView {
  side: number;
  mpp: number;
  base_income: number;
  purchasable: { class: string; cost: number; left: number; refused: string | null }[];
  /** (class, turn, chosen source [col,row] or null). */
  arrivals: [string, number, [number, number] | null][];
  /** Variant `arrival_choice`: sources a purchase may arrive at (empty when off). */
  arrival_choices: [number, number][];
  boosts: { id: string; branch: string; cost: number; turns: number; ready_turn: number | null; bought: boolean; refused: string | null }[];
}

/** Game.bridgeTargets() (R-MOVE-02). */
export interface BridgeTarget {
  kind: "bombard" | "build";
  a: [number, number];
  b: [number, number];
}

/** Game.transferTargets() (R-MOVE-05). */
export interface TransferTargets {
  cost: number | null;
  hexes: [number, number][];
}

export interface Reach {
  col: number;
  row: number;
  cost_halves: number;
}

export interface Target {
  target: number;
  kind: "attack" | "bombard";
}

export interface LossForecast {
  expected: number;
  low: number;
  high: number;
}

export interface FireParams {
  n: number;
  a: number;
  d: number;
  p: number;
}

export type Forecast =
  | {
      kind: "attack";
      forecast: {
        exchange: { vs_defender: FireParams; vs_attacker: FireParams };
        defender_losses: LossForecast;
        attacker_losses: LossForecast;
      };
    }
  | { kind: "bombard"; defender_losses: LossForecast };
