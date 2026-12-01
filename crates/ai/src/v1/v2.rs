//! AI v2 (R-AI-01, R-MODE-02; designer task 2026-12-01): the behaviours of
//! player `v2` on top of the v1 policy. Each is switched on by a weight of
//! `ai.json` → `players.v2` (`V2Weights`, off by default), so v1 and the
//! baseline play byte for byte as before.

use std::collections::BTreeSet;

use ceasefire_core::game::{GameState, Unit, UnitId};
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
        if !w.keep_objectives || !(w.keep_objectives_all || self.v2_attacker(b.side)) {
            return false;
        }
        let Some(u) = b.s.unit(id) else {
            return false;
        };
        let r = self.params.moves.defend_radius;
        u.hq_rating.is_none()
            && b.objectives.contains_key(&u.hex)
            && b.s.controller(u.hex) == Some(b.side)
            && b.enemy
                .iter()
                .any(|e| e.hq_rating.is_none() && !is_air(b.s, e) && e.hex.distance(u.hex) <= r)
    }
}

impl AiV1 {
    /// The attacking side: its scenario hints give an objective `sequence`.
    fn v2_attacker(&self, side: SideId) -> bool {
        self.hints
            .sides
            .get(&side)
            .is_some_and(|h| !h.sequence.is_empty())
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
