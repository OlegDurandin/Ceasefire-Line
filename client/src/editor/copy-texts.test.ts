// Designer 2026-12-12 (editor step 6): a copy of a built-in scenario
// (`copyFiles` → `renameKeys`) keeps every text — the keys several scenarios
// share live in `event.war67.*` / `label.geo.*`, which a copy does not rename.
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { copyFiles } from "./new-scenario";

const wasmFile = new URL("../wasm/ceasefire_wasm_bg.wasm", import.meta.url);
const dataUrl = (path: string) => new URL(`../../../data/${path}`, import.meta.url);
const data = (path: string) => readFileSync(dataUrl(path), "utf8");

/** A scenario folder's JSON files (top level and `locale/`), as the editor reads them. */
function folderFiles(id: string): Record<string, Uint8Array> {
  const out: Record<string, Uint8Array> = {};
  for (const sub of ["", "locale/"]) {
    const dir = dataUrl(`scenarios/${id}/${sub}`);
    if (!existsSync(dir)) continue;
    for (const name of readdirSync(dir)) {
      if (name.endsWith(".json")) out[`${sub}${name}`] = readFileSync(new URL(name, dir));
    }
  }
  return out;
}

describe.skipIf(!existsSync(wasmFile))("a copy of a built-in scenario keeps its texts", () => {
  it.each(["golan67", "sinai67", "sixday67", "golan73", "canal73", "crossing73"])("%s", async (id) => {
    const wasm = await import("../wasm/ceasefire_wasm.js");
    wasm.initSync({ module: readFileSync(wasmFile) });
    const core = new wasm.Core(data("rules.json"), data("terrain.json"), data("units.json"), data("tech.json"));
    const copy = copyFiles(folderFiles(id), id, `${id}_copy`);
    const files = new wasm.PackageFiles();
    for (const [path, bytes] of Object.entries(copy)) files.add(path, bytes);
    const locales = JSON.stringify({ ru: JSON.parse(data("locale/ru.json")), en: JSON.parse(data("locale/en.json")) });
    const review = JSON.parse(core.reviewScenario(`${id}_copy`, files, locales)) as { findings: { area: string; message: string }[] };
    expect(review.findings.filter((f) => f.area === "texts").map((f) => f.message)).toEqual([]);
  });
});
