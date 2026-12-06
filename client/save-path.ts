// Dev-only editor saves: which files may be written, and where.

import { existsSync, lstatSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join, resolve, sep } from "node:path";

/** Files the editor may overwrite inside data/scenarios/<id>/. */
export const SAVABLE = ["map.json", "scenario.json"] as const;
const SCENARIO_ID = /^[a-z0-9_]{1,64}$/;

/** Absolute target path, or null if the request is not allowed. */
export function savePath(repo: string, scenario: string, file: string): string | null {
  if (!SCENARIO_ID.test(scenario) || !(SAVABLE as readonly string[]).includes(file)) return null;
  const base = resolve(repo, "data", "scenarios", scenario);
  const target = resolve(base, file);
  return target.startsWith(base + sep) ? target : null;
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
    if (back.join("\n") !== [...paths].sort().join("\n") || back.some((p) => !readFileSync(join(staging, ...p.split("/"))).equals(files[p]!))) {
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
