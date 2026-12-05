//! AI v2 «Укрепить» (R-ENG-01, R-AI-01; designer decision 2026-12-05, Б),
//! weight `v2.fortify_weight`.
//!
//! A unit whose class may fortify (`can_fortify`) digs in its own hex when
//! the expected VP of the objectives it helps to hold, in MPP, beats the
//! price of its phase (it loses its AP and strikes). The common currency is
//! that of the strikes on objective garrisons (`air.rs`): an objective's
//! margin × the side's chance to hold it, own power over own and enemy power
//! within `v2.fortify_radius` of it. The fortification raises the hex's
//! entrenchment cap (+2, up to 5); the holder's entrenchment grows as usual
//! (R-SUP-03: `entrench_per_turn` a phase without moving) over the own
//! phases left after the work is done, and the extra levels it reaches by the
//! end multiply its defence (`entrench_defense_bonus`) — that defence,
//! strength × readiness × ground defence, joins the own power.
//!
//! No threat (no enemy ground unit near the objective) — no gain; a unit sent
//! elsewhere by the plan (withdrawal, exit, envelopment, siege, pinning, a
//! guard of another hex), a bridge builder with a crossing site or a unit
//! that can strike an adjacent enemy does not fortify.

use ceasefire_core::game::{Command, GameState, Unit};
use ceasefire_core::hex::Hex;

use super::air::class_step_mpp;
use super::{accepted, is_air, objective_margin, power, step_vp, AiV1, Board};

impl AiV1 {
    /// R-ENG-01: the «Укрепить» order with the best positive value, if any.
    pub(super) fn fortify(&self, b: &Board) -> Option<Command> {
        if self.params.v2.fortify_weight <= 0.0 || !b.s.variants().fortify {
            return None;
        }
        let candidates: Vec<&Unit> = b
            .own
            .iter()
            .copied()
            .filter(|u| !u.acted && u.reinforced_steps == 0 && can_fortify(b.s, u))
            .collect();
        if candidates.is_empty() {
            return None;
        }
        let builders = self.crossing_builders(b);
        let mut best: Option<(f64, Command)> = None;
        for u in candidates {
            if builders.contains(&u.id) || self.sent_elsewhere(b, u) || may_strike(b, u) {
                continue;
            }
            let value = self.fortify_value(b, u);
            if value <= 0.0 || best.as_ref().is_some_and(|(v, _)| *v >= value) {
                continue;
            }
            let c = Command::Fortify { unit: u.id };
            if accepted(b.s, &c) {
                best = Some((value, c));
            }
        }
        best.map(|(_, c)| c)
    }

    /// A role of the phase's plan moves `u` off its hex.
    fn sent_elsewhere(&self, b: &Board, u: &Unit) -> bool {
        let Some(p) = self.plan.as_ref() else {
            return false;
        };
        let away = |h: Option<&Hex>| h.is_some_and(|h| *h != u.hex);
        p.withdraw.contains_key(&u.id)
            || p.exit.contains_key(&u.id)
            || away(p.envelop.get(&u.id))
            || away(p.siege.get(&u.id))
            || away(p.pin.get(&u.id))
            || away(p.guard.get(&u.id))
            || b.s.pending_advance().is_some_and(|a| a.unit == u.id)
    }

    /// R-ENG-01, R-AI-01 v2: the MPP the side gains by fortifying the hex of
    /// `u`, minus the price of its phase.
    pub(super) fn fortify_value(&self, b: &Board, u: &Unit) -> f64 {
        let s = b.s;
        let w = &self.params.v2;
        let per_vp = step_vp(s, b.side);
        if per_vp <= 0.0 || s.fortifications().any(|(h, _)| h == u.hex) {
            return f64::NEG_INFINITY;
        }
        let rules = &s.data().rules;
        let Ok(cap) = s.entrenchment_cap(u.hex) else {
            return f64::NEG_INFINITY;
        };
        let fort = &rules.fortify;
        let raised = cap
            .saturating_add(fort.extra_entrenchment)
            .min(fort.entrenchment_ceiling)
            .max(cap);
        // The work is done at the next own phase; the entrenchment grows at
        // that phase's start and at every later one.
        let growth = s
            .data()
            .units
            .get(&u.class)
            .map_or(1, |c| c.entrench_per_turn);
        let phases = self.own_phases_left(s).saturating_sub(1);
        let reach = u32::from(u.entrenchment).saturating_add(growth.saturating_mul(phases));
        let without = reach.min(u32::from(cap));
        let with = reach.min(u32::from(raised));
        if with <= without {
            return f64::NEG_INFINITY;
        }
        let k = rules.combat.entrench_defense_bonus;
        let mult = (1.0 + k * f64::from(with)) / (1.0 + k * f64::from(without));
        let defence = s
            .data()
            .units
            .get(&u.class)
            .ok()
            .and_then(|c| c.defense.ground)
            .unwrap_or(0.0);
        let holder =
            f64::from(u.strength) * f64::from(u.readiness_pct(&rules.readiness)) / 100.0 * defence;
        let extra = holder * (mult - 1.0);
        if extra <= 0.0 {
            return f64::NEG_INFINITY;
        }
        let r = w.fortify_radius;
        let mut held: Vec<(Hex, f64)> = s
            .objectives()
            .iter()
            .filter(|o| o.hex.distance(u.hex) <= r && s.controller(o.hex) == Some(b.side))
            .map(|o| (o.hex, objective_margin(s, o)))
            .collect();
        // «Рубеж»: own chokepoints of the plan, by the VP the enemy's pocket
        // through them would take.
        if let Some(p) = &self.plan {
            held.extend(
                p.guard_vp
                    .iter()
                    .filter(|(h, _)| h.distance(u.hex) <= r)
                    .map(|(h, vp)| (*h, *vp)),
            );
        }
        let mut vp = 0.0;
        for (hex, margin) in held {
            let (mut own, mut enemy) = (0.0, 0.0);
            for x in s
                .units()
                .filter(|x| x.hex.distance(hex) <= r && !is_air(s, x))
            {
                if x.side == b.side {
                    own += power(s, x);
                } else {
                    enemy += power(s, x);
                }
            }
            if enemy <= 0.0 {
                continue;
            }
            let now = own / (own + enemy);
            let then = (own + extra) / (own + extra + enemy);
            vp += margin * (then - now);
        }
        let step = class_step_mpp(s, &u.class);
        let gain = vp * w.fortify_weight * step / per_vp;
        let cost = w.fortify_phase_cost * step * f64::from(u.strength);
        gain - cost
    }
}

fn can_fortify(s: &GameState, u: &Unit) -> bool {
    s.data().units.get(&u.class).is_ok_and(|c| c.can_fortify)
}

/// «Не укреплять там, где ожидается атака»: `u` has a strike and an attack
/// value, and an enemy ground unit stands next to it.
fn may_strike(b: &Board, u: &Unit) -> bool {
    let attacks =
        b.s.data()
            .units
            .get(&u.class)
            .is_ok_and(|c| c.attack.soft.max(c.attack.hard) > 0.0);
    u.strikes_left > 0
        && attacks
        && b.enemy
            .iter()
            .any(|e| !is_air(b.s, e) && e.hex.is_adjacent(u.hex))
}
