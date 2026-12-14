// Dev-only editor saves: which files may be written, and where.

import { existsSync, lstatSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { dirname, isAbsolute, join, resolve, sep } from "node:path";

import { keepFormat } from "./src/editor/json-keep";
import { copyFiles, mapFolderTexts, newFromMap, sideLooks, specProblems, type NewScenarioSpec } from "./src/editor/new-scenario";
import type { BuiltinIndex } from "./src/editor/backend";

/** Files the editor may overwrite inside data/scenarios/<id>/ (events and briefing: stage 6 step 3; the scenario's texts: step 6). */
export const SAVABLE = ["map.json", "scenario.json", "events.json", "briefing.json", "locale/ru.json", "locale/en.json"] as const;
const SCENARIO_ID = /^[a-z0-9_]{1,64}$/;

/** Absolute target path, or null if the request is not allowed. */
export function savePath(repo: string, scenario: string, file: string): string | null {
  if (!SCENARIO_ID.test(scenario) || !(SAVABLE as readonly string[]).includes(file)) return null;
  const base = resolve(repo, "data", "scenarios", scenario);
  const target = resolve(base, file);
  return target.startsWith(base + sep) ? target : null;
}

/** The package card picture (designer 2026-12-13) at the root of a scenario folder. */
export const CARD_FILE = "card.webp";

/**
 * Stage 6 step 6: the bytes of a card picture the dev server accepts — a
 * WebP (RIFF … WEBP) within `maxBytes`. The editor checked it in WASM
 * first (crate ceasefire-package `check_card`, sizes in pixels too); this
 * only keeps other files out of the folder.
 */
export function cardProblem(bytes: Uint8Array, maxBytes: number): string | null {
  if (bytes.length > maxBytes) return `${bytes.length} bytes, more than the limit ${maxBytes}`;
  const ascii = (a: number, b: number) => String.fromCharCode(...bytes.subarray(a, b));
  return bytes.length >= 16 && ascii(0, 4) === "RIFF" && ascii(8, 12) === "WEBP" ? null : "not a WebP picture";
}

/** Stage 6 step 6: the ids of `<repo>/assets/briefing/*.webp` (the briefing's `image`). */
export function briefingPictures(repo: string): string[] {
  const dir = resolve(repo, "assets", "briefing");
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((f) => f.endsWith(".webp"))
    .map((f) => f.slice(0, -5))
    .sort();
}

const SEGMENT = /^[A-Za-z0-9_-][A-Za-z0-9._-]*$/;
const DEVICE = /^(con|prn|aux|nul|com[1-9]|lpt[1-9])$/i;

/**
 * A path inside a scenario package, as the package reader (crate
 * ceasefire-package) allows it: segments of A–Z a–z 0–9 _ - . joined by «/»,
 * none empty, hidden or a device name, at most 160 bytes.
 */
export function safePackagePath(rel: string): boolean {
  if (!rel || rel.length > 160) return false;
  return rel.split("/").every((s) => SEGMENT.test(s) && !DEVICE.test(s.split(".")[0] ?? s));
}

/** The scenario folder data/scenarios/<id>, or null for a bad id. */
export function scenarioDir(repo: string, scenario: string): string | null {
  return SCENARIO_ID.test(scenario) ? resolve(repo, "data", "scenarios", scenario) : null;
}

/** Stage 6 step 7, «Проверка»: the files of a folder the check reads (shared with the desktop app's backend). */
export { checkedFiles } from "./src/editor/check";

/**
 * Stage 6 step 7: what the check needs from outside the scenario folder —
 * the bake profiles `data/mapgen*.json` (road exceptions, keyed as `sim
 * check-data` names them) and whether the start menu (`index.json`) or the
 * academy catalog lists the scenario (`sim check-data` wants every folder
 * listed in one of them).
 */
export function checkContext(repo: string, scenario: string): { profiles: Record<string, string>; menu: boolean } {
  const data = resolve(repo, "data");
  const profiles: Record<string, string> = {};
  for (const f of readdirSync(data).sort()) {
    if (f.startsWith("mapgen") && f.endsWith(".json")) profiles[`data/${f}`] = readFileSync(join(data, f), "utf8");
  }
  const index = JSON.parse(readFileSync(join(data, "scenarios", "index.json"), "utf8")) as { scenarios?: string[] };
  const academy = existsSync(join(data, "academy.json")) ? (JSON.parse(readFileSync(join(data, "academy.json"), "utf8")) as { lessons?: { id: string }[] }) : {};
  const menu = (index.scenarios ?? []).includes(scenario) || (academy.lessons ?? []).some((l) => l.id === scenario);
  return { profiles, menu };
}

/**
 * Stage 6 step 7: `index.json` with the scenario added at the end of the
 * start menu's `scenarios` (the rest of the file byte for byte, `keepFormat`);
 * null — it is listed already.
 */
export function addToMenu(indexText: string, scenario: string): string | null {
  const index = JSON.parse(indexText) as { scenarios?: string[] };
  const list = index.scenarios ?? [];
  if (list.includes(scenario)) return null;
  return keepFormat(indexText, { ...index, scenarios: [...list, scenario] });
}

/** Relative paths of a scenario folder's files, sorted; hidden files left out, links refused. */
export function scenarioFiles(dir: string): string[] {
  const out: string[] = [];
  const walk = (at: string, prefix: string) => {
    for (const name of readdirSync(at).sort()) {
      if (name.startsWith(".")) continue;
      const path = join(at, name);
      const st = lstatSync(path);
      if (st.isSymbolicLink()) throw new Error(`${path}: symbolic links are not packed`);
      if (st.isDirectory()) walk(path, `${prefix}${name}/`);
      else out.push(`${prefix}${name}`);
    }
  };
  walk(dir, "");
  return out;
}

/**
 * Installs a checked package's files (the editor checked it in WASM) into
 * data/scenarios/<id>: a hidden staging folder first, read back, then renamed
 * into place. An existing folder is replaced only with `replace`.
 */
export function installScenario(repo: string, scenario: string, files: Record<string, Buffer>, replace: boolean): "installed" | "exists" {
  const target = scenarioDir(repo, scenario);
  if (!target) throw new Error(`bad scenario id ${scenario}`);
  const paths = Object.keys(files);
  const bad = paths.find((p) => !safePackagePath(p));
  if (bad !== undefined) throw new Error(`unsafe path ${bad}`);
  if (!paths.includes("scenario.json") || !paths.includes("map.json")) throw new Error("no scenario.json or map.json");
  if (existsSync(target) && !replace) return "exists";
  const root = dirname(target);
  const staging = join(root, `.${scenario}.import`);
  rmSync(staging, { recursive: true, force: true });
  try {
    for (const p of paths) {
      const path = join(staging, ...p.split("/"));
      mkdirSync(dirname(path), { recursive: true });
      writeFileSync(path, files[p]!);
    }
    const back = scenarioFiles(staging);
    if ([...back].sort().join("\n") !== [...paths].sort().join("\n") || back.some((p) => !readFileSync(join(staging, ...p.split("/"))).equals(files[p]!))) {
      throw new Error("files read back differ");
    }
  } catch (e) {
    rmSync(staging, { recursive: true, force: true });
    throw e;
  }
  if (existsSync(target)) {
    const old = join(root, `.${scenario}.old`);
    rmSync(old, { recursive: true, force: true });
    renameSync(target, old);
    renameSync(staging, target);
    rmSync(old, { recursive: true, force: true });
  } else renameSync(staging, target);
  return "installed";
}

/** The files of a folder by relative path (hidden files left out, links refused). */
function readFolder(dir: string): Record<string, Uint8Array> {
  return Object.fromEntries(scenarioFiles(dir).map((p) => [p, new Uint8Array(readFileSync(join(dir, ...p.split("/"))))]));
}

/**
 * Stage 6 step 3, «Новый сценарий» (dev server): data/scenarios/<id> from a
 * mapgen map folder (a path on disk, absolute or from the repository root) or
 * as a copy of data/scenarios/<scenario>. Written like an imported package
 * (staging folder, read back, rename); an existing id is never replaced.
 * Returns «exists» for a taken id; throws on a bad request.
 */
export function createScenario(repo: string, spec: NewScenarioSpec, seed: number): "created" | "exists" {
  const bad = specProblems(spec);
  if (bad.length) throw new Error(`bad new scenario: ${bad.join(", ")}`);
  const target = scenarioDir(repo, spec.id)!;
  if (existsSync(target)) return "exists";
  let files: Record<string, Uint8Array>;
  if (spec.from.kind === "copy") {
    const src = scenarioDir(repo, spec.from.scenario);
    if (!src || !existsSync(join(src, "scenario.json"))) throw new Error(`no scenario ${spec.from.scenario}`);
    files = copyFiles(readFolder(src), spec.from.scenario, spec.id);
  } else {
    const dir = isAbsolute(spec.from.dir) ? spec.from.dir : resolve(repo, spec.from.dir);
    if (!existsSync(join(dir, "map.json"))) throw new Error(`${dir}: no map.json (a mapgen map folder has map.json, hillshade, tiles and LICENSE-DATA.md)`);
    const root = resolve(repo, "data", "scenarios");
    const scenarios = readdirSync(root)
      .sort()
      .map((d) => join(root, d, "scenario.json"))
      .filter((p) => existsSync(p))
      .map((p) => readFileSync(p, "utf8"));
    const mapFiles = readFolder(dir);
    files = newFromMap(spec, mapFiles, sideLooks(scenarios), seed, mapFolderTexts(mapFiles));
  }
  const bytes = Object.fromEntries(Object.entries(files).map(([p, b]) => [p, Buffer.from(b)]));
  return installScenario(repo, spec.id, bytes, false) === "exists" ? "exists" : "created";
}

/** What the client build leaves out of data/ and assets/ (vite.config.ts `skip`), by path inside a folder. */
export function shipped(rel: string): boolean {
  return !(`/${rel}`.includes("/raw") || rel.endsWith(".zip") || rel.includes("contact_sheet"));
}

/**
 * Stage 6, the editor in the desktop app: what the app's bundle has that a
 * page cannot list — the built-in scenarios' files (opened as copies, never
 * written), the bake profiles and the briefing pictures. Written into the
 * build as data/editor-builtin.json and served by the dev server.
 */
export function builtinIndex(repo: string): BuiltinIndex {
  const root = resolve(repo, "data", "scenarios");
  const scenarios: Record<string, string[]> = {};
  for (const id of readdirSync(root).sort()) {
    if (!SCENARIO_ID.test(id) || !existsSync(join(root, id, "scenario.json"))) continue;
    scenarios[id] = scenarioFiles(join(root, id)).filter(shipped);
  }
  const profiles = readdirSync(resolve(repo, "data"))
    .filter((f) => f.startsWith("mapgen") && f.endsWith(".json"))
    .sort();
  return { scenarios, profiles, briefing: briefingPictures(repo) };
}
