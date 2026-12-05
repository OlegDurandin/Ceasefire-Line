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
//!
//! «Сапёр» («переправа v2», designer decision 2026-12-05, `v2.sapper_*`):
//! an engineer with no crossing to make walks to an own bridgehead or an own
//! objective under threat within `v2.sapper_radius` and fortifies it there
//! (not on its way); own bridgehead ends count as `v2.sapper_bridgehead_vp`.

use std::collections::BTreeSet;

use ceasefire_core::data::UnitTag;
use ceasefire_core::game::{Command, GameState, Unit};
use ceasefire_core::hex::Hex;

use super::crossing::{bank, has_tag, passable, toward};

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
            if builders.contains(&u.id)
                || self.sent_elsewhere(b, u)
                || may_strike(b, u)
                || self.sapper_bound(b, u)
            {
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
        let heads = self.bridgeheads(b);
        self.fortify_value_at(b, u, u.hex, u.entrenchment, &heads)
    }

    /// The same for `u` standing in `hex` with `entrenchment` («сапёр»:
    /// a hex it would move to, entrenchment 0); `heads` — own bridgeheads
    /// worth `v2.sapper_bridgehead_vp` each.
    fn fortify_value_at(
        &self,
        b: &Board,
        u: &Unit,
        hex: Hex,
        entrenchment: u8,
        heads: &BTreeSet<Hex>,
    ) -> f64 {
        let s = b.s;
        let w = &self.params.v2;
        let per_vp = step_vp(s, b.side);
        if per_vp <= 0.0 || s.fortifications().any(|(h, _)| h == hex) {
            return f64::NEG_INFINITY;
        }
        let rules = &s.data().rules;
        let Ok(cap) = s.entrenchment_cap(hex) else {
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
        let reach = u32::from(entrenchment).saturating_add(growth.saturating_mul(phases));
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
            .filter(|o| o.hex.distance(hex) <= r && s.controller(o.hex) == Some(b.side))
            .map(|o| (o.hex, objective_margin(s, o)))
            .collect();
        // «Рубеж»: own chokepoints of the plan, by the VP the enemy's pocket
        // through them would take.
        if let Some(p) = &self.plan {
            held.extend(
                p.guard_vp
                    .iter()
                    .filter(|(h, _)| h.distance(hex) <= r)
                    .map(|(h, vp)| (*h, *vp)),
            );
        }
        // «Плацдарм» (v2 «сапёр»): own bridgeheads near the hex.
        held.extend(
            heads
                .iter()
                .filter(|h| h.distance(hex) <= r)
                .map(|h| (*h, w.sapper_bridgehead_vp)),
        );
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

impl AiV1 {
    /// «Сапёр» is on: `v2.sapper_radius` with «Укрепить» on.
    fn sapper_on(&self, b: &Board) -> bool {
        let w = &self.params.v2;
        w.sapper_radius > 0 && w.fortify_weight > 0.0 && b.s.variants().fortify
    }

    /// The hexes «сапёр» goes to: own bridgeheads (the far end of a built
    /// bridge and the own hexes next to it on that bank) and own objectives
    /// under threat (an enemy ground unit within `fortify_radius`), not
    /// fortified, not in enemy ZOC.
    fn sapper_targets(&self, b: &Board, heads: &BTreeSet<Hex>) -> BTreeSet<Hex> {
        let s = b.s;
        let r = self.params.v2.fortify_radius;
        let zoc = s.zoc_against(b.side);
        let forts: BTreeSet<Hex> = s.fortifications().map(|(h, _)| h).collect();
        let mut targets = heads.clone();
        for h in heads {
            targets.extend(h.neighbors().into_iter().filter(|n| {
                !s.map().has_canal(*h, *n) && s.controller(*n) == Some(b.side) && !heads.contains(n)
            }));
        }
        targets.extend(s.objectives().iter().map(|o| o.hex).filter(|h| {
            s.controller(*h) == Some(b.side)
                && b.enemy
                    .iter()
                    .any(|x| !is_air(s, x) && x.hex.distance(*h) <= r)
        }));
        targets.retain(|h| passable(s, *h) && !zoc.contains(h) && !forts.contains(h));
        targets
    }

    /// «Сапёр» for engineer `e`: the target hex within `sapper_radius` where
    /// «Укрепить» is worth most (entrenchment 0 there), if `e` does not
    /// already stand on a target; `None` — it fortifies where it stands (or
    /// stays in the rear).
    fn sapper_target(
        &self,
        b: &Board,
        e: &Unit,
        heads: &BTreeSet<Hex>,
        targets: &BTreeSet<Hex>,
    ) -> Option<(f64, Hex)> {
        let s = b.s;
        if targets.contains(&e.hex) {
            return None;
        }
        let mut best: Option<(f64, u32, Hex)> = None;
        for h in targets
            .iter()
            .copied()
            .filter(|h| h.distance(e.hex) <= self.params.v2.sapper_radius)
        {
            if s.unit_at(h).is_some() || !bank(s, e.hex).contains(&h) {
                continue;
            }
            let v = self.fortify_value_at(b, e, h, 0, heads);
            if v <= 0.0 {
                continue;
            }
            let d = e.hex.distance(h);
            if best.is_none_or(|(bv, bd, bh)| v > bv || (v == bv && (d, h) < (bd, bh))) {
                best = Some((v, d, h));
            }
        }
        best.map(|(v, _, h)| (v, h))
    }

    /// An engineer «сапёр» sends elsewhere (it does not dig in on its way).
    fn sapper_bound(&self, b: &Board, u: &Unit) -> bool {
        if !self.sapper_on(b) || !has_tag(b.s, u, UnitTag::BuildBridge) {
            return false;
        }
        let heads = self.bridgeheads(b);
        let targets = self.sapper_targets(b, &heads);
        self.sapper_target(b, u, &heads, &targets).is_some()
    }

    /// R-ENG-01, R-AI-01 «сапёр» (`v2.sapper_radius`): an engineer with no
    /// crossing to make goes to the own bridgehead or objective under threat
    /// within the radius where «Укрепить» is worth most (`fortify_value`
    /// there) and fortifies it the next phase; standing on such a hex, or
    /// with none worth it, it fortifies where it stands or stays in the rear.
    pub(super) fn sapper(&self, b: &Board) -> Option<Command> {
        if !self.sapper_on(b) {
            return None;
        }
        let s = b.s;
        let engineers: Vec<&Unit> = b
            .own
            .iter()
            .copied()
            .filter(|u| {
                !u.acted
                    && u.can_move
                    && u.ap_halves > 0
                    && can_fortify(s, u)
                    && has_tag(s, u, UnitTag::BuildBridge)
            })
            .collect();
        if engineers.is_empty() {
            return None;
        }
        let builders = self.crossing_builders(b);
        let heads = self.bridgeheads(b);
        let targets = self.sapper_targets(b, &heads);
        let mut best: Option<(f64, Hex, &Unit)> = None;
        for e in engineers {
            if builders.contains(&e.id) || self.sent_elsewhere(b, e) {
                continue;
            }
            let Some((v, h)) = self.sapper_target(b, e, &heads, &targets) else {
                continue;
            };
            if best.is_none_or(|(bv, bh, bu)| v > bv || (v == bv && (h, e.id) < (bh, bu.id))) {
                best = Some((v, h, e));
            }
        }
        let (_, h, e) = best?;
        if let Ok(Some(path)) = s.path_to(e.id, h) {
            return Some(Command::Move { unit: e.id, path });
        }
        toward(s, e, h, None).filter(|c| accepted(s, c))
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
