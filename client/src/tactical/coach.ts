// First-battle tutorial of the tactical screen (T-UI-01; phases and goals,
// designer's decisions 2026-12-06): six steps — the objective, select a
// unit, move, fire, end the phase, the enemy's phase — each shown when its
// moment comes in place of the sheet's hint line and gone once the player
// does it (P1 2026-12-06: no «Понятно»; «Не показывать подсказки» in the
// battle menu turns it off), remembered in the app's storage (wrapped in try/catch: private
// windows and blocked storage just show the tips again). The key changed with
// the phases (v2): players who saw the four tips of alternating activations
// get the new ones once.

import { appStorage } from "../storage";

export const COACH_STEPS = ["goal", "select", "move", "fire", "end_phase", "enemy"] as const;
export type CoachStep = (typeof COACH_STEPS)[number];

export interface CoachState {
  /** Steps already seen. */
  done: CoachStep[];
  /** «Больше не показывать». */
  off: boolean;
}

export const COACH_KEY = "cl.tac.coach.v2";

/** What the screen is showing now. */
export interface CoachContext {
  playerToAct: boolean;
  /** The enemy's phase is being played. */
  enemyPhase: boolean;
  selected: boolean;
  moves: number;
  targets: number;
  /** The player has given at least one order. */
  acted: boolean;
  /** The player's units that have not acted in this phase. */
  readyUnits: number;
}

/** The tip to show now, or null. Each step waits for its moment; the order is the list's. */
export function coachStep(s: CoachState, c: CoachContext): CoachStep | null {
  if (s.off) return null;
  const want = (step: CoachStep) => !s.done.includes(step);
  if (c.enemyPhase) return want("enemy") && !want("end_phase") ? "enemy" : null;
  if (!c.playerToAct) return null;
  if (want("goal") && !c.selected) return "goal";
  if (want("goal")) return null;
  if (want("select") && !c.selected) return "select";
  if (want("fire") && c.selected && c.targets > 0) return "fire";
  if (want("move") && c.selected && c.moves > 0) return "move";
  // The tip stands in for the hint line (P1 2026-12-06): only once every unit has acted, not over the next unit's hint.
  if (want("end_phase") && !c.selected && c.readyUnits === 0) return "end_phase";
  return null;
}

export function markDone(s: CoachState, step: CoachStep): CoachState {
  return s.done.includes(step) ? s : { ...s, done: [...s.done, step] };
}

export function parseCoach(raw: string | null): CoachState {
  try {
    const v = JSON.parse(raw ?? "") as Partial<CoachState>;
    const done = Array.isArray(v.done) ? v.done.filter((x): x is CoachStep => (COACH_STEPS as readonly string[]).includes(x)) : [];
    return { done, off: v.off === true || done.length === COACH_STEPS.length };
  } catch {
    return { done: [], off: false };
  }
}

export function loadCoach(): CoachState {
  try {
    return parseCoach(appStorage().getItem(COACH_KEY));
  } catch {
    return { done: [], off: false };
  }
}

export function saveCoach(s: CoachState): void {
  try {
    appStorage().setItem(COACH_KEY, JSON.stringify(s));
  } catch {
    // Storage blocked: the tips come back next time.
  }
}
