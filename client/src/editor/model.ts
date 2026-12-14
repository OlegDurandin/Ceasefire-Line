// Editing map.json and scenario.json documents in place (stage 2 editor).
// Pure functions on parsed JSON; the core validates the result.

import type { RiverRank, RiverView } from "../view";

export type Off = [number, number];
export type Edge = [Off, Off];

export interface MapDoc {
  _comment?: string;
  schema_version?: number;
  width: number;
  height: number;
  legend: Record<string, { terrain: string; pass?: boolean }>;
  terrain: string[];
  control_legend: Record<string, number>;
  control: string[];
  roads: Off[][];
  /** R-MOVE-01: dirt roads, hex polylines like `roads`. */
  tracks?: Off[][];
  canals: Edge[];
  rivers?: RiverView[];
  rails?: Off[][];
  bridges: Edge[];
  destroyed_bridges?: Edge[];
  ferries?: Edge[];
  geo?: { bbox: [number, number, number, number]; hex_km: number; size_km?: [number, number]; [k: string]: unknown };
}

export interface UnitDoc {
  class: string;
  side: number;
  hex: Off;
  strength?: number;
  morale_pct: number;
  exp?: number;
  entrenchment?: number;
  hq_rating?: number | null;
  formation?: string | null;
  nation?: string | null;
  model?: string | null;
  [k: string]: unknown;
}

export interface ScenarioDoc {
  sides: { id: number; key: string; [k: string]: unknown }[];
  units: UnitDoc[];
  [k: string]: unknown;
}

const key = ([c, r]: Off) => `${c},${r}`;
export const edgeKey = (a: Off, b: Off) => {
  const [x, y] = key(a) < key(b) ? [a, b] : [b, a];
  return `${key(x)}|${key(y)}`;
};
const hasEdge = (list: Edge[] | undefined, a: Off, b: Off) => (list ?? []).some(([x, y]) => edgeKey(x, y) === edgeKey(a, b));
const withoutEdge = (list: Edge[] | undefined, a: Off, b: Off) => (list ?? []).filter(([x, y]) => edgeKey(x, y) !== edgeKey(a, b));

/** Road polylines → one 2-point polyline per hex side (what the editor writes). */
export function normalizeRoads(map: MapDoc) {
  map.roads = pairsOf(map.roads);
  if (map.tracks) map.tracks = pairsOf(map.tracks);
  if (map.rails) map.rails = pairsOf(map.rails);
}

function pairsOf(lines: Off[][]): Off[][] {
  const seen = new Set<string>();
  const pairs: Off[][] = [];
  for (const line of lines) {
    for (let i = 0; i + 1 < line.length; i++) {
      const a = line[i]!;
      const b = line[i + 1]!;
      const k = edgeKey(a, b);
      if (!seen.has(k)) {
        seen.add(k);
        pairs.push([a, b]);
      }
    }
  }
  return pairs;
}

/** Legend character for a terrain (+ pass), adding one if needed. */
function legendChar(map: MapDoc, terrain: string, pass: boolean): string {
  for (const [ch, e] of Object.entries(map.legend)) if (e.terrain === terrain && !!e.pass === pass) return ch;
  const used = new Set(Object.keys(map.legend));
  const pool = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
  const preferred = pass ? terrain[0]!.toUpperCase() : terrain[0]!;
  const ch = !used.has(preferred) ? preferred : [...pool].find((c) => !used.has(c))!;
  map.legend[ch] = pass ? { terrain, pass: true } : { terrain };
  return ch;
}

const setChar = (row: string, col: number, ch: string) => row.slice(0, col) + ch + row.slice(col + 1);

export function terrainAt(map: MapDoc, [col, row]: Off): { terrain: string; pass: boolean } | null {
  const e = map.legend[map.terrain[row]?.[col] ?? ""];
  return e ? { terrain: e.terrain, pass: !!e.pass } : null;
}

export function paintTerrain(map: MapDoc, [col, row]: Off, terrain: string, pass = false) {
  if (row < 0 || row >= map.height || col < 0 || col >= map.width) return;
  map.terrain[row] = setChar(map.terrain[row]!, col, legendChar(map, terrain, pass));
}

/** R-MOVE-06: owner of a hex, `null` = nobody ('.'). */
export function paintControl(map: MapDoc, [col, row]: Off, side: number | null) {
  if (row < 0 || row >= map.height || col < 0 || col >= map.width) return;
  let ch = ".";
  if (side !== null) {
    const found = Object.entries(map.control_legend).find(([, s]) => s === side)?.[0];
    ch = found ?? String(side);
    map.control_legend[ch] = side;
  }
  map.control[row] = setChar(map.control[row]!, col, ch);
}

export type EdgeState = "none" | "road" | "track" | "canal" | "bridge" | "destroyed";

const onLines = (lines: Off[][] | undefined, a: Off, b: Off) =>
  (lines ?? []).some((l) => l.some((p, i) => i + 1 < l.length && edgeKey(p, l[i + 1]!) === edgeKey(a, b)));

export function edgeState(map: MapDoc, a: Off, b: Off): EdgeState {
  if (hasEdge(map.destroyed_bridges, a, b)) return "destroyed";
  if (hasEdge(map.bridges, a, b)) return "bridge";
  if (hasEdge(map.canals, a, b)) return "canal";
  if (onLines(map.roads, a, b)) return "road";
  return onLines(map.tracks, a, b) ? "track" : "none";
}

const sameRiver = (river: RiverView, a: Off, b: Off) => edgeKey(river.a, river.b) === edgeKey(a, b);

export type EdgeBrush = "cycle" | "rail" | "river_bridge" | RiverRank;

/** R-UI-01: independent rail and natural waterway brushes. */
export function paintEdge(map: MapDoc, a: Off, b: Off, brush: EdgeBrush) {
  const river = map.rivers?.find((r) => sameRiver(r, a, b));
  switch (brush) {
    case "cycle":
      if (!river) cycleEdge(map, a, b);
      return;
    case "rail": {
      const pairs = pairsOf(map.rails ?? []);
      map.rails = onLines(pairs, a, b)
        ? pairs.filter(([x, y]) => edgeKey(x!, y!) !== edgeKey(a, b))
        : [...pairs, [a, b]];
      break;
    }
    case "river_bridge":
      if (!river) return;
      if (hasEdge(map.bridges, a, b)) {
        map.bridges = withoutEdge(map.bridges, a, b);
        map.destroyed_bridges = [...(map.destroyed_bridges ?? []), [a, b]];
      } else if (hasEdge(map.destroyed_bridges, a, b)) {
        map.destroyed_bridges = withoutEdge(map.destroyed_bridges, a, b);
      } else {
        if (map.ferries) map.ferries = withoutEdge(map.ferries, a, b);
        map.bridges.push([a, b]);
      }
      break;
    default:
      if (hasEdge(map.canals, a, b)) return;
      map.rivers = (map.rivers ?? []).filter((r) => !sameRiver(r, a, b));
      if (river?.rank !== brush) {
        map.rivers.push({ a, b, rank: brush });
      } else {
        map.bridges = withoutEdge(map.bridges, a, b);
        if (map.destroyed_bridges) map.destroyed_bridges = withoutEdge(map.destroyed_bridges, a, b);
        if (map.ferries) map.ferries = withoutEdge(map.ferries, a, b);
      }
  }
  map.schema_version ??= 1;
}

/** Next state of a hex side: none → road → dirt road → canal → bridge → destroyed bridge → none.
 *  A road and a canal on one side means a bridged crossing, so roads are kept on bridges. */
export function cycleEdge(map: MapDoc, a: Off, b: Off): EdgeState {
  normalizeRoads(map);
  const order: EdgeState[] = ["none", "road", "track", "canal", "bridge", "destroyed"];
  const next = order[(order.indexOf(edgeState(map, a, b)) + 1) % order.length]!;
  map.roads = map.roads.filter((l) => edgeKey(l[0]!, l[1]!) !== edgeKey(a, b));
  map.tracks = (map.tracks ?? []).filter((l) => edgeKey(l[0]!, l[1]!) !== edgeKey(a, b));
  map.canals = withoutEdge(map.canals, a, b);
  map.bridges = withoutEdge(map.bridges, a, b);
  map.destroyed_bridges = withoutEdge(map.destroyed_bridges, a, b);
  if (next === "road") map.roads.push([a, b]);
  if (next === "track") map.tracks.push([a, b]);
  if (next === "canal" || next === "bridge" || next === "destroyed") map.canals.push([a, b]);
  if (next === "bridge") map.bridges.push([a, b]);
  if (next === "destroyed") map.destroyed_bridges.push([a, b]);
  return next;
}

export function unitAt(scn: ScenarioDoc, [col, row]: Off): number {
  return scn.units.findIndex((u) => u.hex[0] === col && u.hex[1] === row);
}

/** Places a unit (replacing whatever stood there) or removes it with `null`. */
export function placeUnit(scn: ScenarioDoc, at: Off, unit: UnitDoc | null) {
  const i = unitAt(scn, at);
  if (i >= 0) scn.units.splice(i, 1);
  if (unit) scn.units.push({ ...unit, hex: [at[0], at[1]] });
}

/** Indices of the units standing on a hex (alternatives under `when` may share one). */
export function unitsAt(scn: ScenarioDoc, [col, row]: Off): number[] {
  const out: number[] = [];
  scn.units.forEach((u, i) => {
    if (u.hex[0] === col && u.hex[1] === row) out.push(i);
  });
  return out;
}

/** What a click on a hex selects: the first unit there, the next one after
 *  the selected unit, or nothing (a click on the last selected unit deselects). */
export function nextSelection(scn: ScenarioDoc, at: Off, selected: number | null): number | null {
  const here = unitsAt(scn, at);
  if (!here.length) return null;
  const k = selected === null ? -1 : here.indexOf(selected);
  if (k < 0) return here[0]!;
  return k + 1 < here.length ? here[k + 1]! : null;
}

/** Moves a unit to an empty hex; `false` (nothing changed) if another unit stands there. */
export function moveUnit(scn: ScenarioDoc, index: number, to: Off): boolean {
  const u = scn.units[index];
  if (!u || unitsAt(scn, to).some((i) => i !== index)) return false;
  u.hex = [to[0], to[1]];
  return true;
}

/** Copies a unit (every field, unknown ones too) to an empty hex right after
 *  the original; returns the copy's index, or `null` if the hex is taken. */
export function duplicateUnit(scn: ScenarioDoc, index: number, to: Off): number | null {
  const u = scn.units[index];
  if (!u || unitsAt(scn, to).length) return null;
  const copy = JSON.parse(JSON.stringify(u)) as UnitDoc;
  copy.hex = [to[0], to[1]];
  scn.units.splice(index + 1, 0, copy);
  return index + 1;
}

/** Adds a unit on its (empty) hex; returns its index, or `null` if the hex is taken. */
export function addUnit(scn: ScenarioDoc, unit: UnitDoc): number | null {
  if (unitsAt(scn, unit.hex).length) return null;
  scn.units.push(unit);
  return scn.units.length - 1;
}

export function deleteUnit(scn: ScenarioDoc, index: number) {
  if (index >= 0 && index < scn.units.length) scn.units.splice(index, 1);
}

/** Fields a unit must always have (scenario.rs `UnitFile`). */
const REQUIRED = new Set(["class", "side", "hex", "morale_pct"]);

/** Sets one field in place, keeping the order of the other fields; `undefined`,
 *  `null` or `""` removes an optional field (the core's default applies). */
export function updateUnit(scn: ScenarioDoc, index: number, field: string, value: unknown) {
  setUnitField(scn.units[index], field, value);
}

/** `updateUnit` on a unit object (stage 6 step 5: reinforcements of events.json too). */
export function setUnitField(u: UnitDoc | undefined, field: string, value: unknown) {
  if (!u) return;
  if (value === undefined || value === null || value === "") {
    if (!REQUIRED.has(field)) delete u[field];
    return;
  }
  u[field] = value;
}

/** `when` as typed in the editor: a JSON object of option → value strings;
 *  empty text means "always". */
export function parseWhen(text: string): { ok: true; value: Record<string, string> | null } | { ok: false } {
  const t = text.trim();
  if (!t) return { ok: true, value: null };
  try {
    const v = JSON.parse(t) as unknown;
    if (!v || typeof v !== "object" || Array.isArray(v)) return { ok: false };
    if (!Object.values(v).every((x) => typeof x === "string")) return { ok: false };
    return { ok: true, value: Object.keys(v).length ? (v as Record<string, string>) : null };
  } catch {
    return { ok: false };
  }
}

function mostCommon<T>(xs: T[]): T | undefined {
  const n = new Map<T, number>();
  let best: T | undefined;
  for (const x of xs) {
    n.set(x, (n.get(x) ?? 0) + 1);
    if (best === undefined || n.get(x)! > n.get(best)!) best = x;
  }
  return best;
}

type NationEntry = { id: string; side: number };

/** Nations of the scenario: its `nations` list and those its units carry. */
export function nationsOf(scn: ScenarioDoc): string[] {
  const listed = ((scn.nations as NationEntry[] | undefined) ?? []).map((n) => n.id);
  const used = scn.units.map((u) => u.nation).filter((n): n is string => typeof n === "string");
  return [...new Set([...listed, ...used])].sort();
}

/** A new unit of a side: the nation its units carry most (else the scenario's
 *  first nation of the side, else the side key) and their usual morale (else 80). */
export function newUnit(scn: ScenarioDoc, cls: string, side: number, at: Off, hqRating = 5): UnitDoc {
  const own = scn.units.filter((u) => u.side === side);
  const listed = ((scn.nations as NationEntry[] | undefined) ?? []).filter((n) => n.side === side).map((n) => n.id);
  const nation =
    mostCommon(own.map((u) => u.nation).filter((n): n is string => typeof n === "string")) ??
    listed[0] ??
    scn.sides.find((s) => s.id === side)?.key ??
    null;
  const morale = mostCommon(own.map((u) => u.morale_pct)) ?? 80;
  return {
    class: cls,
    side,
    hex: [at[0], at[1]],
    morale_pct: morale,
    ...(nation ? { nation } : {}),
    ...(cls === "hq" ? { hq_rating: hqRating } : {}),
  };
}
