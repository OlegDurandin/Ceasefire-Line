//! AI v2 (R-AI-01, R-MODE-02; designer task 2026-12-01): the behaviours of
//! player `v2` on top of the v1 policy. Each is switched on by a weight of
//! `ai.json` → `players.v2` (`V2Weights`, off by default), so v1 and the
//! baseline play byte for byte as before.

use std::collections::BTreeSet;

use ceasefire_core::game::{GameState, Unit, UnitId};
use ceasefire_core::hex::Hex;
use ceasefire_core::side::SideId;

use super::{is_air, AiV1, Board, Plan};

impl AiV1 {
    /// R-AI-01 п. 3, R-ECO-02 (`reinforce_locks`): worn units at
    /// `v2.refit_strength` or less are refitted, though the plan has them
    /// strike — unless an operation, a chokepoint or a withdrawal sends them.
    pub(super) fn v2_refit(&self, s: &GameState, plan: &Plan, acting: &mut BTreeSet<UnitId>) {
        let at = self.params.v2.refit_strength;
        if at == 0 {
            return;
        }
        acting.retain(|id| {
            let sent = plan.envelop.contains_key(id)
                || plan.pin.contains_key(id)
                || plan.guard.contains_key(id)
                || plan.withdraw.contains_key(id)
                || plan.exit.contains_key(id)
                || plan.siege.contains_key(id);
            sent || s.unit(*id).is_none_or(|u| u.strength > at)
        });
    }

    /// R-ECO-02, R-MODE-02: elite steps for a unit with `v2.elite_from_exp`
    /// experience or more (the difficulty bonus is not diluted).
    pub(super) fn v2_elite(&self, u: &Unit) -> bool {
        let from = self.params.v2.elite_from_exp;
        from > 0 && u.exp >= from
    }
}

impl AiV1 {
    /// R-AI-01, R-MODE-02: how far the attack bar of `side` falls — by
    /// `v2.bar_per_bonus` per difficulty bonus unit (a star of experience,
    /// 10 points of readiness) and by `v2.deadline_bar` in the side's last
    /// `v2.deadline_phases` own phases. 0 in v1.
    pub(super) fn v2_bar_shift(&self, s: &GameState, side: SideId) -> f64 {
        let w = &self.params.v2;
        let mut shift = 0.0;
        if w.bar_per_bonus != 0.0 {
            if let Some(x) = s.side(side) {
                let units = f64::from(x.exp_bonus) + f64::from(x.readiness_bonus_pct.max(0)) / 10.0;
                shift += w.bar_per_bonus * units;
            }
        }
        if w.deadline_phases > 0
            && w.deadline_bar != 0.0
            && self.own_phases_left(s) <= w.deadline_phases
        {
            shift += w.deadline_bar;
        }
        shift
    }
}

impl AiV1 {
    /// R-AI-01 «удержание целей» (`v2.keep_objectives`): `id` stands on an
    /// objective its side holds, an enemy ground unit within
    /// `move.defend_radius` of it — the garrison stays. Only the attacking
    /// side (a `sequence` in the hints) unless `v2.keep_objectives_all`.
    pub(super) fn v2_garrison(&self, b: &Board, id: UnitId) -> bool {
        let w = &self.params.v2;
        if self.fog_garrison(b, id) {
            return true;
        }
        if !w.keep_objectives || !(w.keep_objectives_all || self.v2_attacker(b.side)) {
            return false;
        }
        let Some(u) = b.s.unit(id) else {
            return false;
        };
        let r = if w.hold_radius > 0 && self.v2_offensive(b.side) {
            w.hold_radius
        } else {
            self.params.moves.defend_radius
        };
        u.hq_rating.is_none()
            && b.objectives.contains_key(&u.hex)
            && b.s.controller(u.hex) == Some(b.side)
            && b.enemy
                .iter()
                .any(|e| e.hq_rating.is_none() && !is_air(b.s, e) && e.hex.distance(u.hex) <= r)
    }
}

impl AiV1 {
    /// R-AI-01 «удержание взятого» (`v2.hold_radius`): the garrison of
    /// `v2_garrison` also stays out of the operations' moves (breakthrough,
    /// envelopment) — off while `hold_radius` is 0.
    pub(super) fn v2_holds(&self, b: &Board, id: UnitId) -> bool {
        (self.params.v2.hold_radius > 0 && self.v2_offensive(b.side) && self.v2_garrison(b, id))
            || self.fog_garrison(b, id)
    }

    /// R-MODE-01, R-AI-01: protect a defending garrison using the locally
    /// estimated strength of observed contacts, including aging positions.
    pub(super) fn fog_garrison(&self, b: &Board, id: UnitId) -> bool {
        let min = self.params.fog.garrison_min_steps;
        if !b.observed || min == 0 || !self.params.v2.keep_objectives {
            return false;
        }
        let Some(u) = b.s.unit(id) else { return false };
        let ground = |u: &Unit| u.hq_rating.is_none() && !is_air(b.s, u);
        ground(u)
            && b.s.objectives().iter().any(|o| o.hex == u.hex)
            && b.s.controller(u.hex) == Some(b.side)
            && b.enemy
                .iter()
                .filter(|e| {
                    ground(e)
                        && !b.s.unit_frozen(e)
                        && !b.s.border_closed(b.side, e.hex)
                        && e.hex.distance(u.hex) <= self.params.moves.defend_radius
                })
                .map(|e| u32::from(e.strength))
                .sum::<u32>()
                >= min
    }

    /// R-AI-01 «удержание взятого» (`v2.hold_contact`): `u` of the
    /// attacking side is in contact with an enemy ground unit and no role of
    /// the plan sends it — it holds its hex and digs in.
    pub(super) fn v2_holds_contact(&self, b: &Board, u: &Unit) -> bool {
        if !self.params.v2.hold_contact || !self.v2_offensive(b.side) || u.hq_rating.is_some() {
            return false;
        }
        let sent = self.plan.as_ref().is_some_and(|p| {
            p.envelop.contains_key(&u.id)
                || p.withdraw.contains_key(&u.id)
                || p.exit.contains_key(&u.id)
                || p.guard.contains_key(&u.id)
                || p.siege.contains_key(&u.id)
        });
        !sent
            && b.enemy
                .iter()
                .any(|e| e.hq_rating.is_none() && !is_air(b.s, e) && e.hex.is_adjacent(u.hex))
    }

    /// R-AI-01 «котлы» (`v2.close_contact`): the goal of a free unit of the
    /// attacking side — the nearest enemy ground unit or objective it can
    /// take now (ties by hex), not the far objective of the sequence: the
    /// line closes on every enemy unit, its ZOC cuts the enemy's supply
    /// paths and the pockets close themselves. `None` when off.
    pub(super) fn v2_contact_goal(&self, b: &Board, u: &Unit) -> Option<Hex> {
        if !self.params.v2.close_contact || !self.v2_offensive(b.side) {
            return None;
        }
        let enemies = b
            .enemy
            .iter()
            .filter(|e| e.hq_rating.is_none() && !is_air(b.s, e))
            .filter(|e| {
                !b.s.border_closed(b.side, e.hex)
                    && !e.nation.as_ref().is_some_and(|n| b.s.in_ceasefire(n))
            })
            .map(|e| e.hex);
        let objectives = b
            .objectives
            .keys()
            .copied()
            .filter(|h| super::takeable(b.s, b.side, *h));
        enemies
            .chain(objectives)
            .min_by_key(|h| (h.distance(u.hex), *h))
    }

    /// R-AI-01, R-COMBAT-03 «выбор атак» (`v2.min_exchange`): may the
    /// attacking side make an attack whose forecast takes `gain` MPP of the
    /// enemy (weighed by `attack.nm_weight`) for `loss` MPP of its own?
    /// Always for the other sides and with the weight off.
    pub(super) fn v2_exchange_ok(&self, side: SideId, gain: f64, loss: f64) -> bool {
        let m = self.params.v2.min_exchange;
        if m <= 0.0 || !self.v2_offensive(side) {
            return true;
        }
        gain > 0.0 && gain >= m * loss
    }

    /// R-AI-01 «поиск котлов» (`v2.attacker_pocket_discount`): the factor
    /// on the objective's share an operation pays per unit it takes.
    pub(super) fn v2_pocket_share(&self, side: SideId) -> f64 {
        let d = self.params.v2.attacker_pocket_discount;
        if d > 0.0 && self.v2_offensive(side) {
            (1.0 - d).max(0.0)
        } else {
            1.0
        }
    }

    /// R-AI-01 «охват прежде лобовых атак» (`v2.pocket_first`): may `u`
    /// strike `e`? A unit of the attacking side sent to an operation's
    /// chokepoint, not yet on it, keeps its AP for the envelopment: it
    /// strikes only the unit on the chokepoint or a breakthrough defender of
    /// the plan.
    pub(super) fn v2_may_strike(&self, side: SideId, u: &Unit, e: &Unit) -> bool {
        if !self.params.v2.pocket_first || !self.v2_offensive(side) {
            return true;
        }
        let Some(plan) = &self.plan else {
            return true;
        };
        match plan.envelop.get(&u.id) {
            Some(c) if *c != u.hex => {
                e.hex == *c || plan.breaches.iter().any(|br| br.defender == e.id)
            }
            _ => true,
        }
    }

    /// «Наступающая сторона» of the weights after `attacker_*`: an attacking
    /// side whose scenario hint says `offensive` (else `attacker`); without
    /// either, whose hint aggressiveness reaches `v2.offensive_from`.
    fn v2_offensive(&self, side: SideId) -> bool {
        if !self.v2_attacker(side) {
            return false;
        }
        let h = self.hints.sides.get(&side);
        match h.and_then(|h| h.offensive.or(h.attacker)) {
            Some(flag) => flag,
            None => self.hint_aggressiveness(side) >= self.params.v2.offensive_from,
        }
    }

    /// The side's aggressiveness from the scenario's hints, before the
    /// per-game spread.
    fn hint_aggressiveness(&self, side: SideId) -> f64 {
        self.hints
            .aggressiveness(side, self.params.default_aggressiveness)
    }

    /// The attacking side: its scenario hints give an objective `sequence`
    /// and say `attacker: true`; without the flag, its hint aggressiveness
    /// reaches `v2.attacker_from` (0 — any).
    pub(super) fn v2_attacker(&self, side: SideId) -> bool {
        let Some(h) = self.hints.sides.get(&side) else {
            return false;
        };
        !h.sequence.is_empty()
            && h.attacker
                .unwrap_or_else(|| self.hint_aggressiveness(side) >= self.params.v2.attacker_from)
    }

    /// `move.goal_weight`, or `v2.attacker_goal_weight` for the attacking side.
    pub(super) fn v2_goal_weight(&self, side: SideId) -> f64 {
        let w = self.params.v2.attacker_goal_weight;
        if w > 0.0 && self.v2_attacker(side) {
            w
        } else {
            self.params.moves.goal_weight
        }
    }

    /// `attack.objective_bonus`, or `v2.attacker_objective_bonus` for the attacking side.
    pub(super) fn v2_objective_bonus(&self, side: SideId) -> f64 {
        let w = self.params.v2.attacker_objective_bonus;
        if w > 0.0 && self.v2_attacker(side) {
            w
        } else {
            self.params.attack.objective_bonus
        }
    }
}
