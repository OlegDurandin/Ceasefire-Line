import { existsSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const wasmFile = new URL("./wasm/ceasefire_wasm_bg.wasm", import.meta.url);
const data = (path: string) => readFileSync(new URL(`../../data/${path}`, import.meta.url), "utf8");

type Unit = { id: number; col: number; row: number };

// R-MODE-01 (SC adaptation, designer 2026-12-06): under fog a move into a
// hidden enemy's ZOC enters the first ZOC hex and stops there; the reveal
// cannot be taken back (R-UI-05 undo is cleared); the replay matches.
describe.skipIf(!existsSync(wasmFile))("R-MODE-01 move stopped by a hidden enemy through WASM", () => {
  it("r_mode_01_no_undo_after_reveal", async () => {
    const wasm = await import("./wasm/ceasefire_wasm.js");
    wasm.initSync({ module: readFileSync(wasmFile) });
    const core = new wasm.Core(data("rules.json"), data("terrain.json"), data("units.json"), data("tech.json"));
    const scenario = data("fixtures/fog/scenario.json");
    const map = data("fixtures/fog/map.json");
    const options = '{"fog":true}';
    const game = new wasm.Game(core, scenario, map, undefined, options);
    const unit = (id: number) => (JSON.parse(game.state()) as { units: Unit[] }).units.find((u) => u.id === id);
    const move = (id: number, path: [number, number][]) =>
      JSON.parse(game.apply(JSON.stringify({ type: "move", unit: id, path: path.map(([q, r]) => ({ q, r })) }))) as { type: string }[];

    expect(move(1, [[1, 1]]).some((e) => e.type === "move_stopped")).toBe(false);
    expect(game.canUndo()).toBe(true);
    expect(unit(4)).toBeUndefined();
    // Offset (1,3) (2,3) (3,3) (4,3) (5,2); the hidden infantry at (5,3)
    // holds (4,3) in its ZOC: the tank stops there.
    const events = move(3, [[1, 3], [2, 2], [3, 2], [4, 1], [5, 0]]);
    expect(events.at(-1)).toEqual({ type: "move_stopped", unit: 3, at: { q: 4, r: 1 }, detected: [4] });
    expect(unit(3)).toMatchObject({ col: 4, row: 3 });
    expect(unit(4)).toMatchObject({ col: 5, row: 3 });
    expect(game.canUndo()).toBe(false);
    expect(game.undoLast()).toBe(false);
    expect(unit(3)).toMatchObject({ col: 4, row: 3 });

    const replay = wasm.Game.replay(core, scenario, map, undefined, game.commands(), options);
    expect(replay.state()).toBe(game.state());
    replay.free();
    game.free();
    core.free();
  });
});
