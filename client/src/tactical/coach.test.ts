import { describe, expect, it } from "vitest";

import { coachStep, markDone, parseCoach, type CoachContext } from "./coach";

const ctx = (c: Partial<CoachContext> = {}): CoachContext => ({ playerToAct: true, selected: false, moves: 0, targets: 0, acted: false, ...c });

describe("first-time coach: select → move → fire → end of activation", () => {
  it("each tip waits for its moment", () => {
    let s = parseCoach(null);
    expect(coachStep(s, ctx())).toBe("select");
    expect(coachStep(s, ctx({ playerToAct: false }))).toBe(null);
    s = markDone(s, "select");
    expect(coachStep(s, ctx())).toBe(null);
    expect(coachStep(s, ctx({ selected: true, moves: 5 }))).toBe("move");
    expect(coachStep(s, ctx({ selected: true, moves: 5, targets: 1 }))).toBe("fire");
    s = markDone(markDone(s, "move"), "fire");
    expect(coachStep(s, ctx({ acted: true }))).toBe("end");
    s = markDone(s, "end");
    expect(coachStep(s, ctx({ acted: true }))).toBe(null);
  });

  it("remembered: parsed from storage, off when all seen or dismissed, bad data ignored", () => {
    expect(parseCoach('{"done":["select","move","fire","end"]}').off).toBe(true);
    expect(parseCoach('{"done":["select","bogus"],"off":false}')).toEqual({ done: ["select"], off: false });
    expect(parseCoach("{not json")).toEqual({ done: [], off: false });
    expect(coachStep({ done: [], off: true }, ctx())).toBe(null);
  });
});
