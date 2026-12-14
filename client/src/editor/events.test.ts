import { readFileSync, readdirSync } from "node:fs";

import { describe, expect, it } from "vitest";

import {
  EFFECTS,
  PREDICATES,
  addDecision,
  addEvent,
  contextOf,
  copyRecord,
  deleteReinforcement,
  eventTurn,
  eventsDoc,
  getAt,
  moveAt,
  newEffect,
  newPredicate,
  parseInput,
  placeReinforcement,
  recordHexes,
  reinforcements,
  setArrival,
  setDeep,
  type EventsDoc,
  type Obj,
  type Path,
} from "./events";
import { eventsTabHtml } from "./events-form";
import { keepFormat } from "./json-keep";
import type { ScenarioDoc } from "./model";

const scenarios = new URL("../../../data/scenarios/", import.meta.url);
const ids = readdirSync(scenarios, { withFileTypes: true })
  .filter((d) => d.isDirectory())
  .map((d) => d.name);
const text = (id: string, f: string) => readFileSync(new URL(`${id}/${f}`, scenarios), "utf8");
const golanScn = () => JSON.parse(text("golan67", "scenario.json")) as ScenarioDoc;
const unit = (side: number, hex: [number, number]) => ({ class: "tank", side, hex, morale_pct: 80 });

/** Every field the builder shows, written back with its own value (as an input's change does). */
function touchAll(doc: EventsDoc) {
  const visit = (v: unknown, path: Path) => {
    if (!v || typeof v !== "object") return;
    if (Array.isArray(v)) return v.forEach((x, i) => visit(x, [...path, i]));
    const o = v as Obj;
    const fields = [...(PREDICATES[String(o.kind)] ?? []), ...(EFFECTS[String(o.kind)] ?? [])];
    for (const [name] of fields) if (name in o) setDeep(doc, [...path, name], JSON.parse(JSON.stringify(o[name])));
    for (const [k, x] of Object.entries(o)) visit(x, [...path, k]);
  };
  for (const list of ["events", "decisions"] as const) {
    ((doc[list] as Obj[] | undefined) ?? []).forEach((e, i) => {
      for (const k of ["id", "phase_of", "important", "window_group", "side", "title", "text", "from_turn", "until_turn"]) {
        if (k in e) setDeep(doc, [list, i, k], e[k]);
      }
      visit(e, [list, i]);
    });
  }
}

describe("events.json in the editor (stage 6 step 5, R-EVT-01/02)", () => {
  it("acceptance: every scenario's events open in the builder and save with the same bytes", () => {
    expect(ids.length).toBeGreaterThanOrEqual(18);
    for (const id of ids) {
      const t = text(id, "events.json");
      const doc = eventsDoc(JSON.parse(t));
      const scn = JSON.parse(text(id, "scenario.json")) as ScenarioDoc;
      const ctx = { scn, ru: {}, nations: [], unitNames: [], issues: [] };
      for (const list of ["events", "decisions"] as const) {
        ((doc[list] as Obj[] | undefined) ?? []).forEach((_, i) => expect(eventsTabHtml(ctx, doc, list, i)).toContain('id="evb-record"'));
      }
      touchAll(doc);
      expect(keepFormat(t, doc) === t, id).toBe(true);
    }
  });

  it("acceptance: Golan-67 and Sinai-67 — an edit and its reversal give the file's bytes", () => {
    for (const id of ["golan67", "sinai67"]) {
      const t = text(id, "events.json");
      const doc = eventsDoc(JSON.parse(t));
      const path: Path = ["events", 0, "effects", 0, "kind"];
      const kind = getAt(doc, path);
      const old = getAt(doc, path.slice(0, -1)) as Obj;
      setDeep(doc, path.slice(0, -1), newEffect("nm", contextOf(golanScn()), old));
      expect(keepFormat(t, doc)).not.toBe(t);
      setDeep(doc, path.slice(0, -1), old);
      expect(getAt(doc, path)).toBe(kind);
      expect(keepFormat(t, doc)).toBe(t);
    }
  });

  it("a new kind keeps the side and hex; a group wraps the old predicate", () => {
    const c = contextOf(golanScn());
    const old = { kind: "hex_control", hex: [7, 6], side: 1 };
    expect(newPredicate("unit_near", c, old)).toEqual({ kind: "unit_near", side: 1, hex: [7, 6], km: 1 });
    expect(newPredicate("any_of", c, old)).toEqual({ kind: "any_of", of: [old] });
    expect(newPredicate("not", c, old)).toEqual({ kind: "not", of: old });
    expect(newPredicate("turn", c)).toEqual({ kind: "turn", turn: 2 });
    expect(newEffect("units_morale", c, { kind: "nm", side: 1, change: -5 })).toEqual({ kind: "units_morale", side: 1, change: -5 });
    expect(newEffect("reinforcements", c)).toEqual({ kind: "reinforcements", units: [] });
  });

  it("the event's turn: the latest of all_of and conditions, the earliest of any_of", () => {
    const sinai = eventsDoc(JSON.parse(text("sinai67", "events.json")));
    expect(eventTurn(sinai.events[0]!)).toBe(3);
    expect(eventTurn(sinai.events[1]!)).toBeNull();
    const golan = eventsDoc(JSON.parse(text("golan67", "events.json")));
    expect(golan.events.map(eventTurn)).toEqual([3, null, null, 2]);
    expect(eventTurn({ id: "d", side: 0, from_turn: 5 })).toBe(5);
  });

  it("new, copied and moved records; new keys at their place", () => {
    const doc: EventsDoc = { events: [] };
    const c = contextOf(golanScn());
    expect(addEvent(doc, c)).toBe(0);
    expect(addEvent(doc, c)).toBe(1);
    expect(doc.events.map((e) => e.id)).toEqual(["event", "event_2"]);
    expect(copyRecord(doc, "events", 0)).toBe(1);
    expect(doc.events.map((e) => e.id)).toEqual(["event", "event_copy", "event_2"]);
    expect(moveAt(doc, ["events", 2], -1)).toBe(true);
    expect(moveAt(doc, ["events", 0], -1)).toBe(false);
    expect(doc.events.map((e) => e.id)).toEqual(["event", "event_2", "event_copy"]);
    setDeep(doc, ["events", 0, "important"], true);
    setDeep(doc, ["events", 0, "window", "title"], "event.x.title");
    expect(Object.keys(doc.events[0]!)).toEqual(["id", "important", "window", "trigger", "effects"]);
    setDeep(doc, ["events", 0, "window", "title"], undefined);
    expect("window" in doc.events[0]!).toBe(false);
    expect(addDecision(doc, c, "golan67")).toBe(0);
    expect(doc.decisions![0]).toEqual({ id: "decision", side: 0, title: "decision.golan67.decision.title", text: "decision.golan67.decision.text", from_turn: 1, effects: [] });
  });

  it("R-EVT-01: a reinforcement placed on a turn joins that turn's event, else makes one; the arrival turn moves it", () => {
    const doc = eventsDoc(JSON.parse(text("golan67", "events.json")));
    const before = reinforcements(doc).length;
    // Golan-67 `isr_reserves`: turn 3, Israel's phase, reinforcements.
    const joined = placeReinforcement(doc, unit(0, [2, 9]), 3, "isr");
    expect(joined).toEqual({ list: "events", record: 0, effect: 0, unit: 2 });
    const made = placeReinforcement(doc, unit(1, [12, 6]), 3, "syr");
    expect(made.record).toBe(4);
    expect(doc.events[4]).toEqual({ id: "reinf_syr_t3", phase_of: 1, trigger: { kind: "turn", turn: 3 }, effects: [{ kind: "reinforcements", units: [unit(1, [12, 6])] }] });
    expect(reinforcements(doc).length).toBe(before + 2);
    // The only unit of a plain event: the event's turn changes.
    expect(setArrival(doc, made, 4, "syr")).toEqual(made);
    expect((doc.events[4]!.trigger as Obj).turn).toBe(4);
    // One of several: it moves to an event of the new turn, the old one keeps the rest.
    const moved = setArrival(doc, joined, 4, "isr");
    expect(moved.record).toBe(5);
    expect(((doc.events[0]!.effects as Obj[])[0]!.units as unknown[]).length).toBe(2);
    // The last unit of an editor-made event takes the event with it; a window event stays.
    deleteReinforcement(doc, moved);
    expect(doc.events.length).toBe(5);
    expect(reinforcements(doc).map((r) => r.turn)).toEqual([3, 3, 4]);
  });

  it("inputs: hexes in both spellings, required and optional numbers, ids", () => {
    expect(parseInput("7, 6", "hex")).toEqual({ ok: true, value: [7, 6] });
    expect(parseInput("[7,6]", "hex")).toEqual({ ok: true, value: [7, 6] });
    expect(parseInput("7", "hex")).toEqual({ ok: false });
    expect(parseInput("", "opt_uint")).toEqual({ ok: true, value: undefined });
    expect(parseInput("-2", "uint")).toEqual({ ok: false });
    expect(parseInput("-2", "int")).toEqual({ ok: true, value: -2 });
    expect(parseInput("101", "pct")).toEqual({ ok: false });
    expect(parseInput("bad id", "id")).toEqual({ ok: false });
    expect(parseInput("0.5", "float")).toEqual({ ok: true, value: 0.5 });
  });

  it("the record's hexes for the map: fields at any depth", () => {
    const sinai = eventsDoc(JSON.parse(text("sinai67", "events.json")));
    expect(recordHexes(sinai.events[0])).toEqual([[21, 7]]);
    expect(recordHexes(sinai.events[1])).toEqual([[1, 10], [0, 10], [1, 10]]);
  });
});
