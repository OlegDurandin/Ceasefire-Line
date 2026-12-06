// T-UI-03 / T-RES-04: an unfinished battle kept in Telegram's CloudStorage
// (and in localStorage, inside or outside Telegram). The battle is
// deterministic by its seed, so the save is a snapshot of how it began — the
// battle and the seed — plus the player's commands; the AI's are not kept:
// replaying the player's commands and letting the AI answer gives the same
// battle (T-TECH-01). A value longer than one key holds is split over keys.

import type { KeyValue } from "./telegram";
import type { TacCommand } from "./types";

export interface BattleSave {
  /** 2 — with the turn order (2026-12-06); 1 — before it (alternating activations). */
  v: 1 | 2;
  /** T-TURN-01: the turn order the commands were given in (`TurnMode`, the view's `mode`). */
  mode: string;
  battle: string;
  /** The seed as a decimal string (u64). */
  seed: string;
  /** The player's commands in order. */
  cmds: TacCommand[];
  /** When it was written (ms): the newer of two copies wins. */
  at: number;
}

/** Storage key (CloudStorage: `A-Z a-z 0-9 _ -`). Parts go to `<key>_0`, `<key>_1`, … */
export const SAVE_KEY = "cl_tac_save";
/** At most this many parts (128 KB in CloudStorage). */
export const MAX_PARTS = 32;

interface Header {
  n: number;
  len: number;
}

/** Writes a value of any length: parts first, the header last (a torn write is then caught by the length). */
export async function putBig(kv: KeyValue, key: string, value: string): Promise<boolean> {
  const size = kv.limit;
  const n = Math.max(1, Math.ceil(value.length / size));
  if (n > MAX_PARTS) return false;
  for (let i = 0; i < n; i++) await kv.set(`${key}_${i}`, value.slice(i * size, (i + 1) * size));
  await kv.set(key, JSON.stringify({ n, len: value.length } satisfies Header));
  return true;
}

/** Reads a value written by putBig; null when there is none or it is broken. */
export async function getBig(kv: KeyValue, key: string): Promise<string | null> {
  const head = await kv.get(key);
  if (!head) return null;
  let h: Header;
  try {
    h = JSON.parse(head) as Header;
  } catch {
    return null;
  }
  if (!Number.isInteger(h.n) || h.n < 1 || h.n > MAX_PARTS) return null;
  const parts = await Promise.all(Array.from({ length: h.n }, (_, i) => kv.get(`${key}_${i}`)));
  if (parts.some((p) => p === null)) return null;
  const v = parts.join("");
  return v.length === h.len ? v : null;
}

export async function removeBig(kv: KeyValue, key: string): Promise<void> {
  const head = await kv.get(key);
  let n = 1;
  try {
    n = Math.min(MAX_PARTS, Math.max(1, (JSON.parse(head ?? "{}") as Header).n || 1));
  } catch {
    // A broken header: remove the first part only.
  }
  await kv.remove(key);
  for (let i = 0; i < n; i++) await kv.remove(`${key}_${i}`);
}

export function parseSave(text: string | null): BattleSave | null {
  if (!text) return null;
  try {
    const s = JSON.parse(text) as Partial<BattleSave>;
    if ((s.v !== 1 && s.v !== 2) || typeof s.battle !== "string" || typeof s.seed !== "string" || !/^\d+$/.test(s.seed) || !Array.isArray(s.cmds)) return null;
    // Version 1 (before 2026-12-06) was played with alternating activations.
    const mode = s.v === 1 ? "alternating" : typeof s.mode === "string" ? s.mode : "";
    if (!mode) return null;
    return { v: s.v, mode, battle: s.battle, seed: s.seed, cmds: s.cmds, at: typeof s.at === "number" ? s.at : 0 };
  } catch {
    return null;
  }
}

/** Where saves go: every store given (the browser's, Telegram's cloud). */
export async function writeSave(stores: KeyValue[], s: BattleSave): Promise<void> {
  const text = JSON.stringify(s);
  await Promise.all(stores.map((kv) => putBig(kv, SAVE_KEY, text)));
}

/** The newest save among the stores, or null. */
export async function readSave(stores: KeyValue[]): Promise<BattleSave | null> {
  const all = await Promise.all(stores.map(async (kv) => parseSave(await getBig(kv, SAVE_KEY))));
  return all.reduce<BattleSave | null>((a, b) => (b && (!a || b.at > a.at) ? b : a), null);
}

export async function clearSave(stores: KeyValue[]): Promise<void> {
  await Promise.all(stores.map((kv) => removeBig(kv, SAVE_KEY)));
}

/** The game as the replay sees it (the WASM TacticalGame). */
export interface Replayable {
  playerToAct(): boolean;
  apply(command: string): string;
  aiStep(): string;
  over(): boolean;
}

/**
 * Replays the first `n` player commands, the AI answering between them, and
 * stops right after the n-th — before the AI answers it. «Показать ещё раз»
 * (2026-12-06) starts the last enemy phase from there.
 */
export function replayUntil(g: Replayable, cmds: TacCommand[], n: number, maxAiSteps = 10_000): void {
  let i = 0;
  let ai = 0;
  while (!g.over() && i < n) {
    if (g.playerToAct()) {
      g.apply(JSON.stringify(cmds[i]));
      i++;
    } else {
      if (++ai > maxAiSteps) throw new Error("replay: the AI does not stop");
      g.aiStep();
    }
  }
}

/**
 * Replays the player's commands from a fresh game, the AI answering between
 * them, up to the player's next activation. Returns how many commands were
 * applied; throws if one is illegal (the data changed: the save is stale).
 */
export function replay(g: Replayable, cmds: TacCommand[], maxAiSteps = 10_000): number {
  let i = 0;
  let ai = 0;
  while (!g.over()) {
    if (g.playerToAct()) {
      if (i >= cmds.length) break;
      g.apply(JSON.stringify(cmds[i]));
      i++;
    } else {
      if (++ai > maxAiSteps) throw new Error("replay: the AI does not stop");
      g.aiStep();
    }
  }
  return i;
}
