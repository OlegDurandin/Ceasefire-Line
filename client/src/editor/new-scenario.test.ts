import { describe, expect, it } from "vitest";

import { copyFiles, isMapFile, newFromMap, renameKeys, sideLooks, skeletonScenario, specProblems, type NewScenarioSpec } from "./new-scenario";

const enc = (s: string) => new TextEncoder().encode(s);
const dec = (b: Uint8Array | undefined) => new TextDecoder().decode(b);
const spec = (over: Partial<NewScenarioSpec> = {}): NewScenarioSpec => ({
  id: "test_new",
  name: { ru: "Новый", en: "New" },
  from: { kind: "map", dir: "/maps/cyprus" },
  startDate: "1974-07-20",
  sides: ["tur", "cyp"],
  ...over,
});

describe("«Новый сценарий» (stage 6 step 3)", () => {
  it("checks the id, the name, the map folder, the date and two different sides", () => {
    expect(specProblems(spec())).toEqual([]);
    expect(specProblems(spec({ id: "Bad-Id" }))).toEqual(["id"]);
    expect(specProblems(spec({ name: { ru: " " } }))).toEqual(["name"]);
    expect(specProblems(spec({ from: { kind: "map", dir: "" } }))).toEqual(["dir"]);
    expect(specProblems(spec({ startDate: "20.07.1974" }))).toEqual(["date"]);
    expect(specProblems(spec({ sides: ["tur", "tur"] }))).toEqual(["sides"]);
    expect(specProblems(spec({ from: { kind: "copy", scenario: "golan67" }, startDate: undefined, sides: undefined }))).toEqual([]);
    expect(specProblems(spec({ from: { kind: "copy", scenario: "test_new" } }))).toEqual(["copy"]);
  });

  it("takes the map folder's map, hillshade, tiles and license, nothing else", () => {
    for (const p of ["map.json", "hillshade.json", "hillshade.png", "tiles.json", "tiles/0/1_2.webp", "LICENSE-DATA.md"]) expect(isMapFile(p), p).toBe(true);
    for (const p of ["scenario.json", "raw/dem.tif", "tiles/x.webp", "notes.txt", "locale/ru.json"]) expect(isMapFile(p), p).toBe(false);
  });

  it("a side key takes its colour, flag and facing from the first scenario that has it", () => {
    const looks = sideLooks([
      JSON.stringify({ sides: [{ key: "tur", color: "#aa0000", flag: [["#ff0000", 1]], facing: "left" }] }),
      JSON.stringify({ sides: [{ key: "tur", color: "#000000" }, { key: "cyp", color: "#00aa00" }] }),
      "not json",
    ]);
    expect(looks.tur).toEqual({ color: "#aa0000", flag: [["#ff0000", 1]], facing: "left" });
    expect(looks.cyp).toEqual({ color: "#00aa00" });
    const s = skeletonScenario(spec(), { geo: { hex_km: 5 } }, looks, 42) as { hex_km: number; seed: number; sides: Record<string, unknown>[]; units: unknown[] };
    expect(s.hex_km).toBe(5);
    expect(s.seed).toBe(42);
    expect(s.units).toEqual([]);
    expect(s.sides.map((x) => [x.id, x.key, x.color, x.facing])).toEqual([
      [0, "tur", "#aa0000", "left"],
      [1, "cyp", "#00aa00", "left"],
    ]);
    expect(s.sides[0]!.flag).toEqual([["#ff0000", 1]]);
    expect(s.sides[1]).not.toHaveProperty("flag");
  });

  it("a new scenario on a map: the map's files as they are, a scenario, no events, a briefing and texts in both languages", () => {
    const map = JSON.stringify({ width: 2, height: 2, geo: { hex_km: 5 }, labels: [{ key: "label.cyprus.town", hex: [0, 0] }] });
    const files = newFromMap(
      spec(),
      { "map.json": enc(map), "hillshade.png": enc("PNG"), "tiles/0/0_0.webp": enc("W"), "raw/x.tif": enc("T"), "LICENSE-DATA.md": enc("L") },
      {},
      7,
      { ru: { "label.cyprus.town": "Город", other: "x" } },
    );
    expect(Object.keys(files).sort()).toEqual(["LICENSE-DATA.md", "briefing.json", "events.json", "hillshade.png", "locale/en.json", "locale/ru.json", "map.json", "scenario.json", "tiles/0/0_0.webp"]);
    expect(dec(files["map.json"])).toBe(map);
    expect(JSON.parse(dec(files["events.json"]))).toEqual({ events: [] });
    const briefing = JSON.parse(dec(files["briefing.json"])) as { title: string; roles: Record<string, string>; image: string };
    expect(briefing.title).toBe("briefing.test_new.title");
    expect(briefing.roles).toEqual({ tur: "briefing.test_new.role.tur", cyp: "briefing.test_new.role.cyp" });
    expect(briefing.image).toBe("");
    const ru = JSON.parse(dec(files["locale/ru.json"])) as Record<string, string>;
    const en = JSON.parse(dec(files["locale/en.json"])) as Record<string, string>;
    expect(ru["scenario.test_new.name"]).toBe("Новый");
    expect(en["scenario.test_new.name"]).toBe("New");
    expect(ru["label.cyprus.town"]).toBe("Город");
    // The map folder has no English label: the Russian one stands in (the texts check wants both).
    expect(en["label.cyprus.town"]).toBe("Город");
    expect(Object.keys(ru).sort()).toEqual(Object.keys(en).sort());
    expect(ru).not.toHaveProperty("other");
    // Every key the briefing names has a text.
    for (const k of [briefing.title, ...Object.values(briefing.roles)]) expect(ru[k], k).toBeTruthy();
  });

  it("a map folder without map.json makes nothing", () => {
    expect(() => newFromMap(spec(), { "tiles.json": enc("{}") }, {}, 1)).toThrow(/map.json/);
  });

  it("a copy renames the scenario's keys and id, keeps other keys and binary files, drops lesson files", () => {
    expect(renameKeys('{"a": "event.golan67.x", "b": "formation.golan67_7", "c": "scenario.golan67.name"}', "golan67", "g2")).toBe('{"a": "event.g2.x", "b": "formation.golan67_7", "c": "scenario.g2.name"}');
    // A locale file's keys (object keys) are renamed too.
    expect(renameKeys('{\n  "place.golan67.1_2": "Кунейтра"\n}', "golan67", "g2")).toBe('{\n  "place.g2.1_2": "Кунейтра"\n}');
    const png = new Uint8Array([0x89, 0x50]);
    const out = copyFiles(
      {
        "scenario.json": enc(JSON.stringify({ id: "golan67", sides: [], units: [], note: "briefing.golan67.title" })),
        "locale/ru.json": enc(JSON.stringify({ "scenario.golan67.name": "Голаны", "formation.x": "Ф" })),
        "hillshade.png": png,
        "tutorial.json": enc("{}"),
        "solution.json": enc("{}"),
      },
      "golan67",
      "golan67_copy",
    );
    expect(Object.keys(out).sort()).toEqual(["hillshade.png", "locale/ru.json", "scenario.json"]);
    expect(out["hillshade.png"]).toBe(png);
    const s = JSON.parse(dec(out["scenario.json"])) as { id: string; note: string };
    expect(s.id).toBe("golan67_copy");
    expect(s.note).toBe("briefing.golan67_copy.title");
    expect(JSON.parse(dec(out["locale/ru.json"]))).toEqual({ "scenario.golan67_copy.name": "Голаны", "formation.x": "Ф" });
  });
});
