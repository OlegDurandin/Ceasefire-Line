import { describe, expect, it } from "vitest";

import { HINT_PLAYERS, hintRequest, hintResult, simCommand } from "./sim-hint";

describe("threshold hint on the dev server (stage 6 step 4, R-NM-02)", () => {
  it("runs and seed in bounds; 500 runs on seed 1 by default", () => {
    expect(hintRequest("golan67", null, null)).toEqual({ scenario: "golan67", runs: 500, seed: 1 });
    expect(hintRequest("golan67", "20", "777")).toEqual({ scenario: "golan67", runs: 20, seed: 777 });
    for (const [id, runs, seed] of [["../x", "10", "1"], ["golan67", "0", "1"], ["golan67", "5000", "1"], ["golan67", "2.5", "1"], ["golan67", "10", "-1"]]) {
      expect(hintRequest(id!, runs!, seed!), `${id} ${runs} ${seed}`).toBeNull();
    }
  });

  it("sim ai-vs-ai v2 against v2 with a JSON report; cargo when no release build", () => {
    const { cmd, args } = simCommand("/nowhere", { scenario: "golan67", runs: 20, seed: 1 }, "/tmp/r.json");
    expect(HINT_PLAYERS).toBe("v2,v2");
    expect(cmd).toBe("cargo");
    expect(args).toEqual(["run", "--release", "-q", "-p", "sim", "--", "ai-vs-ai", "--scenario", "golan67", "--players", "v2,v2", "--runs", "20", "--seed", "1", "--json", "/tmp/r.json"]);
  });

  it("the result keeps what the hint reads", () => {
    expect(hintResult({ runs: 2, vp_margins_by_date: [1, -1], sudden_death_share: 0, wins: [0.5, 0.5], draws: 0, other: 1 })).toEqual({
      runs: 2,
      vp_margins_by_date: [1, -1],
      sudden_death_share: 0,
      sudden_death_wins: [0, 0],
      wins: [0.5, 0.5],
      draws: 0,
    });
  });
});
