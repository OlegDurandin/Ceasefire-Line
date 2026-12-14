// Stage 6, step 4: the threshold hint (R-NM-02). The dev server runs
// `sim ai-vs-ai --players v2,v2 --json` on the saved scenario; this reads
// its result as the balance reports do (docs/decisions.md, R-NM-02 «как
// подбирать пороги»): the decisive threshold is the margin from which the
// top ≈ 25% of a side's wins by date start; the ordinary threshold moves
// (minimally) only if side 0's share with half the draws leaves 45–55% or
// draws exceed 35%. Two-sided scenarios only (the sim's margins are side 0
// minus side 1).

/** The part of `sim ai-vs-ai --json` the hint reads. */
export interface SimRun {
  runs: number;
  /** VP of side 0 minus side 1 in the games ended by the date. */
  vp_margins_by_date: number[];
  sudden_death_share: number;
  /** Shares of all games won by each side by sudden death. */
  sudden_death_wins: number[];
}

export interface Threshold {
  side: number;
  decisive: number;
  victory: number;
}

/** R-NM-02 by date, as the core (`vp_outcome`): thresholds in file order, a decisive one ends the search. */
export function winnerByDate(margin0: number, thresholds: Threshold[]): number | null {
  let winner: number | null = null;
  for (const t of thresholds) {
    const m = t.side === 0 ? margin0 : -margin0;
    if (m >= t.decisive) return t.side;
    if (m >= t.victory && winner === null) winner = t.side;
  }
  return winner;
}

/** Side 0's share with half the draws, and the draws, under `thresholds`. */
export function outcome(run: SimRun, thresholds: Threshold[]): { share0: number; draws: number } {
  const n = run.runs || 1;
  let wins0 = (run.sudden_death_wins[0] ?? 0) * n;
  const sdWins = run.sudden_death_wins.reduce((a, b) => a + b, 0);
  let draws = Math.max(0, run.sudden_death_share - sdWins) * n;
  for (const m of run.vp_margins_by_date) {
    const w = winnerByDate(m, thresholds);
    if (w === 0) wins0++;
    else if (w === null) draws++;
  }
  return { share0: (wins0 + draws / 2) / n, draws: draws / n };
}

export const CORRIDOR = { min: 0.45, max: 0.55, maxDraws: 0.35, topShare: 0.25 } as const;

const inCorridor = (o: { share0: number; draws: number }) => o.share0 >= CORRIDOR.min - 1e-9 && o.share0 <= CORRIDOR.max + 1e-9 && o.draws <= CORRIDOR.maxDraws + 1e-9;

export interface SideHint {
  side: number;
  /** Wins of the side by date under the (suggested) ordinary thresholds. */
  winsByDate: number;
  decisive: number | null;
  /** Share of the side's wins by date at or above the suggested decisive threshold. */
  topShare: number | null;
}

export interface Hint {
  runs: number;
  now: { share0: number; draws: number };
  /** The thresholds to write: ordinary ones (moved only when out of the corridor), decisive ones by the top quarter. */
  suggested: Threshold[];
  after: { share0: number; draws: number };
  /** Out of the corridor and no single ordinary threshold brings it back. */
  noShift: boolean;
}

/** The decisive threshold of `side`: the top ≈ 25% of its wins by date (margins from its side). */
function decisiveOf(run: SimRun, thresholds: Threshold[], side: number): SideHint {
  const wins = run.vp_margins_by_date
    .filter((m) => winnerByDate(m, thresholds.map((t) => ({ ...t, decisive: Number.POSITIVE_INFINITY }))) === side)
    .map((m) => (side === 0 ? m : -m))
    .sort((a, b) => b - a);
  if (!wins.length) return { side, winsByDate: 0, decisive: null, topShare: null };
  const d = wins[Math.max(0, Math.ceil(wins.length * CORRIDOR.topShare) - 1)]!;
  return { side, winsByDate: wins.length, decisive: d, topShare: wins.filter((x) => x >= d).length / wins.length };
}

/**
 * R-NM-02: thresholds suggested from a v2–v2 run. Ordinary thresholds stay
 * unless the outcome leaves the corridor; then the smallest move of one side's
 * threshold that brings it back. Decisive ones from the top quarter of wins.
 */
export function hintThresholds(run: SimRun, current: Threshold[]): { hint: Hint; sides: SideHint[] } {
  const now = outcome(run, current);
  let ordinary = current.map((t) => ({ ...t }));
  let noShift = false;
  if (!inCorridor(now)) {
    const margins = run.vp_margins_by_date;
    const span = margins.length ? Math.max(...margins.map(Math.abs)) * 2 + 2 : 0;
    let found: Threshold[] | null = null;
    for (let d = 1; d <= span && !found; d++) {
      for (const t of current) {
        for (const sign of [-1, 1]) {
          const v = t.victory + sign * d;
          const trial = current.map((x) => (x.side === t.side ? { ...x, victory: v, decisive: Math.max(x.decisive, v) } : { ...x }));
          if (inCorridor(outcome(run, trial))) {
            found = trial;
            break;
          }
        }
        if (found) break;
      }
    }
    if (found) ordinary = found;
    else noShift = true;
  }
  const sides = ordinary.map((t) => decisiveOf(run, ordinary, t.side));
  const suggested = ordinary.map((t) => {
    const s = sides.find((x) => x.side === t.side)!;
    return { side: t.side, victory: t.victory, decisive: s.decisive === null ? t.decisive : Math.max(s.decisive, t.victory) };
  });
  return { hint: { runs: run.runs, now, suggested, after: outcome(run, suggested), noShift }, sides };
}
