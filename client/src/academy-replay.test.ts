// R-UI-05, R-ACAD-02: the opponent's replay in a lesson runs on an isolated
// copy of the core — the live lesson's step, objectives and log stay as they were.
import { existsSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { PhaseReplays, ReplayCursor } from "./replay";

const wasmFile = new URL("./wasm/ceasefire_wasm_bg.wasm", import.meta.url);
const data = (path: string) => readFileSync(new URL(`../../data/${path}`, import.meta.url), "utf8");
const LESSON = "scenarios/academy_05_slovenia91";

describe.skipIf(!existsSync(wasmFile))("R-UI-05 replay inside an academy lesson", () => {
  it("leaves the lesson's step and objectives untouched", async () => {
    const wasm = await import("./wasm/ceasefire_wasm.js");
    wasm.initSync({ module: readFileSync(wasmFile) });
    const core = new wasm.Core(data("rules.json"), data("terrain.json"), data("units.json"), data("tech.json"));
    const scenario = data(`${LESSON}/scenario.json`);
    const map = data(`${LESSON}/map.json`);
    const events = data(`${LESSON}/events.json`);
    const lesson = JSON.parse(data(`${LESSON}/tutorial.json`)) as { player: number; opponent: string };
    expect(lesson.opponent).toBe("ai");

    const game = new wasm.Game(core, scenario, map, events, undefined);
    game.setAi(data("ai.json"), scenario, (JSON.parse(scenario) as { seed: number }).seed >>> 0, "v1");
    game.setTutorial(data(`${LESSON}/tutorial.json`));
    game.tutorialMode("independent");
    const phases = new PhaseReplays();
    const active = () => (JSON.parse(game.state()) as { active_side: number }).active_side;
    // As Play.run: every command is recorded with its side and the side a handoff gives the move to.
    const run = (command: string) => {
      const index = game.commandCount();
      const side = active();
      const out = JSON.parse(game.apply(command)) as { type: string; side?: number }[];
      phases.record(index, side, new Map(), out.find((e) => e.type === "phase_started")?.side);
    };
    // The player passes until the AI's phase does more than end itself.
    const outcome = () => (JSON.parse(game.state()) as { outcome?: unknown }).outcome;
    const spanLength = () => {
      const span = phases.forSide(lesson.player);
      return span ? span.end - span.start : 0;
    };
    for (let round = 0; round < 8 && spanLength() < 2 && !outcome(); round++) {
      run(JSON.stringify({ type: "end_phase" }));
      for (let k = 0; k < game.aiMaxCommands() && active() !== lesson.player && !outcome(); k++) run(game.aiNext());
    }
    expect(outcome()).toBeFalsy();
    expect(active()).toBe(lesson.player);

    const status = game.tutorialStatus();
    const state = game.state();
    const log = game.commands();
    const span = phases.forSide(lesson.player);
    expect(span).not.toBeNull();
    const commands = (JSON.parse(log) as unknown[]).slice(span!.start, span!.end);
    expect(commands.length).toBeGreaterThan(1);

    // As Play.openReplay: the phase start from the log prefix, steps on forks of it.
    const start = wasm.Game.replay(core, scenario, map, events, JSON.stringify((JSON.parse(log) as unknown[]).slice(0, span!.start)), undefined);
    const cursor = new ReplayCursor(
      commands,
      () => start.forkReplay(),
      (copy, command) => copy.apply(JSON.stringify(command)),
      (copy) => copy.free(),
      (copy) => copy.forkReplay(),
    );
    cursor.seek(commands.length);
    expect(cursor.state.state()).toBe(state);
    expect(() => cursor.state.tutorialStatus()).toThrow();
    cursor.seek(0);
    cursor.seek(Math.floor(commands.length / 2));
    cursor.close();
    start.free();

    expect(game.tutorialStatus()).toBe(status);
    expect(game.state()).toBe(state);
    expect(game.commands()).toBe(log);
  });
});
