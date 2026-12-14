import { describe, expect, it } from "vitest";

import type { MapDoc, ScenarioDoc } from "./model";
import { clearSession, phasesBefore, playtestDocs, playtestParams, playtestSaveKey, playtestTarget, readSession, sessionKey, writeSession, type StorageLike } from "./session";

const memory = (): StorageLike & { data: Map<string, string> } => {
  const data = new Map<string, string>();
  return { data, getItem: (k) => data.get(k) ?? null, setItem: (k, v) => void data.set(k, v), removeItem: (k) => void data.delete(k) };
};
const broken = (): StorageLike => {
  throw new Error("SecurityError");
};

const docs = () => ({
  map: { width: 1, height: 1, legend: {}, terrain: ["p"], control_legend: {}, control: ["."], roads: [], canals: [], bridges: [] } as MapDoc,
  scn: { sides: [{ id: 0, key: "isr" }], units: [{ class: "tank", side: 0, hex: [0, 0], morale_pct: 85, _comment: "x" }] } as ScenarioDoc,
});

describe("editor session", () => {
  it("R-UI-01: keeps unsaved documents for the play test and the way back", () => {
    const m = memory();
    expect(readSession(() => m, "golan67")).toBe(null);
    expect(writeSession(() => m, "golan67", docs())).toBe(true);
    expect(m.data.has(sessionKey("golan67"))).toBe(true);
    expect(readSession(() => m, "golan67")).toEqual(docs());
    expect(readSession(() => m, "sinai67")).toBe(null);
    const files = { scenario: "{}", map: "{}" };
    expect(playtestDocs(() => m, "golan67", files)).toEqual({ scenario: JSON.stringify(docs().scn), map: JSON.stringify(docs().map), edited: true });
    expect(playtestDocs(() => m, "sinai67", files)).toEqual({ ...files, edited: false });
    clearSession(() => m, "golan67");
    expect(readSession(() => m, "golan67")).toBe(null);
  });

  it("stage 6 step 3: events and briefing ride along when the editor keeps them", () => {
    const m = memory();
    const more = { ...docs(), events: { events: [] }, briefing: { roles: { isr: "briefing.x.role.isr" } } };
    expect(writeSession(() => m, "golan67", more)).toBe(true);
    expect(readSession(() => m, "golan67")).toEqual(more);
    const p = playtestDocs(() => m, "golan67", { scenario: "{}", map: "{}" });
    expect(p.events).toBe(JSON.stringify(more.events));
    expect(p.briefing).toBe(JSON.stringify(more.briefing));
  });

  it("stage 6 step 6: the scenario's own texts ride along too, both languages or none", () => {
    const m = memory();
    const texts = { ru: { "briefing.x.title": "Заголовок" }, en: { "briefing.x.title": "Title" } };
    expect(writeSession(() => m, "golan67", { ...docs(), texts })).toBe(true);
    expect(readSession(() => m, "golan67")?.texts).toEqual(texts);
    expect(playtestDocs(() => m, "golan67", { scenario: "{}", map: "{}" }).texts).toEqual(texts);
    m.setItem(sessionKey("golan67"), JSON.stringify({ ...docs(), texts: { ru: {} } }));
    expect(readSession(() => m, "golan67")).not.toHaveProperty("texts");
  });

  it("R-UI-01: without storage nothing is kept and nothing throws", () => {
    expect(writeSession(broken, "golan67", docs())).toBe(false);
    expect(readSession(broken, "golan67")).toBe(null);
    expect(() => clearSession(broken, "golan67")).not.toThrow();
    const m = memory();
    m.setItem(sessionKey("golan67"), "{not json");
    expect(readSession(() => m, "golan67")).toBe(null);
  });

  it("R-UI-01: a play test is a new hotseat game with its own autosave", () => {
    expect(playtestParams("golan67")).toEqual({ scenario: "golan67", vs: "hotseat", playtest: "1" });
    expect(playtestSaveKey("golan67").startsWith("cl.save.")).toBe(false);
  });

  it("stage 6 step 5: a play test on an event's turn starts one phase before that turn's phase", () => {
    const params = playtestParams("golan67", { turn: 3, side: 1 });
    expect(params).toEqual({ scenario: "golan67", vs: "hotseat", playtest: "1", turn: "3", side: "1" });
    expect(playtestTarget(new URLSearchParams(params))).toEqual({ turn: 3, side: 1 });
    expect(playtestTarget(new URLSearchParams({ turn: "2" }))).toEqual({ turn: 2 });
    expect(playtestTarget(new URLSearchParams({ turn: "x" }))).toBeNull();
    expect(playtestTarget(new URLSearchParams({}))).toBeNull();
    // Two sides 0, 1; turn 1, side 0 now. Turn 3, the first phase → stand at turn 2, side 1: three phases.
    expect(phasesBefore({ turn: 1, active_side: 0 }, [0, 1], { turn: 3 })).toBe(3);
    // Turn 3, side 1's phase → stand at turn 3, side 0: four phases.
    expect(phasesBefore({ turn: 1, active_side: 0 }, [0, 1], { turn: 3, side: 1 })).toBe(4);
    // The next phase or a past one: nothing to end.
    expect(phasesBefore({ turn: 1, active_side: 0 }, [0, 1], { turn: 1, side: 1 })).toBe(0);
    expect(phasesBefore({ turn: 4, active_side: 1 }, [0, 1], { turn: 2 })).toBe(0);
  });
});
