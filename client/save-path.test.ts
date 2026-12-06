import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

import { installScenario, safePackagePath, savePath, scenarioFiles } from "./save-path";

describe("editor save path", () => {
  it("allows only map.json and scenario.json of a valid scenario id", () => {
    expect(savePath("/repo", "golan67", "map.json")).toBe("/repo/data/scenarios/golan67/map.json");
    expect(savePath("/repo", "golan67", "scenario.json")).toBe("/repo/data/scenarios/golan67/scenario.json");
    expect(savePath("/repo", "golan67", "events.json")).toBeNull();
    expect(savePath("/repo", "../etc", "map.json")).toBeNull();
    expect(savePath("/repo", "golan67", "../../../x.json")).toBeNull();
    expect(savePath("/repo", "Golan", "map.json")).toBeNull();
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
