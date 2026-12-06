import { describe, expect, it } from "vitest";

import { COACH_KEY, coachStep, markDone, parseCoach, type CoachContext } from "./coach";

const ctx = (c: Partial<CoachContext> = {}): CoachContext => ({ playerToAct: true, enemyPhase: false, selected: false, moves: 0, targets: 0, acted: false, readyUnits: 4, ...c });

describe("first-battle tutorial: goal → select → move → fire → end of phase → enemy phase (T-UI-01, 2026-12-06)", () => {
  it("t_ui_01_tutorial_steps_wait_for_their_moment", () => {
    let s = parseCoach(null);
    expect(coachStep(s, ctx())).toBe("goal");
    expect(coachStep(s, ctx({ playerToAct: false }))).toBe(null);
    expect(coachStep(s, ctx({ playerToAct: false, enemyPhase: true })), "the enemy tip comes after the end-of-phase one").toBe(null);
    s = markDone(s, "goal");
    expect(coachStep(s, ctx())).toBe("select");
    s = markDone(s, "select");
    expect(coachStep(s, ctx())).toBe(null);
    expect(coachStep(s, ctx({ selected: true, moves: 5 }))).toBe("move");
    expect(coachStep(s, ctx({ selected: true, moves: 5, targets: 1 }))).toBe("fire");
    s = markDone(markDone(s, "move"), "fire");
    // P1 2026-12-06: the step stands in for the hint line, so only once every unit has acted.
    expect(coachStep(s, ctx({ acted: true })), "not over the next unit's hint").toBe(null);
    expect(coachStep(s, ctx({ readyUnits: 0 }))).toBe("end_phase");
    s = markDone(s, "end_phase");
    expect(coachStep(s, ctx({ acted: true }))).toBe(null);
    expect(coachStep(s, ctx({ playerToAct: false, enemyPhase: true }))).toBe("enemy");
    s = markDone(s, "enemy");
    expect(s.done).toHaveLength(6);
    expect(coachStep(s, ctx({ playerToAct: false, enemyPhase: true }))).toBe(null);
  });

  it("remembered under a new key: parsed from storage, off when all seen or dismissed, bad data ignored", () => {
    expect(COACH_KEY).toBe("cl.tac.coach.v2");
    expect(parseCoach('{"done":["goal","select","move","fire","end_phase","enemy"]}').off).toBe(true);
    expect(parseCoach('{"done":["select","end","bogus"],"off":false}')).toEqual({ done: ["select"], off: false });
    expect(parseCoach("{not json")).toEqual({ done: [], off: false });
    expect(coachStep({ done: [], off: true }, ctx())).toBe(null);
  });
});
