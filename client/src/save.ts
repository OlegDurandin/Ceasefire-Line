// R-UI-05 autosave: the command log (the deterministic core replays it) plus
// client-only state the log cannot restore — R-UI-03 facing of the models —
// and the new-game parameters the replay needs (R-AI-01 side and seed, the
// AI's income bonus, R-ECO-01 / GDD section 16). `meta` (turn and side to
// move) is only for the «Загрузить игру» list. Older saves were the bare
// command array or lack the newer fields; they still load (defaults).

import type { Facing } from "./facing";

/** What the «Загрузить игру» list shows without replaying the game. */
export interface SaveMeta {
  turn: number;
  /** Side id to move. */
  side: number;
}

export interface SaveData {
  /** Game.commands() JSON array. */
  commands: unknown[];
  /** Unit id → facing; units missing here face their side's default. */
  facing: Map<number, Facing>;
  /** R-AI-01: the side the computer plays, or null for hotseat. */
  ai: number | null;
  /** R-AI-01: the game's AI seed (spread of the AI's weights). */
  aiSeed: number | null;
  /** R-ECO-01, GDD section 16: the AI side's income bonus, percent (0 — none). */
  aiBonus: number;
  meta: SaveMeta | null;
}

export function encodeSave(commands: string, facing: Map<number, Facing>, ai: number | null = null, aiSeed: number | null = null, aiBonus = 0, meta: SaveMeta | null = null): string {
  return JSON.stringify({ commands: JSON.parse(commands) as unknown[], facing: Object.fromEntries(facing), ai, aiSeed, aiBonus, meta });
}

const natural = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0;

/** Null if the text is not a save at all. */
export function decodeSave(text: string): SaveData | null {
  let v: unknown;
  try {
    v = JSON.parse(text);
  } catch {
    return null;
  }
  if (Array.isArray(v)) return { commands: v, facing: new Map(), ai: null, aiSeed: null, aiBonus: 0, meta: null };
  if (!v || typeof v !== "object") return null;
  const o = v as { commands?: unknown; facing?: unknown; ai?: unknown; aiSeed?: unknown; aiBonus?: unknown; meta?: unknown };
  if (!Array.isArray(o.commands)) return null;
  const facing = new Map<number, Facing>();
  if (o.facing && typeof o.facing === "object") {
    for (const [k, f] of Object.entries(o.facing)) {
      const id = Number(k);
      if (Number.isInteger(id) && (f === "left" || f === "right")) facing.set(id, f);
    }
  }
  const ai = natural(o.ai) ? o.ai : null;
  const aiSeed = natural(o.aiSeed) ? o.aiSeed : null;
  const aiBonus = typeof o.aiBonus === "number" && Number.isInteger(o.aiBonus) && o.aiBonus >= -100 && o.aiBonus <= 1000 ? o.aiBonus : 0;
  const m = o.meta as { turn?: unknown; side?: unknown } | null | undefined;
  const meta = m && typeof m === "object" && natural(m.turn) && natural(m.side) ? { turn: m.turn, side: m.side } : null;
  return { commands: o.commands, facing, ai, aiSeed, aiBonus, meta };
}

/** R-ECO-01: the new-game options JSON for the core (`Game.new` / `Game.replay`), or undefined without a bonus. */
export function gameOptions(ai: number | null, aiBonus: number): string | undefined {
  return ai !== null && aiBonus !== 0 ? JSON.stringify({ income_bonus_pct: { [ai]: aiBonus } }) : undefined;
}
