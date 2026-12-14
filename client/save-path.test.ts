import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

import { addToMenu, briefingPictures, builtinIndex, cardProblem, checkContext, checkedFiles, createScenario, installScenario, safePackagePath, savePath, scenarioFiles, shipped } from "./save-path";

describe("«Проверка» on the dev server (stage 6 step 7)", () => {
  it("reads the folder's JSON files, its texts and card.webp — not tiles, pictures or licenses", () => {
    expect(
      checkedFiles(["LICENSE-DATA.md", "briefing.json", "card.webp", "hillshade.json", "hillshade.png", "locale/en.json", "locale/ru.json", "map.json", "scenario.json", "tiles/0/0_0.webp", "tiles.json", "tiles/x.json"]),
    ).toEqual(["briefing.json", "card.webp", "hillshade.json", "locale/en.json", "locale/ru.json", "map.json", "scenario.json", "tiles.json"]);
  });

  it("adds a scenario to the start menu, the rest of index.json byte for byte", () => {
    const text = readFileSync(new URL("../data/scenarios/index.json", import.meta.url), "utf8");
    const added = addToMenu(text, "fresh")!;
    const before = JSON.parse(text) as { scenarios: string[] };
    const after = JSON.parse(added) as { scenarios: string[] };
    expect(after.scenarios).toEqual([...before.scenarios, "fresh"]);
    expect(added.replace(/,\n\s*"fresh"/, "")).toBe(text);
    expect(addToMenu(added, "fresh")).toBeNull();
  });

  it("gives the bake profiles and whether the menu or the academy lists the scenario", () => {
    const repo = mkdtempSync(join(tmpdir(), "cl-check-"));
    try {
      mkdirSync(join(repo, "data", "scenarios"), { recursive: true });
      writeFileSync(join(repo, "data", "scenarios", "index.json"), JSON.stringify({ scenarios: ["golan67"] }));
      writeFileSync(join(repo, "data", "academy.json"), JSON.stringify({ lessons: [{ id: "academy_01" }] }));
      writeFileSync(join(repo, "data", "mapgen.json"), '{"bake": {}}');
      writeFileSync(join(repo, "data", "rules.json"), "{}");
      expect(checkContext(repo, "golan67")).toEqual({ profiles: { "data/mapgen.json": '{"bake": {}}' }, menu: true });
      expect(checkContext(repo, "academy_01").menu).toBe(true);
      expect(checkContext(repo, "fresh").menu).toBe(false);
    } finally {
      rmSync(repo, { recursive: true, force: true });
    }
  });
});

describe("editor save path", () => {
  it("allows only map.json, scenario.json, events.json, briefing.json and the texts of a valid scenario id", () => {
    expect(savePath("/repo", "golan67", "map.json")).toBe("/repo/data/scenarios/golan67/map.json");
    expect(savePath("/repo", "golan67", "scenario.json")).toBe("/repo/data/scenarios/golan67/scenario.json");
    // Stage 6 step 3: events and briefing too.
    expect(savePath("/repo", "golan67", "events.json")).toBe("/repo/data/scenarios/golan67/events.json");
    expect(savePath("/repo", "golan67", "briefing.json")).toBe("/repo/data/scenarios/golan67/briefing.json");
    // Stage 6 step 6: the scenario's own texts.
    expect(savePath("/repo", "golan67", "locale/ru.json")).toBe("/repo/data/scenarios/golan67/locale/ru.json");
    expect(savePath("/repo", "golan67", "locale/en.json")).toBe("/repo/data/scenarios/golan67/locale/en.json");
    expect(savePath("/repo", "golan67", "locale/de.json")).toBeNull();
    expect(savePath("/repo", "golan67", "card.webp")).toBeNull();
    expect(savePath("/repo", "golan67", "tiles.json")).toBeNull();
    expect(savePath("/repo", "../etc", "map.json")).toBeNull();
    expect(savePath("/repo", "golan67", "../../../x.json")).toBeNull();
    expect(savePath("/repo", "Golan", "map.json")).toBeNull();
  });
});

describe("«Брифинг» pictures (stage 6 step 6, dev server)", () => {
  const webp = (size: number) => {
    const b = new Uint8Array(size);
    b.set(new TextEncoder().encode("RIFF"), 0);
    b.set(new TextEncoder().encode("WEBPVP8 "), 8);
    return b;
  };
  it("takes only WebP within the byte limit as card.webp", () => {
    expect(cardProblem(webp(64), 100)).toBeNull();
    expect(cardProblem(webp(101), 100)).toMatch(/101 bytes/);
    expect(cardProblem(new TextEncoder().encode("\x89PNG\r\n\x1a\n0000000000"), 100)).toBe("not a WebP picture");
    expect(cardProblem(new Uint8Array(4), 100)).toBe("not a WebP picture");
  });

  it("lists the briefing illustrations of assets/briefing by id", () => {
    const ids = briefingPictures(new URL("../", import.meta.url).pathname);
    expect(ids).toContain("briefing_golan67");
    expect(ids.every((i) => !i.endsWith(".webp"))).toBe(true);
  });
});

describe("scenario package files (dev server)", () => {
  it("accepts only the package reader's safe paths", () => {
    for (const ok of ["map.json", "tiles/0/0_0.webp", "LICENSE-DATA.md"]) expect(safePackagePath(ok), ok).toBe(true);
    for (const bad of ["", "/abs", "../x", "a//b", ".hidden", "tiles/.DS_Store", "a\\b", "карта.json", "nul.json", "a".repeat(161)]) expect(safePackagePath(bad), bad).toBe(false);
  });

  it("lists a folder without hidden files and refuses links", () => {
    const dir = mkdtempSync(join(tmpdir(), "cl-pkg-"));
    try {
      mkdirSync(join(dir, "tiles", "0"), { recursive: true });
      writeFileSync(join(dir, "map.json"), "{}");
      writeFileSync(join(dir, "tiles", "0", "a.webp"), "x");
      writeFileSync(join(dir, ".DS_Store"), "x");
      expect(scenarioFiles(dir)).toEqual(["map.json", "tiles/0/a.webp"]);
      symlinkSync("/etc/hosts", join(dir, "link.json"));
      expect(() => scenarioFiles(dir)).toThrow(/symbolic/);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });

  it("installs through a staging folder, refuses an existing one without replace", () => {
    const repo = mkdtempSync(join(tmpdir(), "cl-repo-"));
    try {
      mkdirSync(join(repo, "data", "scenarios"), { recursive: true });
      const files = { "scenario.json": Buffer.from("{}"), "map.json": Buffer.from("[]"), "tiles/0/a.webp": Buffer.from([1, 2, 3]) };
      expect(installScenario(repo, "user_one", files, false)).toBe("installed");
      const dir = join(repo, "data", "scenarios", "user_one");
      expect(scenarioFiles(dir)).toEqual(["map.json", "scenario.json", "tiles/0/a.webp"]);
      expect(readFileSync(join(dir, "tiles", "0", "a.webp"))).toEqual(Buffer.from([1, 2, 3]));
      writeFileSync(join(dir, "stale.json"), "{}");
      expect(installScenario(repo, "user_one", files, false)).toBe("exists");
      expect(installScenario(repo, "user_one", files, true)).toBe("installed");
      expect(existsSync(join(dir, "stale.json"))).toBe(false);
      expect(existsSync(join(repo, "data", "scenarios", ".user_one.import"))).toBe(false);
      expect(() => installScenario(repo, "user_one", { ...files, "../evil.json": Buffer.from("x") }, true)).toThrow(/unsafe/);
      expect(() => installScenario(repo, "../x", files, true)).toThrow(/bad scenario/);
    } finally {
      rmSync(repo, { recursive: true, force: true });
    }
  });
});

describe("«Новый сценарий» on the dev server (stage 6 step 3)", () => {
  it("makes a scenario from a map folder, copies one under a new id, never replaces a folder", () => {
    const repo = mkdtempSync(join(tmpdir(), "cl-repo-"));
    try {
      const scenarios = join(repo, "data", "scenarios");
      mkdirSync(join(scenarios, "old", "locale"), { recursive: true });
      writeFileSync(join(scenarios, "old", "scenario.json"), JSON.stringify({ id: "old", sides: [{ key: "tur", color: "#123456" }], units: [] }));
      writeFileSync(join(scenarios, "old", "map.json"), "{}");
      writeFileSync(join(scenarios, "old", "locale", "ru.json"), JSON.stringify({ "scenario.old.name": "Старый" }));
      const maps = join(repo, "maps", "cyprus");
      mkdirSync(join(maps, "tiles", "0"), { recursive: true });
      writeFileSync(join(maps, "map.json"), JSON.stringify({ geo: { hex_km: 5 } }));
      writeFileSync(join(maps, "tiles", "0", "0_0.webp"), "W");
      // tiles.json sorts before tiles/… as a path but after the folder in a walk: the read-back compares sets.
      writeFileSync(join(maps, "tiles.json"), "{}");
      writeFileSync(join(maps, "dem.tif"), "raw");
      const spec = { id: "fresh", name: { ru: "Свежий" }, from: { kind: "map" as const, dir: "maps/cyprus" }, startDate: "1974-07-20", sides: ["tur", "cyp"] as [string, string] };
      expect(createScenario(repo, spec, 5)).toBe("created");
      expect(scenarioFiles(join(scenarios, "fresh"))).toEqual(["briefing.json", "events.json", "locale/en.json", "locale/ru.json", "map.json", "scenario.json", "tiles/0/0_0.webp", "tiles.json"]);
      const made = JSON.parse(readFileSync(join(scenarios, "fresh", "scenario.json"), "utf8")) as { hex_km: number; sides: { color: string }[] };
      expect(made.hex_km).toBe(5);
      expect(made.sides[0]!.color).toBe("#123456");
      expect(createScenario(repo, spec, 5)).toBe("exists");
      expect(createScenario(repo, { id: "old_copy", name: { ru: "Копия" }, from: { kind: "copy", scenario: "old" } }, 5)).toBe("created");
      expect(JSON.parse(readFileSync(join(scenarios, "old_copy", "locale", "ru.json"), "utf8"))).toEqual({ "scenario.old_copy.name": "Старый" });
      expect(() => createScenario(repo, { ...spec, id: "nomap", from: { kind: "map", dir: "maps/none" } }, 5)).toThrow(/no map.json/);
      expect(() => createScenario(repo, { ...spec, id: "../x" }, 5)).toThrow(/bad new scenario/);
      expect(() => createScenario(repo, { id: "c2", name: { ru: "К" }, from: { kind: "copy", scenario: "missing" } }, 5)).toThrow(/no scenario/);
    } finally {
      rmSync(repo, { recursive: true, force: true });
    }
  });
});

describe("the editor in the desktop app (stage 6): data/editor-builtin.json", () => {
  it("lists the built-in scenarios' shipped files, the bake profiles and the briefing pictures", () => {
    const repo = mkdtempSync(join(tmpdir(), "cl-builtin-"));
    try {
      const scn = join(repo, "data", "scenarios");
      mkdirSync(join(scn, "demo", "raw"), { recursive: true });
      mkdirSync(join(scn, "demo", "tiles", "0"), { recursive: true });
      mkdirSync(join(scn, "nofile"), { recursive: true });
      mkdirSync(join(repo, "assets", "briefing"), { recursive: true });
      writeFileSync(join(scn, "index.json"), "{}");
      writeFileSync(join(scn, "demo", "scenario.json"), "{}");
      writeFileSync(join(scn, "demo", "map.json"), "{}");
      writeFileSync(join(scn, "demo", "tiles", "0", "0_0.webp"), "W");
      writeFileSync(join(scn, "demo", "raw", "dem.tif"), "R");
      writeFileSync(join(scn, "demo", "osm.zip"), "Z");
      writeFileSync(join(scn, "demo", ".hidden"), "H");
      writeFileSync(join(repo, "data", "mapgen-demo.json"), "{}");
      writeFileSync(join(repo, "data", "mapgen.json"), "{}");
      writeFileSync(join(repo, "data", "rules.json"), "{}");
      writeFileSync(join(repo, "assets", "briefing", "demo_art.webp"), "W");
      expect(builtinIndex(repo)).toEqual({
        scenarios: { demo: ["map.json", "scenario.json", "tiles/0/0_0.webp"] },
        profiles: ["mapgen-demo.json", "mapgen.json"],
        briefing: ["demo_art"],
      });
      expect(shipped("tiles/0/0_0.webp") && !shipped("raw/x") && !shipped("a/raw_dem.tif") && !shipped("x.zip") && !shipped("contact_sheet.png")).toBe(true);
    } finally {
      rmSync(repo, { recursive: true, force: true });
    }
  });

  it("the repository's index names its scenario folders with scenario.json and map.json", () => {
    const index = builtinIndex(new URL("..", import.meta.url).pathname);
    expect(index.scenarios.golan67).toContain("scenario.json");
    expect(index.scenarios.golan67).toContain("map.json");
    expect(Object.values(index.scenarios).flat().some((p) => p.endsWith(".zip"))).toBe(false);
  });
});
