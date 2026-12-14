import { readFileSync, readdirSync } from "node:fs";

import { describe, expect, it } from "vitest";

import { keepFormat } from "./json-keep";

const scenarios = new URL("../../../data/scenarios/", import.meta.url);
const ids = readdirSync(scenarios, { withFileTypes: true })
  .filter((d) => d.isDirectory())
  .map((d) => d.name);

describe("keepFormat: the editor's saves keep the file's formatting (stage 6 step 4)", () => {
  it("an unchanged scenario.json and map.json of every scenario come back byte for byte", () => {
    expect(ids.length).toBeGreaterThanOrEqual(18);
    for (const id of ids) {
      for (const f of ["scenario.json", "map.json"]) {
        const text = readFileSync(new URL(`${id}/${f}`, scenarios), "utf8");
        expect(keepFormat(text, JSON.parse(text)) === text, `${id}/${f}`).toBe(true);
      }
    }
  });

  it("R-NM-02: Golan-67 thresholds changed in the document = the same numbers changed by hand", () => {
    const text = readFileSync(new URL("golan67/scenario.json", scenarios), "utf8");
    const doc = JSON.parse(text) as { victory: { side: number; decisive: number; victory: number }[] };
    doc.victory[0]!.victory = 45;
    doc.victory[1]!.decisive = 12;
    const byHand = text.replace('"decisive": 81,\n      "victory": 40', '"decisive": 81,\n      "victory": 45').replace('"decisive": 17,', '"decisive": 12,');
    expect(byHand).not.toBe(text);
    expect(keepFormat(text, doc)).toBe(byHand);
  });

  it("numbers as written (5.0), inline containers stay inline, new parts two-space indented", () => {
    const text = '{\n  "hex_km": 5.0,\n  "list": ["a", "b"],\n  "deep": {\n    "x": 1\n  }\n}\n';
    const doc = JSON.parse(text) as Record<string, unknown>;
    expect(keepFormat(text, doc)).toBe(text);
    (doc.list as string[]).push("c");
    (doc.deep as Record<string, unknown>).y = [1, { z: 2 }];
    doc.added = { k: [] };
    expect(keepFormat(text, doc)).toBe('{\n  "hex_km": 5.0,\n  "list": ["a", "b", "c"],\n  "deep": {\n    "x": 1,\n    "y": [\n      1,\n      {\n        "z": 2\n      }\n    ]\n  },\n  "added": {\n    "k": []\n  }\n}\n');
  });

  it("no file or a broken one: plain two-space JSON", () => {
    expect(keepFormat(null, { a: [1] })).toBe('{\n  "a": [\n    1\n  ]\n}\n');
    expect(keepFormat("{oops", { a: 1 })).toBe('{\n  "a": 1\n}\n');
  });
});
