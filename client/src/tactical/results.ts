// The player's results of the historical battles (designer's decision
// 2026-12-06, UI package P2: the card's status «не играл / победа /
// поражение» from the local save). One small JSON under one key, in the
// browser's storage and Telegram's CloudStorage; the newest copy wins.

import type { KeyValue } from "./telegram";
import type { TacResult } from "./types";

/** CloudStorage keys: `A-Z a-z 0-9 _ -`. */
export const RESULTS_KEY = "cl_tac_results";

export type Outcome = TacResult["outcome"];
/** The card's status: what the best finished battle was. */
export type Status = "none" | "win" | "draw" | "loss";

export interface BattleRecord {
  /** The last finished battle's outcome. */
  last: Outcome;
  /** The best outcome so far. */
  best: Outcome;
  plays: number;
  at: number;
}

export interface Results {
  v: 1;
  at: number;
  battles: Record<string, BattleRecord>;
}

/** Best first: the order of T-RES-02. */
const ORDER: readonly Outcome[] = ["attacker_decisive", "attacker_victory", "draw", "attacker_defeat", "attacker_rout"];

export function emptyResults(): Results {
  return { v: 1, at: 0, battles: {} };
}

/** A stored copy, tolerant of damage: what cannot be read is dropped. */
export function parseResults(raw: string | null): Results {
  const r = emptyResults();
  if (!raw) return r;
  let v: unknown;
  try {
    v = JSON.parse(raw);
  } catch {
    return r;
  }
  if (!v || typeof v !== "object") return r;
  const o = v as Record<string, unknown>;
  if (typeof o.at === "number") r.at = o.at;
  if (o.battles && typeof o.battles === "object") {
    for (const [id, b] of Object.entries(o.battles as Record<string, unknown>)) {
      if (!b || typeof b !== "object") continue;
      const x = b as Record<string, unknown>;
      if (!ORDER.includes(x.last as Outcome) || !ORDER.includes(x.best as Outcome)) continue;
      r.battles[id] = { last: x.last as Outcome, best: x.best as Outcome, plays: typeof x.plays === "number" ? x.plays : 1, at: typeof x.at === "number" ? x.at : 0 };
    }
  }
  return r;
}

/** A finished battle added: the last outcome, the best one, one more play. */
export function recordResult(r: Results, battle: string, outcome: Outcome, at: number): Results {
  const old = r.battles[battle];
  const best = old && ORDER.indexOf(old.best) <= ORDER.indexOf(outcome) ? old.best : outcome;
  return { v: 1, at, battles: { ...r.battles, [battle]: { last: outcome, best, plays: (old?.plays ?? 0) + 1, at } } };
}

export function statusOf(r: Results, battle: string): Status {
  const b = r.battles[battle];
  if (!b) return "none";
  if (b.best === "attacker_decisive" || b.best === "attacker_victory") return "win";
  return b.best === "draw" ? "draw" : "loss";
}

/** The newest copy among the stores. */
export async function readResults(stores: KeyValue[]): Promise<Results> {
  const all = await Promise.all(stores.map(async (kv) => parseResults(await kv.get(RESULTS_KEY).catch(() => null))));
  return all.reduce((a, b) => (b.at > a.at ? b : a), emptyResults());
}

export async function writeResults(stores: KeyValue[], r: Results): Promise<void> {
  const text = JSON.stringify(r);
  await Promise.all(stores.map((kv) => (text.length <= kv.limit ? kv.set(RESULTS_KEY, text).catch(() => {}) : Promise.resolve())));
}
