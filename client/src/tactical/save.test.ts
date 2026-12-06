import { describe, expect, it } from "vitest";

import { clearSave, getBig, MAX_PARTS, parseSave, putBig, readSave, replay, replayUntil, SAVE_KEY, writeSave, type BattleSave, type Replayable } from "./save";
import type { KeyValue } from "./telegram";
import type { TacCommand } from "./types";

/** A CloudStorage-like store: a small value limit, answers asynchronously. */
function memoryKv(limit = 64): KeyValue & { data: Map<string, string> } {
  const data = new Map<string, string>();
  return {
    data,
    limit,
    get: async (k) => data.get(k) ?? null,
    set: async (k, v) => {
      if (v.length > limit) throw new Error("too long");
      data.set(k, v);
    },
    remove: async (k) => void data.delete(k),
  };
}

const move = (unit: number): TacCommand => ({ type: "act", unit, support: null, action: { kind: "move", path: [{ q: 1, r: 2 }, { q: 1, r: 3 }] } });
const save = (cmds: TacCommand[], at = 1): BattleSave => ({ v: 2, mode: "igougo_overwatch", battle: "tel_faher67", seed: "1", cmds, at });

describe("T-UI-03: the unfinished battle in CloudStorage", () => {
  it("a long value is split over keys within the limit and read back", async () => {
    const kv = memoryKv(64);
    const text = "x".repeat(300);
    expect(await putBig(kv, "k", text)).toBe(true);
    expect([...kv.data.keys()].sort()).toEqual(["k", "k_0", "k_1", "k_2", "k_3", "k_4"]);
    expect(await getBig(kv, "k")).toBe(text);
    expect(await putBig(kv, "k", "x".repeat(64 * MAX_PARTS + 1))).toBe(false);
  });

  it("a broken or torn save is ignored", async () => {
    const kv = memoryKv(64);
    await putBig(kv, "k", "y".repeat(100));
    await kv.remove("k_1");
    expect(await getBig(kv, "k")).toBe(null);
    await kv.set("k", "{not json");
    expect(await getBig(kv, "k")).toBe(null);
    expect(parseSave('{"v":3}')).toBe(null);
    expect(parseSave('{"v":2,"battle":"b","seed":"1","cmds":[]}'), "version 2 names its turn order").toBe(null);
    expect(parseSave('{"v":1,"battle":"b","seed":"-1","cmds":[]}')).toBe(null);
  });

  it("writes to every store, reads the newest copy, clears everywhere", async () => {
    const local = memoryKv(1 << 20);
    const cloud = memoryKv(4096);
    const cmds = Array.from({ length: 60 }, (_, i) => move(i));
    await writeSave([local, cloud], save(cmds, 5));
    expect(JSON.stringify(save(cmds)).length).toBeGreaterThan(4096);
    expect((await readSave([cloud]))?.cmds).toEqual(cmds);
    // The cloud's copy is newer (played on another device).
    await writeSave([cloud], save(cmds.slice(0, 3), 9));
    expect((await readSave([local, cloud]))?.cmds).toHaveLength(3);
    await clearSave([local, cloud]);
    expect(await readSave([local, cloud])).toBe(null);
    expect(cloud.data.has(SAVE_KEY)).toBe(false);
  });
});

/** A fake battle: the player acts on even activations, the AI on odd ones; 6 activations end it. */
function fakeGame(): Replayable & { log: string[] } {
  const log: string[] = [];
  let n = 0;
  return {
    log,
    playerToAct: () => n % 2 === 0,
    over: () => n >= 6,
    apply(c) {
      if (n % 2 !== 0) throw new Error("not the player's");
      const cmd = JSON.parse(c) as TacCommand;
      if (cmd.type === "act" && cmd.unit < 0) throw new Error("illegal");
      log.push(`P${cmd.type === "act" ? cmd.unit : "pass"}`);
      n++;
      return "[]";
    },
    aiStep() {
      log.push("AI");
      n++;
      return "{}";
    },
  };
}

describe("T-TURN-01: saves carry the turn order (IGOUGO since 2026-12-06)", () => {
  it("t_turn_01_igougo_old_saves_read_as_alternating", () => {
    const old = parseSave('{"v":1,"battle":"tel_faher67","seed":"3","cmds":[{"type":"pass"}],"at":5}');
    expect(old?.mode, "a save of alternating activations: the client starts a new battle with a message").toBe("alternating");
    expect(parseSave(JSON.stringify(save([], 7)))?.mode).toBe("igougo_overwatch");
  });
});

describe("T-RES-04 / T-UI-03: restore by replaying the player's commands", () => {
  it("replays the player's commands with the AI answering, up to the player's next activation", () => {
    const g = fakeGame();
    expect(replay(g, [move(1), move(2)])).toBe(2);
    expect(g.log).toEqual(["P1", "AI", "P2", "AI"]);
    expect(g.playerToAct()).toBe(true);
  });

  it("stops at the end of the battle", () => {
    const g = fakeGame();
    expect(replay(g, [move(1), move(2), move(3), move(4)])).toBe(3);
    expect(g.over()).toBe(true);
  });

  it("an illegal command (stale save) throws", () => {
    expect(() => replay(fakeGame(), [move(1), move(-1)])).toThrow();
  });

  it("t_ui_01_replay_until_stops_before_the_enemy_answers («Показать ещё раз», 2026-12-06)", () => {
    const g = fakeGame();
    replayUntil(g, [move(1), move(2), move(3)], 2);
    expect(g.log).toEqual(["P1", "AI", "P2"]);
    expect(g.playerToAct()).toBe(false);
  });
});
