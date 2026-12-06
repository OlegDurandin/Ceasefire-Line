import { existsSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const wasmFile = new URL("./wasm/ceasefire_wasm_bg.wasm", import.meta.url);
const data = (path: string) => readFileSync(new URL(`../../data/${path}`, import.meta.url), "utf8");

describe.skipIf(!existsSync(wasmFile))("R-MODE-01 AI refusals through WASM", () => {
  it("keeps the game on the same phase and accepts another order after a refusal", async () => {
    const wasm = await import("./wasm/ceasefire_wasm.js");
    wasm.initSync({ module: readFileSync(wasmFile) });
    const core = new wasm.Core(data("rules.json"), data("terrain.json"), data("units.json"), data("tech.json"));
    const dir = "scenarios/golan73";
    const scenario = JSON.stringify({ ...JSON.parse(data(`${dir}/scenario.json`)), seed: 1 });
    const map = data(`${dir}/map.json`);
    const events = data(`${dir}/events.json`);
    const options = '{"fog":true}';
    const game = new wasm.Game(core, scenario, map, events, options);
    game.setAi(data("ai.json"), scenario, 1, "v2");
    let refused = false;
    for (let k = 0; k < game.aiMaxCommands() * 3 && !refused; k++) {
      const state = game.state();
      const count = game.commandCount();
      const pending = game.aiNext();
      expect(JSON.parse(pending)).toEqual({ type: "fog_ai" });
      try {
        game.apply(pending);
      } catch (error) {
        expect(String(error)).toBe("Error: fog action unavailable");
        expect(game.state()).toBe(state);
        expect(game.commandCount()).toBe(count);
        expect(JSON.parse(state)).toMatchObject({ turn: 2, active_side: 0 });
        game.apply(game.aiNext());
        expect(game.commandCount()).toBe(count + 1);
        expect(JSON.parse(game.state())).toMatchObject({ turn: 2, active_side: 0 });
        refused = true;
      }
    }
    expect(refused).toBe(true);
    for (let k = 0; k < game.aiMaxCommands() && JSON.parse(game.state()).active_side === 0; k++) {
      game.apply(game.aiNext());
    }
    expect(JSON.parse(game.state())).toMatchObject({ turn: 2, active_side: 1 });
    const replay = wasm.Game.replay(core, scenario, map, events, game.commands(), options);
    expect(replay.state()).toBe(game.state());
    expect(replay.commands()).toBe(game.commands());
    replay.free();
    game.free();
    core.free();
  });
});
