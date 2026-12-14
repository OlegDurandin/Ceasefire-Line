// Stage 6, step 5: events and reinforcements (R-EVT-01), decisions (R-EVT-02).
// Pure functions on the parsed events.json: the list in file order (the order
// matters — events are checked in it), the builder trigger → conditions →
// effects with nested `any_of` / `all_of` / `not`, the event window, and
// reinforcements as units on the map with an arrival turn. Every edit changes
// the document in place, so what the editor does not touch keeps its bytes
// (json-keep.ts). editor.ts wires them; the core validates the result.

import type { Off, ScenarioDoc, UnitDoc } from "./model";

export type Obj = Record<string, unknown>;
/** events.json as parsed. */
export interface EventsDoc {
  events: Obj[];
  decisions?: Obj[];
  [k: string]: unknown;
}
export type RecordList = "events" | "decisions";
/** A place in the events document: keys and indices from its root. */
export type Path = (string | number)[];

/** Field types of the builder's inputs. */
export type FieldType = "uint" | "int" | "float" | "pct" | "side" | "opt_side" | "hex" | "nation" | "opt_nation" | "key" | "text" | "unit_name" | "opt_uint" | "opt_int" | "id";
type Fields = [string, FieldType][];

/** R-EVT-01 triggers and conditions (scenario.rs `PredicateFile`), leaves. */
export const PREDICATES: Record<string, Fields> = {
  turn: [["turn", "uint"]],
  hex_control: [["hex", "hex"], ["side", "side"]],
  nm_at_most: [["side", "side"], ["pct", "pct"]],
  losses_at_least: [["side", "side"], ["steps", "uint"]],
  unit_near: [["side", "side"], ["hex", "hex"], ["km", "uint"]],
  supply_at_hex: [["hex", "hex"], ["side", "side"], ["min", "uint"]],
  control_changed: [["hex", "hex"], ["to_side", "opt_side"]],
  nation_ceasefire: [["nation", "nation"]],
  nation_losses: [["nation", "nation"], ["steps", "uint"]],
  nation_objectives_lost: [["nation", "nation"], ["count", "opt_uint"]],
  force_ratio: [["side", "side"], ["nation", "nation"], ["km", "uint"], ["ratio_pct", "uint"]],
};
/** Composite predicates: `of` is a list (`any_of`, `all_of`) or one predicate (`not`). */
export const GROUPS = ["any_of", "all_of", "not"] as const;
export const PREDICATE_KINDS = [...Object.keys(PREDICATES), ...GROUPS];

/** R-EVT-01 effects (scenario.rs `EffectFile`); `reinforcements` holds units placed on the map. */
export const EFFECTS: Record<string, Fields> = {
  reinforcements: [],
  mpp: [["side", "side"], ["amount", "int"]],
  nm: [["side", "side"], ["change", "int"]],
  units_morale: [["side", "side"], ["change", "int"], ["nation", "opt_nation"]],
  units_entrenchment: [["side", "side"], ["change", "int"], ["nation", "opt_nation"]],
  units_readiness_penalty: [["side", "side"], ["pct", "pct"], ["nation", "opt_nation"]],
  shift_last_turn: [["turns", "int"]],
  set_last_turn: [["turn", "uint"]],
  open_exits: [["side", "side"]],
  message: [["key", "key"]],
  withdraw_unit: [["side", "side"], ["name", "unit_name"]],
  destroy_bridge: [["a", "hex"], ["b", "hex"]],
  objective_income_mod: [["hex", "hex"], ["mult", "float"], ["phases", "uint"]],
  distant_blockade: [["side", "side"], ["mpp", "uint"], ["phases", "uint"]],
  nation_ceasefire: [["nation", "nation"]],
  open_border: [["side", "side"], ["nation", "nation"]],
};
export const EFFECT_KINDS = Object.keys(EFFECTS);

/** What new records are made from: the scenario's first turn, first side, a hex and a nation. */
export interface Context {
  startTurn: number;
  side: number;
  hex: Off;
  nation: string;
}

export function contextOf(scn: ScenarioDoc): Context {
  const side = scn.sides[0]?.id ?? 0;
  const u = scn.units.find((x) => x.side === side) ?? scn.units[0];
  const nation = scn.units.map((x) => x.nation).find((n): n is string => typeof n === "string") ?? ((scn.nations as { id: string }[] | undefined)?.[0]?.id ?? "");
  return { startTurn: Number(scn.start_turn ?? 1), side, hex: u ? [u.hex[0], u.hex[1]] : [0, 0], nation };
}

function blank(t: FieldType, c: Context): unknown {
  switch (t) {
    case "side":
      return c.side;
    case "hex":
      return [c.hex[0], c.hex[1]];
    case "nation":
      return c.nation;
    case "pct":
      return 10;
    case "float":
      return 1;
    case "uint":
      return 1;
    case "int":
      return 0;
    case "key":
    case "text":
    case "unit_name":
      return "";
    default:
      return undefined; // optional: left out
  }
}

/** A new predicate of a kind; fields the old one shares by name and type are kept (switching the kind keeps the side and hex). */
export function newPredicate(kind: string, c: Context, old?: Obj): Obj {
  if (kind === "any_of" || kind === "all_of") {
    const kept = old && (old.kind === "any_of" || old.kind === "all_of") ? (old.of as Obj[]) : old && old.kind !== "not" ? [old] : [{ kind: "turn", turn: c.startTurn + 1 }];
    return { kind, of: kept };
  }
  if (kind === "not") return { kind, of: old && !GROUPS.includes(old.kind as (typeof GROUPS)[number]) ? old : { kind: "turn", turn: c.startTurn + 1 } };
  return fill(kind, PREDICATES[kind] ?? [], c, old, kind === "turn" ? { turn: c.startTurn + 1 } : {});
}

export function newEffect(kind: string, c: Context, old?: Obj): Obj {
  if (kind === "reinforcements") return { kind, units: [] };
  return fill(kind, EFFECTS[kind] ?? [], c, old, kind === "message" ? { key: "" } : {});
}

function fill(kind: string, fields: Fields, c: Context, old: Obj | undefined, preset: Obj): Obj {
  const out: Obj = { kind };
  const oldFields = old ? [...(PREDICATES[String(old.kind)] ?? []), ...(EFFECTS[String(old.kind)] ?? [])] : [];
  for (const [name, type] of fields) {
    const kept = old && oldFields.some(([n, t]) => n === name && t === type) ? old[name] : undefined;
    const v = kept ?? preset[name] ?? blank(type, c);
    if (v !== undefined) out[name] = v;
  }
  return out;
}

export function getAt(doc: unknown, path: Path): unknown {
  let v = doc;
  for (const k of path) {
    if (v === null || typeof v !== "object") return undefined;
    v = (v as Record<string | number, unknown>)[k];
  }
  return v;
}

/** Event keys in the order hand-written files use; a new key goes to its place. */
const EVENT_ORDER = ["id", "_comment", "important", "window", "window_group", "repeatable", "phase_of", "trigger", "conditions", "effects"];
const DECISION_ORDER = ["id", "_comment", "side", "title", "text", "from_turn", "until_turn", "cost", "effects", "ai"];

/** Sets `obj[key]` in place; a new key is inserted after the nearest present key before it in `order`. */
export function setOrdered(obj: Obj, key: string, value: unknown, order: string[]) {
  if (value === undefined) {
    delete obj[key];
    return;
  }
  if (key in obj || !order.includes(key)) {
    obj[key] = value;
    return;
  }
  const before = order.slice(0, order.indexOf(key)).filter((k) => k in obj);
  const keys = Object.keys(obj);
  const at = before.length ? keys.indexOf(before[before.length - 1]!) + 1 : 0;
  const entries = Object.entries(obj);
  entries.splice(at, 0, [key, value]);
  for (const k of keys) delete obj[k];
  for (const [k, v] of entries) obj[k] = v;
}

/** Sets the value at `path` (`undefined` removes an object key); keys of events and decisions keep the file order. */
export function setAt(doc: EventsDoc, path: Path, value: unknown) {
  const parent = getAt(doc, path.slice(0, -1));
  const key = path[path.length - 1]!;
  if (Array.isArray(parent) && typeof key === "number") {
    if (value === undefined) parent.splice(key, 1);
    else parent[key] = value;
    return;
  }
  if (!parent || typeof parent !== "object") return;
  const o = parent as Obj;
  const record = path.length === 3 && (path[0] === "events" || path[0] === "decisions");
  if (record) setOrdered(o, String(key), value, path[0] === "events" ? EVENT_ORDER : DECISION_ORDER);
  else if (value === undefined) delete o[String(key)];
  else o[String(key)] = value;
}

/**
 * Sets a value under objects that may be missing (`window`, `cost`, `ai`):
 * they are made on the way; one left empty by a removal goes too.
 */
export function setDeep(doc: EventsDoc, path: Path, value: unknown) {
  for (let k = 3; k < path.length; k++) {
    const sub = path.slice(0, k);
    if (getAt(doc, sub) === undefined) {
      if (value === undefined) return;
      setAt(doc, sub, {});
    }
  }
  setAt(doc, path, value);
  if (value !== undefined) return;
  for (let k = path.length - 1; k >= 3; k--) {
    const sub = path.slice(0, k);
    const o = getAt(doc, sub);
    if (o && typeof o === "object" && !Array.isArray(o) && !Object.keys(o).length) setAt(doc, sub, undefined);
    else break;
  }
}

/** Removes the array item at `path`. */
export function removeAt(doc: EventsDoc, path: Path) {
  const parent = getAt(doc, path.slice(0, -1));
  const i = path[path.length - 1];
  if (Array.isArray(parent) && typeof i === "number" && i >= 0 && i < parent.length) parent.splice(i, 1);
}

/** Moves the array item at `path` by `dir` (−1 up, +1 down); `false` at an end. */
export function moveAt(doc: EventsDoc, path: Path, dir: -1 | 1): boolean {
  const parent = getAt(doc, path.slice(0, -1));
  const i = path[path.length - 1];
  if (!Array.isArray(parent) || typeof i !== "number") return false;
  const j = i + dir;
  if (j < 0 || j >= parent.length) return false;
  [parent[i], parent[j]] = [parent[j], parent[i]];
  return true;
}

/** Appends to the list at `path` (made when missing — `conditions`, `decisions`). */
export function pushAt(doc: EventsDoc, path: Path, value: unknown): number {
  let list = getAt(doc, path);
  if (!Array.isArray(list)) {
    list = [];
    setAt(doc, path, list);
  }
  (list as unknown[]).push(value);
  return (list as unknown[]).length - 1;
}

/** The document to edit: the file's, or a new one when the scenario has none. */
export function eventsDoc(events: unknown): EventsDoc {
  const d = events as EventsDoc | undefined;
  return d && Array.isArray(d.events) ? d : { events: [] };
}

const idsOf = (doc: EventsDoc, list: RecordList) => new Set(((doc[list] as Obj[] | undefined) ?? []).map((e) => String(e.id)));

export function freshId(doc: EventsDoc, list: RecordList, base: string): string {
  const ids = idsOf(doc, list);
  if (!ids.has(base)) return base;
  for (let n = 2; ; n++) if (!ids.has(`${base}_${n}`)) return `${base}_${n}`;
}

/** A new event at the end: turn trigger (the second turn), no effects yet. */
export function addEvent(doc: EventsDoc, c: Context): number {
  return pushAt(doc, ["events"], { id: freshId(doc, "events", "event"), trigger: { kind: "turn", turn: c.startTurn + 1 }, effects: [] });
}

/** R-EVT-02: a new decision of the first side: open from the first turn, no cost, no effects. */
export function addDecision(doc: EventsDoc, c: Context, scenarioId: string): number {
  const id = freshId(doc, "decisions", "decision");
  return pushAt(doc, ["decisions"], { id, side: c.side, title: `decision.${scenarioId}.${id}.title`, text: `decision.${scenarioId}.${id}.text`, from_turn: c.startTurn, effects: [] });
}

/** A copy right after the original, under a free id. */
export function copyRecord(doc: EventsDoc, list: RecordList, i: number): number | null {
  const l = doc[list] as Obj[] | undefined;
  const e = l?.[i];
  if (!l || !e) return null;
  const copy = JSON.parse(JSON.stringify(e)) as Obj;
  copy.id = freshId(doc, list, `${String(e.id)}_copy`);
  l.splice(i + 1, 0, copy);
  return i + 1;
}

/**
 * The first turn the record can fire on (for «Проверить в игре» on its turn):
 * every `turn` the trigger and conditions require — the latest of `all_of`
 * and of the conditions, the earliest of `any_of` branches; `null` when it
 * does not depend on the turn. A decision opens on `from_turn`.
 */
export function eventTurn(e: Obj): number | null {
  if (typeof e.from_turn === "number") return e.from_turn;
  if (e.side !== undefined && e.trigger === undefined) return 1;
  const of = (p: unknown): number | null => {
    if (!p || typeof p !== "object") return null;
    const o = p as Obj;
    if (o.kind === "turn") return Number(o.turn);
    if (o.kind === "all_of") return maxOf(((o.of as unknown[]) ?? []).map(of));
    if (o.kind === "any_of") {
      const ts = ((o.of as unknown[]) ?? []).map(of);
      return ts.length && ts.every((t) => t !== null) ? Math.min(...(ts as number[])) : null;
    }
    return null;
  };
  return maxOf([of(e.trigger), ...((e.conditions as unknown[]) ?? []).map(of)]);
}

const maxOf = (ts: (number | null)[]) => {
  const n = ts.filter((t): t is number => t !== null);
  return n.length ? Math.max(...n) : null;
};

/** Where a reinforcement lives: a unit of a `reinforcements` effect of an event or decision. */
export interface ReinfRef {
  list: RecordList;
  record: number;
  effect: number;
  unit: number;
}

export const refPath = (r: ReinfRef): Path => [r.list, r.record, "effects", r.effect, "units", r.unit];

export interface Reinforcement {
  ref: ReinfRef;
  unit: UnitDoc;
  /** The record's first turn (see `eventTurn`), `null` — not by turn. */
  turn: number | null;
  id: string;
}

/** Every reinforcement of the document, in file order. */
export function reinforcements(doc: EventsDoc): Reinforcement[] {
  const out: Reinforcement[] = [];
  for (const list of ["events", "decisions"] as const) {
    ((doc[list] as Obj[] | undefined) ?? []).forEach((e, record) => {
      ((e.effects as Obj[] | undefined) ?? []).forEach((f, effect) => {
        if (f.kind !== "reinforcements") return;
        ((f.units as UnitDoc[] | undefined) ?? []).forEach((u, unit) => out.push({ ref: { list, record, effect, unit }, unit: u, turn: eventTurn(e), id: String(e.id) }));
      });
    });
  }
  return out;
}

export const sameRef = (a: ReinfRef | null, b: ReinfRef | null) => !!a && !!b && a.list === b.list && a.record === b.record && a.effect === b.effect && a.unit === b.unit;

export function reinforcementsAt(doc: EventsDoc, [c, r]: Off): Reinforcement[] {
  return reinforcements(doc).filter((x) => x.unit.hex[0] === c && x.unit.hex[1] === r);
}

export function unitOf(doc: EventsDoc, ref: ReinfRef): UnitDoc | undefined {
  return getAt(doc, refPath(ref)) as UnitDoc | undefined;
}

/** An event that only brings units on a turn: `turn` trigger, no conditions, the side's phase or any. */
function plainTurnEvent(e: Obj, turn: number, side: number): boolean {
  const t = e.trigger as Obj | undefined;
  const conditions = (e.conditions as unknown[] | undefined) ?? [];
  return t?.kind === "turn" && Number(t.turn) === turn && !conditions.length && (e.phase_of === undefined || e.phase_of === side) && ((e.effects as Obj[] | undefined) ?? []).some((f) => f.kind === "reinforcements");
}

/**
 * R-EVT-01: a unit placed on the map with an arrival turn — into the first
 * event that brings units on that turn (its `reinforcements`), else a new
 * event `reinf_<side>_t<turn>` in the side's phase.
 */
export function placeReinforcement(doc: EventsDoc, unit: UnitDoc, turn: number, sideKey: string): ReinfRef {
  const record = doc.events.findIndex((e) => plainTurnEvent(e, turn, unit.side));
  if (record >= 0) {
    const effects = doc.events[record]!.effects as Obj[];
    const effect = effects.findIndex((f) => f.kind === "reinforcements");
    const units = effects[effect]!.units as UnitDoc[];
    units.push(unit);
    return { list: "events", record, effect, unit: units.length - 1 };
  }
  const id = freshId(doc, "events", `reinf_${sideKey}_t${turn}`);
  doc.events.push({ id, phase_of: unit.side, trigger: { kind: "turn", turn }, effects: [{ kind: "reinforcements", units: [unit] }] });
  return { list: "events", record: doc.events.length - 1, effect: 0, unit: 0 };
}

/** Removes a reinforcement; its effect goes with the last unit, an event the editor made (only that effect, no window) too. */
export function deleteReinforcement(doc: EventsDoc, ref: ReinfRef) {
  const e = (doc[ref.list] as Obj[] | undefined)?.[ref.record];
  const effects = e?.effects as Obj[] | undefined;
  const units = effects?.[ref.effect]?.units as UnitDoc[] | undefined;
  if (!e || !effects || !units || !units[ref.unit]) return;
  units.splice(ref.unit, 1);
  if (units.length) return;
  effects.splice(ref.effect, 1);
  if (ref.list === "events" && !effects.length && !e.window && !e.important && !e._comment) (doc.events as Obj[]).splice(ref.record, 1);
}

/**
 * The arrival turn of a reinforcement: the only unit of a plain turn event
 * changes that event's turn; any other moves to an event of the new turn
 * (as `placeReinforcement`). Returns where the unit is now.
 */
export function setArrival(doc: EventsDoc, ref: ReinfRef, turn: number, sideKey: string): ReinfRef {
  const e = (doc[ref.list] as Obj[] | undefined)?.[ref.record];
  const u = unitOf(doc, ref);
  if (!e || !u) return ref;
  const all = ((e.effects as Obj[]) ?? []).filter((f) => f.kind === "reinforcements").flatMap((f) => (f.units as unknown[]) ?? []);
  if (ref.list === "events" && plainTurnEvent(e, Number((e.trigger as Obj).turn), u.side) && all.length === 1) {
    (e.trigger as Obj).turn = turn;
    return ref;
  }
  deleteReinforcement(doc, ref);
  return placeReinforcement(doc, u, turn, sideKey);
}

/** Every hex the record names (fields `hex`, `a`, `b` at any depth, units' hexes) — drawn on the map. */
export function recordHexes(e: unknown): Off[] {
  const out: Off[] = [];
  const walk = (v: unknown, key?: string) => {
    if (Array.isArray(v)) {
      if ((key === "hex" || key === "a" || key === "b") && v.length === 2 && v.every((x) => typeof x === "number")) out.push([v[0] as number, v[1] as number]);
      else v.forEach((x) => walk(x));
    } else if (v && typeof v === "object") for (const [k, x] of Object.entries(v)) walk(x, k);
  };
  walk(e);
  return out;
}

/** Parses an input of the builder; `{ok: false}` — refuse the edit. `undefined` value removes an optional field. */
export function parseInput(raw: string, type: FieldType): { ok: true; value: unknown } | { ok: false } {
  const v = raw.trim();
  const int = (min: number, max = Number.MAX_SAFE_INTEGER) => {
    const n = Number(v);
    return v !== "" && Number.isInteger(n) && n >= min && n <= max ? { ok: true as const, value: n } : { ok: false as const };
  };
  switch (type) {
    case "uint":
      return int(0);
    case "int":
      return int(-1_000_000);
    case "pct":
      return int(0, 100);
    case "opt_uint":
      return v === "" ? { ok: true, value: undefined } : int(0);
    case "opt_int":
      return v === "" ? { ok: true, value: undefined } : int(-1_000_000);
    case "id":
      return /^[A-Za-z0-9_]{1,64}$/.test(v) ? { ok: true, value: v } : { ok: false };
    case "float": {
      const n = Number(v);
      return v !== "" && Number.isFinite(n) && n >= 0 ? { ok: true, value: n } : { ok: false };
    }
    case "side":
      return int(0, 255);
    case "opt_side":
      return v === "" ? { ok: true, value: undefined } : int(0, 255);
    case "hex": {
      const m = /^\[?\s*(-?\d+)\s*[, ]\s*(-?\d+)\s*\]?$/.exec(v);
      return m ? { ok: true, value: [Number(m[1]), Number(m[2])] } : { ok: false };
    }
    case "opt_nation":
      return { ok: true, value: v === "" ? undefined : v };
    case "nation":
    case "key":
    case "unit_name":
      return v ? { ok: true, value: v } : { ok: false };
    default:
      return { ok: true, value: v === "" ? undefined : v };
  }
}

/** A short line for the list: the trigger in words (`ru` keys `editor.evt.pred.*`). */
export function predicateText(p: unknown, ru: Record<string, string>, sideName: (s: number) => string): string {
  if (!p || typeof p !== "object") return "?";
  const o = p as Obj;
  const t = (k: string) => ru[k] ?? k;
  const kind = String(o.kind);
  if (kind === "any_of" || kind === "all_of") return `${t(`editor.evt.pred.${kind}`)} (${((o.of as unknown[]) ?? []).map((q) => predicateText(q, ru, sideName)).join("; ")})`;
  if (kind === "not") return `${t("editor.evt.pred.not")} (${predicateText(o.of, ru, sideName)})`;
  const vars = Object.entries(o)
    .filter(([k]) => k !== "kind")
    .map(([k, v]) => (k === "side" || k === "to_side" ? sideName(Number(v)) : Array.isArray(v) ? `[${v.join(", ")}]` : String(v)));
  return `${t(`editor.evt.pred.${kind}`)} ${vars.join(" · ")}`.trim();
}
