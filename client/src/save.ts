// R-UI-05 autosave: the command log (the deterministic core replays it) plus
// client-only state the log cannot restore — R-UI-03 facing of the models —
// and the new-game parameters the replay needs (R-AI-01 side and seed, the
// difficulty: GDD section 16, the core's `NewGameOptions`). `meta` (turn and
// side to move) is only for the «Загрузить игру» list. Older saves were the
// bare command array or lack the newer fields; they still load (defaults):
// a save before 2026-11-29 has only `aiBonus` (the AI's income bonus) and
// replays with it, without experience or spotting bonuses.

import { decodeReplaySave, type ReplaySave } from "./replay";
import type { Facing } from "./facing";
import type { DifficultyLevel } from "./ui/side-screen";

/** What the «Загрузить игру» list shows without replaying the game. */
export interface SaveMeta {
  turn: number;
  /** Side id to move. */
  side: number;
}

/** The new-game difficulty kept in a save. */
export interface SaveDifficulty {
  /** Level id (`veteran`), or null in an old save. */
  level: string | null;
  /** The core's `NewGameOptions` JSON the game was created with (null — none). */
  options: string | null;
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
  /** R-ECO-01: an old save's income bonus of the AI's side, percent (0 — none or a new save). */
  aiBonus: number;
  /** GDD section 16: the difficulty level and the options the game was created with. */
  difficulty: SaveDifficulty;
  meta: SaveMeta | null;
  replay: ReplaySave | null;
}

export const NO_DIFFICULTY: SaveDifficulty = { level: null, options: null };

export function encodeSave(commands: string, facing: Map<number, Facing>, ai: number | null = null, aiSeed: number | null = null, difficulty: SaveDifficulty = NO_DIFFICULTY, meta: SaveMeta | null = null, aiBonus = 0, replay?: ReplaySave): string {
  return JSON.stringify({
    commands: JSON.parse(commands) as unknown[],
    facing: Object.fromEntries(facing),
    ai,
    aiSeed,
    ...(aiBonus ? { aiBonus } : {}),
    difficulty: difficulty.level,
    options: difficulty.options ? (JSON.parse(difficulty.options) as unknown) : null,
    meta,
    ...(replay && (replay.last || replay.draft) ? { replay } : {}),
  });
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
  if (Array.isArray(v)) return { commands: v, facing: new Map(), ai: null, aiSeed: null, aiBonus: 0, difficulty: NO_DIFFICULTY, meta: null, replay: null };
  if (!v || typeof v !== "object") return null;
  const o = v as { commands?: unknown; facing?: unknown; ai?: unknown; aiSeed?: unknown; aiBonus?: unknown; difficulty?: unknown; options?: unknown; meta?: unknown; replay?: unknown };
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
  const difficulty: SaveDifficulty = {
    level: typeof o.difficulty === "string" ? o.difficulty : null,
    options: o.options && typeof o.options === "object" && !Array.isArray(o.options) ? JSON.stringify(o.options) : null,
  };
  const m = o.meta as { turn?: unknown; side?: unknown } | null | undefined;
  const meta = m && typeof m === "object" && natural(m.turn) && natural(m.side) ? { turn: m.turn, side: m.side } : null;
  return { commands: o.commands, facing, ai, aiSeed, aiBonus, difficulty, meta, replay: decodeReplaySave(o.replay, o.commands.length) };
}

/**
 * R-MODE-02: the new-game options JSON for the core (`Game.new` /
 * `Game.replay`) — the AI's bonuses of `level` for the AI's side and the
 * player's experience stars (level 1) for the other side of a two-sided
 * scenario (as the core's `NewGameOptions::set_difficulty`); undefined for
 * hotseat or a level without bonuses.
 */
export function difficultyOptions(ai: number | null, level: DifficultyLevel): string | undefined {
  const player = level.player_exp_bonus ?? 0;
  const readiness = level.readiness_bonus_pct ?? 0;
  if (ai === null || (!level.income_bonus_pct && !level.exp_bonus && !level.spotting_bonus && !player && !readiness)) return undefined;
  const side = (v: number) => ({ [ai]: v });
  const exp: Record<number, number> = side(level.exp_bonus);
  if (player) exp[1 - ai] = player;
  // GDD rev 264–265: the AI's readiness (the core scales the penalties of levels 1–2 by the scenario's `difficulty_scale_easy`).
  const o: Record<string, unknown> = { income_bonus_pct: side(level.income_bonus_pct), exp_bonus: exp, spotting_bonus: side(level.spotting_bonus) };
  if (readiness) o.readiness_bonus_pct = side(readiness);
  return JSON.stringify(o);
}

/** The options a saved game replays with: the stored ones, else an old save's income bonus. */
export function savedOptions(s: SaveData): string | undefined {
  if (s.difficulty.options) return s.difficulty.options;
  return s.ai !== null && s.aiBonus !== 0 ? JSON.stringify({ income_bonus_pct: { [s.ai]: s.aiBonus } }) : undefined;
}
