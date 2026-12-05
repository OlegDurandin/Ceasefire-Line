import { describe, expect, it } from "vitest";

import { decodeSave, difficultyOptions, encodeSave, savedOptions } from "./save";

describe("save (R-UI-05, R-UI-03 facing)", () => {
  it("round-trips commands and facing", () => {
    const text = encodeSave('[{"type":"end_phase"}]', new Map([[3, "right"], [7, "left"]]));
    const s = decodeSave(text)!;
    expect(s.commands).toEqual([{ type: "end_phase" }]);
    expect([...s.facing]).toEqual([[3, "right"], [7, "left"]]);
    expect(s.ai).toBeNull();
  });

  it("keeps the side the AI plays (R-AI-01)", () => {
    expect(decodeSave(encodeSave("[]", new Map(), 1))!.ai).toBe(1);
    expect(decodeSave(encodeSave("[]", new Map(), 1, 4242))!.aiSeed).toBe(4242);
    expect(decodeSave('{"commands":[],"ai":"x"}')!.ai).toBeNull();
  });

  it("loads an old save (bare command array) with default facing", () => {
    const s = decodeSave('[{"type":"end_phase"}]')!;
    expect(s.commands).toHaveLength(1);
    expect(s.facing.size).toBe(0);
    expect(s.replay).toBeNull();
  });

  it("saves the completed replay and rejects ranges outside the journal", () => {
    const replay = { draft: null, last: { start: 0, end: 1, side: 0, viewer: 1, facing: [[1, "left"]] as [number, "left"][] } };
    expect(decodeSave(encodeSave('[{"type":"end_phase"}]', new Map(), null, null, undefined, null, 0, replay))!.replay).toEqual(replay);
    expect(decodeSave(JSON.stringify({ commands: [], replay }))!.replay).toBeNull();
    replay.last.viewer = replay.last.side;
    expect(decodeSave(JSON.stringify({ commands: [{}], replay }))!.replay).toBeNull();
  });

  it("drops bad facing entries and rejects non-saves", () => {
    const s = decodeSave('{"commands":[],"facing":{"1":"up","x":"left","2":"right"}}')!;
    expect([...s.facing]).toEqual([[2, "right"]]);
    expect(decodeSave("{}")).toBeNull();
    expect(decodeSave("not json")).toBeNull();
  });

  it("R-MODE-02: keeps the difficulty level, the core's options and the list's meta; older saves read none", () => {
    const s = decodeSave(encodeSave("[]", new Map(), 1, 7, { level: "veteran", options: '{"income_bonus_pct":{"1":10},"exp_bonus":{"1":1}}' }, { turn: 4, side: 0 }))!;
    expect(s.difficulty).toEqual({ level: "veteran", options: '{"income_bonus_pct":{"1":10},"exp_bonus":{"1":1}}' });
    expect(savedOptions(s)).toBe('{"income_bonus_pct":{"1":10},"exp_bonus":{"1":1}}');
    expect(s.meta).toEqual({ turn: 4, side: 0 });
    const old = decodeSave('{"commands":[],"ai":1}')!;
    expect(old.difficulty).toEqual({ level: null, options: null });
    expect(old.aiBonus).toBe(0);
    expect(savedOptions(old)).toBeUndefined();
    expect(old.meta).toBeNull();
    expect(decodeSave('{"commands":[],"aiBonus":5000}')!.aiBonus).toBe(0);
  });

  it("R-ECO-01: a save from before the levels replays with its income bonus only", () => {
    const old = decodeSave('{"commands":[],"ai":1,"aiBonus":25}')!;
    expect(old.aiBonus).toBe(25);
    expect(savedOptions(old)).toBe('{"income_bonus_pct":{"1":25}}');
    // Resumed and saved again, it keeps the bonus.
    expect(decodeSave(encodeSave("[]", new Map(), 1, null, undefined, null, 25))!.aiBonus).toBe(25);
  });

  it("R-MODE-02: new-game options — all bonuses of the level for the AI's side; none for hotseat or «Обычный»", () => {
    const veteran = { id: "veteran", sc_pct: 50, income_bonus_pct: 10, exp_bonus: 1, spotting_bonus: 1 };
    expect(difficultyOptions(1, veteran)).toBe('{"income_bonus_pct":{"1":10},"exp_bonus":{"1":1},"spotting_bonus":{"1":1}}');
    expect(difficultyOptions(null, veteran)).toBeUndefined();
    expect(difficultyOptions(1, { id: "intermediate", sc_pct: 0, income_bonus_pct: 0, exp_bonus: 0, spotting_bonus: 0 })).toBeUndefined();
    // Level 1: the AI's MPP −20%, the player's (other) side +1 star.
    const green = { id: "green", sc_pct: -100, income_bonus_pct: -20, exp_bonus: 0, player_exp_bonus: 1, spotting_bonus: 0 };
    expect(difficultyOptions(1, green)).toBe('{"income_bonus_pct":{"1":-20},"exp_bonus":{"0":1,"1":0},"spotting_bonus":{"1":0}}');
    expect(difficultyOptions(0, green)).toBe('{"income_bonus_pct":{"0":-20},"exp_bonus":{"0":0,"1":1},"spotting_bonus":{"0":0}}');
    // GDD rev 264: the AI's readiness bonus.
    const expert = { id: "expert", sc_pct: 100, income_bonus_pct: 20, exp_bonus: 1, spotting_bonus: 2, readiness_bonus_pct: 10, ai_nm_weight: 0.2 };
    expect(difficultyOptions(1, expert)).toBe('{"income_bonus_pct":{"1":20},"exp_bonus":{"1":1},"spotting_bonus":{"1":2},"readiness_bonus_pct":{"1":10}}');
  });
});
