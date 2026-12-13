import { describe, expect, it } from "vitest";

import type { MapDoc, ScenarioDoc } from "./model";
import { clearSession, playtestDocs, playtestParams, playtestSaveKey, readSession, sessionKey, writeSession, type StorageLike } from "./session";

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
});
