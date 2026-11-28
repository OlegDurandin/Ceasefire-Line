import { describe, expect, it } from "vitest";

import { decodeSave, encodeSave, gameOptions } from "./save";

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
  });

  it("drops bad facing entries and rejects non-saves", () => {
    const s = decodeSave('{"commands":[],"facing":{"1":"up","x":"left","2":"right"}}')!;
    expect([...s.facing]).toEqual([[2, "right"]]);
    expect(decodeSave("{}")).toBeNull();
    expect(decodeSave("not json")).toBeNull();
  });

  it("keeps the AI's income bonus and the list's meta; older saves read 0 and none (R-ECO-01)", () => {
    const s = decodeSave(encodeSave("[]", new Map(), 1, 7, -20, { turn: 4, side: 0 }))!;
    expect(s.aiBonus).toBe(-20);
    expect(s.meta).toEqual({ turn: 4, side: 0 });
    const old = decodeSave('{"commands":[],"ai":1}')!;
    expect(old.aiBonus).toBe(0);
    expect(old.meta).toBeNull();
    expect(decodeSave('{"commands":[],"aiBonus":5000}')!.aiBonus).toBe(0);
  });

  it("new-game options for the core: the bonus of the AI's side only", () => {
    expect(gameOptions(1, 25)).toBe('{"income_bonus_pct":{"1":25}}');
    expect(gameOptions(1, 0)).toBeUndefined();
    expect(gameOptions(null, 25)).toBeUndefined();
  });
});
