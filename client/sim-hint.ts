// Stage 6, step 4 (dev server only): the threshold hint runs AI against AI
// through `sim` — never in the browser (docs/plans/stage-6-editor.md). The
// editor starts a job on the saved scenario and polls it; the result is the
// part of `sim ai-vs-ai --json` that client/src/editor/thresholds.ts reads.

import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

/** R-NM-02 (decision 2026-12-01): thresholds are fitted on v2 against v2. */
export const HINT_PLAYERS = "v2,v2";
export const MAX_RUNS = 2000;

export interface HintRequest {
  scenario: string;
  runs: number;
  seed: number;
}

/** Runs and seed from the query, or null when out of bounds. */
export function hintRequest(scenario: string, runs: string | null, seed: string | null): HintRequest | null {
  const r = Number(runs ?? "500");
  const s = Number(seed ?? "1");
  if (!/^[a-z0-9_]{1,64}$/.test(scenario) || !Number.isInteger(r) || r < 1 || r > MAX_RUNS || !Number.isInteger(s) || s < 0) return null;
  return { scenario, runs: r, seed: s };
}

/** The command: the release `sim` of this tree if built, else `cargo run --release`. */
export function simCommand(repo: string, req: HintRequest, json: string): { cmd: string; args: string[] } {
  const args = ["ai-vs-ai", "--scenario", req.scenario, "--players", HINT_PLAYERS, "--runs", String(req.runs), "--seed", String(req.seed), "--json", json];
  const built = join(repo, "target", "release", process.platform === "win32" ? "sim.exe" : "sim");
  if (existsSync(built)) return { cmd: built, args };
  return { cmd: "cargo", args: ["run", "--release", "-q", "-p", "sim", "--", ...args] };
}

/** What the editor gets back. */
export function hintResult(json: Record<string, unknown>) {
  return {
    runs: json.runs,
    vp_margins_by_date: json.vp_margins_by_date,
    sudden_death_share: json.sudden_death_share,
    sudden_death_wins: json.sudden_death_wins ?? [0, 0],
    wins: json.wins,
    draws: json.draws,
  };
}

type Job = { state: "running" } | { state: "done"; result: ReturnType<typeof hintResult> } | { state: "failed"; error: string };

const jobs = new Map<string, Job>();
let next = 1;

/** Starts `sim` in the background; the job id to poll. */
export function startHint(repo: string, req: HintRequest): string {
  const id = String(next++);
  const dir = mkdtempSync(join(tmpdir(), "cl-hint-"));
  const json = join(dir, "run.json");
  const { cmd, args } = simCommand(repo, req, json);
  jobs.set(id, { state: "running" });
  let stderr = "";
  const child = spawn(cmd, args, { cwd: repo, stdio: ["ignore", "ignore", "pipe"] });
  child.stderr.on("data", (c: Buffer) => {
    stderr = (stderr + c.toString("utf8")).slice(-4000);
  });
  const finish = (job: Job) => {
    jobs.set(id, job);
    rmSync(dir, { recursive: true, force: true });
  };
  child.on("error", (e) => finish({ state: "failed", error: String(e) }));
  child.on("close", (code) => {
    if (code !== 0) return finish({ state: "failed", error: stderr.trim() || `sim exited with ${code}` });
    try {
      finish({ state: "done", result: hintResult(JSON.parse(readFileSync(json, "utf8")) as Record<string, unknown>) });
    } catch (e) {
      finish({ state: "failed", error: String(e) });
    }
  });
  return id;
}

export function hintJob(id: string): Job | undefined {
  return jobs.get(id);
}
