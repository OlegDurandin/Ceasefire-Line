// First-time coach of the tactical screen (readability redesign 2026-11-30):
// four tips — select a unit, move, fire, the activation ends — each shown
// when its moment comes, dismissible, remembered in localStorage (wrapped in
// try/catch: private windows and blocked storage just show the tips again).

import { appStorage } from "../storage";

export const COACH_STEPS = ["select", "move", "fire", "end"] as const;
export type CoachStep = (typeof COACH_STEPS)[number];

export interface CoachState {
  /** Steps already seen. */
  done: CoachStep[];
  /** «Больше не показывать». */
  off: boolean;
}

export const COACH_KEY = "cl.tac.coach";

/** What the screen is showing now. */
export interface CoachContext {
  playerToAct: boolean;
  selected: boolean;
  moves: number;
  targets: number;
  /** The player has finished at least one activation. */
  acted: boolean;
}

/** The tip to show now, or null. Each step waits for its moment; the order is the list's. */
export function coachStep(s: CoachState, c: CoachContext): CoachStep | null {
  if (s.off || !c.playerToAct) return null;
  const want = (step: CoachStep) => !s.done.includes(step);
  if (want("select") && !c.selected) return "select";
  if (want("fire") && c.selected && c.targets > 0) return "fire";
  if (want("move") && c.selected && c.moves > 0) return "move";
  if (want("end") && c.acted && !c.selected) return "end";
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
