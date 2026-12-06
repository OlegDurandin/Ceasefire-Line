// The enemy phase's summary in the sheet (T-UI-01, designer's decision
// 2026-12-06, variant A): what happened while the enemy moved, shown at the
// start of the player's phase until a unit is selected. Own losses are named
// plainly («12-й батальон «Барак»: −2, осталось 1 из 3», «51-й батальон
// уничтожен у точки «Тель-Азазият»»); enemy units are named only when the
// player saw them at that moment (fog, T-LOS-02) — fire from hidden enemies
// is only counted. Pure: the screen collects the events of each AI step
// together with the enemy units in the player's view around it.

import { genderOf, t, unitName, type Locale } from "./text";
import type { Role, UnitView } from "./types";

/** The parts of a core event (crates/tactical TacEvent, `type`-tagged) the summary reads. */
export interface PhaseEvent {
  type: string;
  unit?: number;
  shooter?: number;
  target?: number;
  hits?: number;
  steps?: number;
  role?: Role;
  hex?: { q: number; r: number };
}

/** One AI step: its events and the enemy units the player saw just before or after it. */
export interface PhaseStep {
  events: PhaseEvent[];
  seen: number[];
}

export interface PhaseLine {
  text: string;
  /** Where it happened (a tap on the line brings the camera there). */
  at: { col: number; row: number } | null;
  tone: "bad" | "good" | "info";
}

export interface PhaseSummaryInput {
  player: Role;
  /** The player's view of the units when the enemy's phase began and when it ended. */
  before: UnitView[];
  after: UnitView[];
  steps: PhaseStep[];
  /** Enemy units the player saw during the phase (the latest view of each). */
  enemies: Map<number, UnitView>;
  keyPoints: { col: number; row: number; name: string }[];
}

const axialToOffset = (h: { q: number; r: number }) => ({ col: h.q, row: h.r + (h.q - (h.q & 1)) / 2 });

function hexDist(a: { col: number; row: number }, b: { col: number; row: number }): number {
  const aq = a.col;
  const ar = a.row - (a.col - (a.col & 1)) / 2;
  const bq = b.col;
  const br = b.row - (b.col - (b.col & 1)) / 2;
  return (Math.abs(aq - bq) + Math.abs(ar - br) + Math.abs(aq + ar - bq - br)) / 2;
}

/** « на точке «X»» on the point, « у точки «X»» within two hexes, else nothing. */
function place(loc: Locale, at: { col: number; row: number }, kps: PhaseSummaryInput["keyPoints"]): string {
  if (!kps.length) return "";
  const k = kps.reduce((a, b) => (hexDist(b, at) < hexDist(a, at) ? b : a));
  const d = hexDist(k, at);
  if (d === 0) return t(loc, "tac.ui.enemy.place_at", { name: k.name });
  if (d <= 2) return t(loc, "tac.ui.enemy.place_near", { name: k.name });
  return "";
}

/** The summary's lines, most important first: own units destroyed, own losses, key points that changed hands, fire at the player, enemy losses seen. */
export function enemyPhaseSummary(loc: Locale, s: PhaseSummaryInput): PhaseLine[] {
  const own = (u: UnitView) => u.role === s.player && u.on_map;
  const ownIds = new Set(s.before.filter(own).map((u) => u.id));
  const after = new Map(s.after.map((u) => [u.id, u]));
  const lines: PhaseLine[] = [];
  // Own units: gone from the view — destroyed; fewer steps — losses (and suppression).
  for (const b of s.before.filter(own)) {
    const a = after.get(b.id);
    const name = unitName(loc, b);
    if (!a) {
      const g = genderOf(name);
      lines.push({ text: t(loc, `tac.ui.enemy.destroyed.${g}`, { unit: name, place: place(loc, b, s.keyPoints) }), at: { col: b.col, row: b.row }, tone: "bad" });
      continue;
    }
    if (a.steps < b.steps) {
      let text = t(loc, "tac.ui.enemy.loss", { unit: name, n: b.steps - a.steps, s: a.steps, m: a.max_steps });
      if (a.suppressed) text += `, ${t(loc, `tac.ui.enemy.suppressed.${genderOf(name)}`)}`;
      lines.push({ text, at: { col: a.col, row: a.row }, tone: "bad" });
    }
  }
  // Fire at the player's units; from enemies the player did not see — only counted.
  let shots = 0;
  let hidden = 0;
  let ownShots = 0;
  let ownHits = 0;
  const enemyLoss = new Map<number, number>();
  const enemyDead = new Set<number>();
  const kpChanges: PhaseLine[] = [];
  for (const st of s.steps) {
    const seen = new Set(st.seen);
    for (const e of st.events) {
      if (e.type === "fired" && e.target !== undefined && e.shooter !== undefined) {
        if (ownIds.has(e.target)) {
          shots++;
          if (!seen.has(e.shooter)) hidden++;
        } else if (ownIds.has(e.shooter)) {
          ownShots++;
          ownHits += e.hits ?? 0;
        }
      } else if ((e.type === "steps_lost" || e.type === "mine_hit") && e.unit !== undefined && !ownIds.has(e.unit) && seen.has(e.unit)) {
        enemyLoss.set(e.unit, (enemyLoss.get(e.unit) ?? 0) + (e.steps ?? 0));
      } else if (e.type === "destroyed" && e.unit !== undefined && !ownIds.has(e.unit) && seen.has(e.unit)) {
        enemyDead.add(e.unit);
      } else if (e.type === "key_point" && e.hex && e.role) {
        const at = axialToOffset(e.hex);
        const k = s.keyPoints.find((x) => x.col === at.col && x.row === at.row);
        if (k) kpChanges.push({ text: t(loc, e.role === s.player ? "tac.ui.enemy.kp_won" : "tac.ui.enemy.kp_lost", { name: k.name }), at, tone: e.role === s.player ? "good" : "bad" });
      }
    }
  }
  // A key point that changed hands comes right after the own losses; «Точки не изменились» goes last.
  lines.push(...kpChanges);
  lines.push({ text: shots === 0 ? t(loc, "tac.ui.enemy.no_shots") : hidden ? t(loc, "tac.ui.enemy.shots_hidden", { n: shots, h: hidden }) : t(loc, "tac.ui.enemy.shots", { n: shots }), at: null, tone: "info" });
  for (const id of enemyDead) {
    const u = s.enemies.get(id);
    if (!u) continue;
    const name = unitName(loc, u);
    const text = t(loc, `tac.ui.enemy.destroyed.${genderOf(name)}`, { unit: name, place: place(loc, u, s.keyPoints) });
    lines.push({ text: t(loc, "tac.ui.enemy.enemy_side", { text }), at: { col: u.col, row: u.row }, tone: "good" });
  }
  for (const [id, n] of enemyLoss) {
    const u = s.enemies.get(id);
    if (!u || enemyDead.has(id) || n <= 0) continue;
    lines.push({ text: t(loc, "tac.ui.enemy.enemy_loss", { unit: unitName(loc, u), n }), at: { col: u.col, row: u.row }, tone: "good" });
  }
  if (ownShots) lines.push({ text: t(loc, "tac.ui.enemy.own_fire", { n: ownShots, h: ownHits }), at: null, tone: "info" });
  if (!kpChanges.length) lines.push({ text: t(loc, "tac.ui.enemy.kp_same"), at: null, tone: "info" });
  return lines;
}
