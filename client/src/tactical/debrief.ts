// The battle's debrief on the result screen (designer's decision 2026-12-06,
// UI package P2, item 2): where the points came from, the key moments read
// from the battle's event journal (the first point taken, points lost, heavy
// losses, destroyed units, the turning point) and one or two lines of what
// happened in history. Pure: the screen keeps the events of every applied
// command and AI step (or rebuilds them by replaying the saved commands, which
// is deterministic, T-RES-04); nothing here draws a random number.
//
// After the battle nothing is hidden any more: enemy units are named too (the
// fog of T-LOS-02 is about the battle itself — interpretation 2026-12-06).

import { genderOf, plural, t, type Locale } from "./text";
import type { Role, TacResult, TacRulesFile } from "./types";

/** The parts of a core event (crates/tactical TacEvent, `type`-tagged) the debrief reads. */
export interface JournalEvent {
  type: string;
  turn?: number;
  unit?: number;
  steps?: number;
  role?: Role;
  hex?: { q: number; r: number };
}

/** One applied command (the player's, the AI's or a surrender) and its events. */
export interface JournalEntry {
  role: Role;
  events: JournalEvent[];
}

export interface DebriefInput {
  player: Role;
  journal: JournalEntry[];
  result: TacResult;
  /** Every unit of the battle by its core id (data/tactical/<id>/battle.json order, id = index + 1), the name already in the player's language. */
  units: Map<number, { role: Role; name: string }>;
  keyPoints: { col: number; row: number; name: string }[];
  rules: TacRulesFile;
}

export interface Debrief {
  /** «Вы: точки 1 × 3 + шаги противника 2 = 5», the enemy's line, the losses. */
  score: string[];
  /** In the order they happened, at most MAX_MOMENTS. */
  moments: string[];
}

/** Steps one side loses in one phase that count as heavy losses. */
export const HEAVY_STEPS = 2;
/** The debrief stays short: at most this many key moments. */
export const MAX_MOMENTS = 6;

const other = (r: Role): Role => (r === "attacker" ? "defender" : "attacker");
const axialToOffset = (h: { q: number; r: number }) => ({ col: h.q, row: h.r + (h.q - (h.q & 1)) / 2 });

interface Moment {
  /** Position in the journal (the order of events). */
  at: number;
  /** Lower is kept first when there are too many. */
  prio: number;
  text: string;
}

export function debrief(loc: Locale, d: DebriefInput): Debrief {
  const r = d.result;
  const kp = d.rules.result.key_point;
  const st = d.rules.result.step;
  const nKp = d.keyPoints.length;
  // T-RES-01: points = key points held × kp + destroyed enemy steps × st.
  const attKp = r.key_points_taken;
  const defKp = Math.max(0, nKp - attKp);
  const attSteps = st ? Math.round((r.attacker_points - attKp * kp) / st) : 0;
  const defSteps = st ? Math.round((r.defender_points - defKp * kp) / st) : 0;
  const me = d.player === "attacker" ? { k: attKp, s: attSteps, p: r.attacker_points } : { k: defKp, s: defSteps, p: r.defender_points };
  const them = d.player === "attacker" ? { k: defKp, s: defSteps, p: r.defender_points } : { k: attKp, s: attSteps, p: r.attacker_points };
  const steps = (n: number) => `${n} ${plural(loc, "tac.ui.debrief.steps", n)}`;

  // Walk the journal: turns, control of the key points, steps lost per side, the running margin.
  const name = (h: { q: number; r: number }) => {
    const c = axialToOffset(h);
    return d.keyPoints.find((k) => k.col === c.col && k.row === c.row)?.name ?? "";
  };
  const control = new Map<string, Role>(d.keyPoints.map((k) => [`${k.col},${k.row}`, "defender" as Role]));
  const lost: Record<Role, number> = { attacker: 0, defender: 0 };
  const destroyed: Record<Role, number> = { attacker: 0, defender: 0 };
  const margin = () => {
    const held = (role: Role) => [...control.values()].filter((x) => x === role).length;
    return kp * held("attacker") + st * lost.defender - (kp * held("defender") + st * lost.attacker);
  };
  const moments: Moment[] = [];
  let turn = 1;
  let firstPoint = false;
  const phaseLoss = new Map<string, { turn: number; actor: Role; victim: Role; steps: number; at: number }>();
  const signs: { at: number; turn: number; sign: number; m: number; a: number; dpts: number }[] = [];
  const startSign = Math.sign(margin());
  d.journal.forEach((entry, at) => {
    for (const e of entry.events) {
      if (e.type === "turn_started" && typeof e.turn === "number") turn = e.turn;
      else if (e.type === "key_point" && e.hex && e.role) {
        const key = `${axialToOffset(e.hex).col},${axialToOffset(e.hex).row}`;
        const before = control.get(key);
        control.set(key, e.role);
        if (before === e.role) continue;
        if (e.role === d.player && !firstPoint) {
          firstPoint = true;
          moments.push({ at, prio: 1, text: t(loc, "tac.ui.debrief.first_point", { n: turn, name: name(e.hex) }) });
        } else if (e.role !== d.player && before === d.player) {
          moments.push({ at, prio: 2, text: t(loc, "tac.ui.debrief.point_lost", { n: turn, name: name(e.hex) }) });
        } else if (e.role === d.player) {
          moments.push({ at, prio: 4, text: t(loc, "tac.ui.debrief.point_taken", { n: turn, name: name(e.hex) }) });
        }
      } else if (e.type === "steps_lost" && typeof e.unit === "number" && typeof e.steps === "number") {
        const u = d.units.get(e.unit);
        if (!u) continue;
        lost[u.role] += e.steps;
        const key = `${turn}|${entry.role}|${u.role}`;
        const p = phaseLoss.get(key) ?? { turn, actor: entry.role, victim: u.role, steps: 0, at };
        p.steps += e.steps;
        phaseLoss.set(key, p);
      } else if (e.type === "destroyed" && typeof e.unit === "number") {
        const u = d.units.get(e.unit);
        if (!u) continue;
        destroyed[u.role]++;
        const mine = u.role === d.player;
        moments.push({ at, prio: mine ? 2 : 3, text: t(loc, `tac.ui.debrief.${mine ? "lost_unit" : "killed_unit"}.${genderOf(u.name)}`, { n: turn, unit: u.name }) });
      }
    }
    const m = margin();
    const held = (role: Role) => [...control.values()].filter((x) => x === role).length;
    signs.push({ at, turn, sign: Math.sign(m), m, a: kp * held("attacker") + st * lost.defender, dpts: kp * held("defender") + st * lost.attacker });
  });

  // Heavy losses: the worst phase of each side, if it reached HEAVY_STEPS.
  for (const victim of [d.player, other(d.player)]) {
    const worst = [...phaseLoss.values()].filter((p) => p.victim === victim).sort((a, b) => b.steps - a.steps || a.at - b.at)[0];
    if (!worst || worst.steps < HEAVY_STEPS) continue;
    const phase = t(loc, worst.actor === d.player ? "tac.ui.debrief.phase_you" : "tac.ui.debrief.phase_enemy");
    moments.push({ at: worst.at, prio: 3, text: t(loc, victim === d.player ? "tac.ui.debrief.heavy_you" : "tac.ui.debrief.heavy_them", { n: worst.turn, phase, steps: steps(worst.steps) }) });
  }

  // The turning point: when the final leader took the lead for the last time. Only if the walk agrees with the core's score.
  const finalSign = Math.sign(r.margin);
  const last = signs[signs.length - 1];
  const youLead = (sign: number) => (d.player === "attacker" ? sign > 0 : sign < 0);
  if (last && last.m === r.margin && finalSign !== 0) {
    let turning: (typeof signs)[number] | null = null;
    let prev = startSign;
    for (const s of signs) {
      if (s.sign === finalSign && prev !== finalSign) turning = s;
      prev = s.sign;
    }
    if (turning) {
      const you = d.player === "attacker" ? turning.a : turning.dpts;
      const en = d.player === "attacker" ? turning.dpts : turning.a;
      moments.push({ at: turning.at, prio: 0, text: t(loc, youLead(finalSign) ? "tac.ui.debrief.turn_you" : "tac.ui.debrief.turn_enemy", { n: turning.turn, you, them: en }) });
    } else {
      moments.push({ at: Number.MAX_SAFE_INTEGER, prio: 0, text: t(loc, youLead(finalSign) ? "tac.ui.debrief.lead_you" : "tac.ui.debrief.lead_enemy") });
    }
  }

  const kept = [...moments].sort((a, b) => a.prio - b.prio || a.at - b.at).slice(0, MAX_MOMENTS);
  kept.sort((a, b) => a.at - b.at || a.prio - b.prio);
  // The losses as the score counts them (the enemy's points for steps are the player's lost steps).
  const lossVars = { you: steps(them.s), them: steps(me.s), ku: destroyed[d.player], kt: destroyed[other(d.player)] };
  return {
    score: [
      t(loc, "tac.ui.debrief.score_you", { k: me.k, kp, s: me.s, p: me.p }),
      t(loc, "tac.ui.debrief.score_enemy", { k: them.k, kp, s: them.s, p: them.p }),
      t(loc, "tac.ui.debrief.losses", lossVars),
    ],
    moments: kept.length ? kept.map((m) => m.text) : [t(loc, "tac.ui.debrief.no_moments")],
  };
}
