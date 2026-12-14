import { describe, expect, it } from "vitest";

import { hintThresholds, outcome, winnerByDate, type SimRun } from "./thresholds";

const T = [
  { side: 0, decisive: 30, victory: 10 },
  { side: 1, decisive: 20, victory: 5 },
];

describe("threshold hint (R-NM-02, stage 6 step 4)", () => {
  it("the winner by date as the core: margins from each side, decisive first, file order", () => {
    expect(winnerByDate(10, T)).toBe(0);
    expect(winnerByDate(9, T)).toBeNull();
    expect(winnerByDate(-5, T)).toBe(1);
    // Overlapping zones: side 0's ordinary win, side 1's decisive one decides.
    const overlap = [
      { side: 0, decisive: 50, victory: -10 },
      { side: 1, decisive: 0, victory: 0 },
    ];
    expect(winnerByDate(-3, overlap)).toBe(1);
    expect(winnerByDate(10, overlap)).toBe(0);
  });

  it("side 0's share with half the draws counts the sudden-death games", () => {
    const run: SimRun = { runs: 10, vp_margins_by_date: [40, 20, 0, 0, -10, -30], sudden_death_share: 0.4, sudden_death_wins: [0.2, 0.1] };
    // Side 0: 2 by NM + 2 by date; draws: 1 by NM + 2 by date.
    expect(outcome(run, T)).toEqual({ share0: (4 + 1.5) / 10, draws: 0.3 });
  });

  it("in the corridor: ordinary thresholds kept, decisive ones at the top quarter of each side's wins", () => {
    const margins = [-40, -30, -20, -15, -10, -8, 0, 12, 14, 16, 20, 25, 35, 45];
    const run: SimRun = { runs: margins.length, vp_margins_by_date: margins, sudden_death_share: 0, sudden_death_wins: [0, 0] };
    const { hint, sides } = hintThresholds(run, T);
    expect(hint.now.share0).toBeCloseTo((7 + 0.5) / 14);
    expect(hint.suggested.map((t) => t.victory)).toEqual([10, 5]);
    // Side 0 wins: 45 35 25 20 16 14 12 → top quarter (2 of 7) from 35.
    expect(sides[0]).toMatchObject({ winsByDate: 7, decisive: 35 });
    // Side 1 wins (its margins): 40 30 20 15 10 8 → 2 of 6 from 30.
    expect(sides[1]).toMatchObject({ winsByDate: 6, decisive: 30 });
    expect(hint.suggested.map((t) => t.decisive)).toEqual([35, 30]);
    expect(hint.noShift).toBe(false);
  });

  it("out of the corridor: the smallest move of one ordinary threshold", () => {
    // Side 0 wins 7 of 10 at 10.
    const margins = [-20, -15, -10, 11, 12, 13, 14, 15, 16, 17];
    const run: SimRun = { runs: 10, vp_margins_by_date: margins, sudden_death_share: 0, sudden_death_wins: [0, 0] };
    const { hint, sides } = hintThresholds(run, T);
    expect(hint.now.share0).toBeCloseTo(0.7);
    // 12 → 0.65, 13 → 0.6, 14 → 4 wins + 3 draws = 0.55 with 30% draws.
    expect(hint.suggested[0]).toEqual({ side: 0, victory: 14, decisive: 17 });
    expect(hint.suggested[1]!.victory).toBe(5);
    expect(hint.after).toEqual({ share0: 0.55, draws: 0.3 });
    // Side 0's wins at 14: 17 16 15 14 → the top quarter from 17.
    expect(sides[0]).toMatchObject({ winsByDate: 4, decisive: 17, topShare: 0.25 });
    expect(hint.noShift).toBe(false);
  });

  it("no single move fits: told so, the thresholds as they are", () => {
    const run: SimRun = { runs: 4, vp_margins_by_date: [50, 60, 70, 80], sudden_death_share: 0, sudden_death_wins: [0, 0] };
    const { hint } = hintThresholds(run, T);
    expect(hint.noShift).toBe(true);
    expect(hint.suggested.map((t) => t.victory)).toEqual([10, 5]);
  });
});
