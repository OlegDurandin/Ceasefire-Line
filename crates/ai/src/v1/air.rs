//! AI v2 «авиаудар по ожидаемой ценности» (R-AI-01, R-AIR-02, R-AIR-03,
//! R-COMBAT-03; designer decision 2026-12-02 «Зонтики „Голан-73“: данные
//! приняты; задачи ИИ v2 — авиаудары и ускорения»), weight `v2.air_value`.
//!
//! A sortie's value, in the striking side's MPP, from the core's forecast
//! (the same code the resolution uses):
//!
//! - gain: the target's expected losses × its MPP per step (weighed by
//!   `attack.nm_weight`), scaled by the share of the striker left after the
//!   interceptors and the SAM umbrella fire (they fire before the strike);
//!   plus the interceptors' expected losses;
//! - losses: the striker's expected steps lost (interception, umbrella,
//!   the target's return fire), capped at its strength, × the MPP per step of
//!   its class (`cost_mpp` / 10 — aircraft are not bought or refitted, so a
//!   step is worth the class price), plus the escorts' losses;
//! - readiness (R-AIR-01): flying costs `sortie_readiness_loss_pct` and the
//!   rest at the start of the next own phase; the readiness the aircraft has
//!   at its next day phase if it flies now, against resting now, is the share
//!   of the gain its next sortie loses, × `v2.air_fatigue_weight` (no day
//!   phase left — free; a night between rests it as resting would).
//!
//! No positive sortie — the aircraft rest.
//!
//! «Удары по гарнизонам целей» (designer decision 2026-12-05, weight
//! `v2.air_objective_weight`): a ground sortie also gains the change of the
//! expected VP of the objectives near the target — the objective's margin
//! × the side's chance to hold it, own power over own and enemy power within
//! `v2.air_objective_radius` (the common currency of the attack target), as
//! the target loses its expected steps — in MPP at the price of the
//! striker's step over the VP the side loses per step (R-NM-01).

use ceasefire_core::combat::FireParams;
use std::collections::BTreeMap;

use ceasefire_core::game::{
    AirBase, AirStrikeForecast, AirUnit, Command, GameState, SourceImpact, Unit,
};
use ceasefire_core::hex::Hex;
use ceasefire_core::side::SideId;

use super::{is_air, objective_margin, power, step_vp, AiV1, Board};

/// MPP per strength step of `class` (the class price over its 10 steps).
pub(super) fn class_step_mpp(s: &GameState, class: &str) -> f64 {
    s.data()
        .units
        .get(class)
        .map_or(10.0, |c| f64::from(c.cost_mpp) / 10.0)
}

fn expected(p: &FireParams, cap: u8) -> f64 {
    (f64::from(p.n) * p.p).min(f64::from(cap))
}

/// A sortie as the v2 AI weighs it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Sortie {
    /// Gain minus losses minus the readiness price, MPP.
    pub(super) value: f64,
    /// Expected enemy steps lost (the target and the interceptors).
    pub(super) enemy_steps: f64,
    /// Expected own steps lost (the striker and its escorts).
    pub(super) own_steps: f64,
    /// The share of the striker left after the interceptors and the umbrella.
    pub(super) left: f64,
    /// The share of a gain the readiness price takes (R-AIR-01).
    pub(super) wear: f64,
}

impl AiV1 {
    /// R-AI-01 v2: the value of sortie `f` by `a` against a target whose
    /// step is worth `target_step` MPP to the side (weighed already).
    pub(super) fn sortie_value(
        &self,
        s: &GameState,
        a: &AirUnit,
        f: &AirStrikeForecast,
        target_step: f64,
        target: Option<&Unit>,
    ) -> Sortie {
        let ratio = self.exchange_ratio(s, a.side);
        let strength = f64::from(a.strength.max(1));
        // The interceptors and the umbrella fire before the strike.
        let group: f64 = f
            .group_duels
            .iter()
            .map(|d| expected(&d.a_fire, a.strength))
            .sum();
        let before = (group + f.umbrella.losses.expected).min(strength);
        let left = (1.0 - before / strength).max(0.0);
        let back = f
            .return_fire
            .as_ref()
            .map_or(0.0, |r| expected(r, a.strength))
            * left;
        let striker_lost = (before + back).min(strength);
        let target_lost = f.strike_losses.expected * left;
        let mut enemy_steps = target_lost;
        let mut gain = target_lost * target_step
            + target.map_or(0.0, |e| self.objective_gain(s, a, e, target_lost));
        let mut own_steps = striker_lost;
        let mut loss = striker_lost * class_step_mpp(s, &a.class);
        // Escorts against interceptors; the strike group fires back too.
        for d in &f.escort_duels {
            if let Some(i) = s.air_unit(d.b) {
                let x = expected(&d.a_fire, i.strength);
                enemy_steps += x;
                gain += x * class_step_mpp(s, &i.class) * ratio(i.side);
            }
            if let Some(e) = s.air_unit(d.a) {
                let x = expected(&d.b_fire, e.strength);
                own_steps += x;
                loss += x * class_step_mpp(s, &e.class);
            }
        }
        for d in &f.group_duels {
            if let Some(i) = s.air_unit(d.a) {
                let x = expected(&d.b_fire, i.strength);
                enemy_steps += x;
                gain += x * class_step_mpp(s, &i.class) * ratio(i.side);
            }
        }
        let wear = self.sortie_wear(s, a);
        Sortie {
            value: gain * (1.0 - wear) - loss,
            enemy_steps,
            own_steps,
            left,
            wear,
        }
    }

    /// R-AIR-01: the share of a sortie's gain its readiness costs — the
    /// readiness `a` lacks at its next own day phase if it flies now, against
    /// resting now, over the readiness it would have then, × the weight.
    fn sortie_wear(&self, s: &GameState, a: &AirUnit) -> f64 {
        let w = self.params.v2.air_fatigue_weight;
        if w <= 0.0 {
            return 0.0;
        }
        let Some(between) = self.phases_to_next_day(s) else {
            return 0.0;
        };
        let air = &s.data().rules.air;
        let rest = air.rest_readiness_gain_pct;
        // Flying: fatigue now, no rest at the next phase start; resting:
        // a rest at every phase start up to the next day phase.
        let mut fly = a.fatigue_pct.saturating_add(air.sortie_readiness_loss_pct);
        let mut idle = a.fatigue_pct.saturating_sub(rest);
        for _ in 0..between {
            fly = fly.saturating_sub(rest);
            idle = idle.saturating_sub(rest);
        }
        let base = f64::from(a.readiness_pct(s.data())) + f64::from(a.fatigue_pct);
        let then = base - f64::from(idle);
        if then <= 0.0 {
            return 1.0;
        }
        (w * f64::from(fly.saturating_sub(idle)) / then).min(1.0)
    }

    /// Own phases strictly between this one and the side's next day phase
    /// (the side moves once a turn); `None` when no day phase is left.
    fn phases_to_next_day(&self, s: &GameState) -> Option<u32> {
        let last = s
            .last_turn()
            .unwrap_or(s.turn() + self.params.pockets.horizon_phases);
        (s.turn() + 1..=last)
            .find(|t| !s.turn_time(*t).night)
            .map(|t| t - s.turn() - 1)
    }

    /// The value of `a` striking ground unit `e` now; `None` if refused.
    pub(super) fn ground_sortie(&self, s: &GameState, a: &AirUnit, e: &Unit) -> Option<Sortie> {
        let f = s.forecast_air_strike(a.id, e.id).ok()?;
        let step = class_step_mpp(s, &e.class) * self.exchange_ratio(s, a.side)(e.side);
        Some(self.sortie_value(s, a, &f, step, Some(e)))
    }

    /// R-AI-01 v2 «удары по гарнизонам целей», R-NM-02: the MPP the side
    /// gains when ground unit `e` loses `steps` — over the objectives within
    /// `v2.air_objective_radius` of it, the margin × the change of the
    /// side's chance to hold the objective (own power over own and enemy
    /// power within the radius), in MPP at the price of the striker's step
    /// over the side's VP per step lost, × `v2.air_objective_weight`.
    fn objective_gain(&self, s: &GameState, a: &AirUnit, e: &Unit, steps: f64) -> f64 {
        let w = self.params.v2.air_objective_weight;
        let per_vp = step_vp(s, a.side);
        if w <= 0.0 || steps <= 0.0 || e.strength == 0 || per_vp <= 0.0 {
            return 0.0;
        }
        let r = self.params.v2.air_objective_radius;
        let reach = match self.params.v2.air_objective_reach {
            0 => r,
            x => x.min(r),
        };
        let lost = power(s, e) * steps / f64::from(e.strength);
        let mut vp = 0.0;
        for o in s
            .objectives()
            .iter()
            .filter(|o| o.hex.distance(e.hex) <= reach)
        {
            let (mut own, mut enemy) = (0.0, 0.0);
            for u in s
                .units()
                .filter(|u| u.hex.distance(o.hex) <= r && !is_air(s, u))
            {
                if u.side == a.side {
                    own += power(s, u);
                } else {
                    enemy += power(s, u);
                }
            }
            if own <= 0.0 || enemy <= 0.0 {
                continue;
            }
            let after = (enemy - lost).max(0.0);
            vp += objective_margin(s, o) * (own / (own + after) - own / (own + enemy));
        }
        vp * w * class_step_mpp(s, &a.class) / per_vp
    }

    /// R-AI-01 v2 «авиаудар по ожидаемой ценности»: the sortie with the best
    /// positive value; the objective bonus ranks those that pass.
    pub(super) fn air_v2(&self, b: &Board) -> Option<Command> {
        if b.s.is_night() {
            return None;
        }
        let mut planes: Vec<&AirUnit> = b
            .s
            .air_units()
            .filter(|a| {
                a.side == b.side && a.sorties == 0 && !a.rebased && !b.refused_units.contains(&a.id)
            })
            .collect();
        planes.sort_by_key(|a| a.id);
        let mut fields: Vec<Hex> =
            b.s.air_units()
                .filter(|a| a.side != b.side)
                .filter_map(|a| match a.base {
                    AirBase::Hex { hex } => Some(hex),
                    _ => None,
                })
                .collect();
        fields.sort();
        fields.dedup();
        // R-AIR-05: enemy sources open to a source strike (the core refuses
        // the rest: range, a unit on it, a main source, the variant off).
        let w = &self.params.v2;
        let sources: Vec<Hex> = if w.source_supply_weight > 0.0 || w.source_income_weight > 0.0 {
            let main = b.s.data().rules.supply.max;
            b.s.source_hexes()
                .filter(|h| b.s.controller(*h).is_some_and(|c| c != b.side))
                .filter(|h| b.s.source(*h).is_some_and(|x| x.base < main))
                .collect()
        } else {
            Vec::new()
        };
        let mut source_gain: BTreeMap<(Hex, u8), f64> = BTreeMap::new();
        let ratio = self.exchange_ratio(b.s, b.side);
        let mut best: Option<(f64, Command)> = None;
        let mut offer = |rank: f64, cmd: Command| {
            if best.as_ref().is_none_or(|(r, _)| rank > *r) {
                best = Some((rank, cmd));
            }
        };
        for a in planes {
            let own = class_step_mpp(b.s, &a.class);
            for e in &b.enemy {
                let Some(v) = self.ground_sortie(b.s, a, e) else {
                    continue;
                };
                if v.value <= 0.0 {
                    continue;
                }
                let mut rank = v.value;
                if b.objectives.contains_key(&e.hex) {
                    rank += self.v2_objective_bonus(b.side) * own;
                }
                offer(
                    rank,
                    Command::AirStrike {
                        unit: a.id,
                        target: e.id,
                    },
                );
            }
            for h in &sources {
                let Ok(f) = b.s.forecast_source_strike(a.id, *h) else {
                    continue;
                };
                let Some(impact) = f.source_impact else {
                    continue;
                };
                let gain = *source_gain
                    .entry((*h, impact.after))
                    .or_insert_with(|| self.source_gain(b.s, *h, impact));
                if gain <= 0.0 {
                    continue;
                }
                let v = self.sortie_value(b.s, a, &f, 0.0, None);
                let value = v.value + gain * v.left * (1.0 - v.wear);
                if value > 0.0 {
                    offer(
                        value,
                        Command::AirStrikeSource {
                            unit: a.id,
                            hex: *h,
                        },
                    );
                }
            }
            for h in &fields {
                let Ok(f) = b.s.forecast_airfield_strike(a.id, *h) else {
                    continue;
                };
                let parked =
                    b.s.air_units()
                        .filter(|p| p.side != b.side && p.base == AirBase::Hex { hex: *h })
                        .map(|p| class_step_mpp(b.s, &p.class) * ratio(p.side))
                        .fold(0.0, f64::max);
                let v = self.sortie_value(b.s, a, &f, parked, None);
                if v.value > 0.0 {
                    offer(
                        v.value,
                        Command::AirStrikeAirfield {
                            unit: a.id,
                            hex: *h,
                        },
                    );
                }
            }
        }
        best.map(|(_, c)| c)
    }

    /// R-AIR-05, R-SUP-01, R-AI-01 v2 «удар по источнику»: the MPP the side
    /// gains when the enemy source at `hex` drops by `impact`. The source
    /// recovers at the start of each owner phase, before supply is recounted
    /// (`captured_recovery_per_turn`), so its owner's phase `k` sees the
    /// source lower by `d_k` = min(base, before + k·r) − min(base, after + k·r)
    /// — nothing at all when the drop is not above one recovery. One such
    /// phase is valued on a what-if copy at the first drop: the owner's
    /// ground units' readiness lost by their lower supply (the other sources
    /// count — the supply map is recounted; R-SUP-05 inertia caps the unit's
    /// drop) × strength × step price × `v2.source_supply_weight`, plus the
    /// owner's income lost × `v2.source_income_weight`; the later phases in
    /// proportion to their drop, up to the game's end.
    fn source_gain(&self, s: &GameState, hex: Hex, impact: SourceImpact) -> f64 {
        let w = &self.params.v2;
        let (Some(owner), Some(src)) = (s.controller(hex), s.source(hex)) else {
            return 0.0;
        };
        let rules = &s.data().rules;
        let r = rules.supply.captured_recovery_per_turn.max(1);
        let at = |v: u8, k: u32| {
            let up = u32::from(v) + k * u32::from(r);
            up.min(u32::from(src.base))
        };
        let phases = match s.last_turn() {
            // The owner's phases after this one, its own phase this turn
            // included when it moves after the active side.
            Some(last) => {
                let later = s.sides().iter().position(|x| x.id == owner)
                    > s.sides().iter().position(|x| x.id == s.active_side());
                last.saturating_sub(s.turn()) + u32::from(later)
            }
            None => self.params.pockets.horizon_phases,
        };
        let drops: Vec<u32> = (1..=phases)
            .map(|k| at(impact.before, k) - at(impact.after, k))
            .take_while(|d| *d > 0)
            .collect();
        let (Some(&first), total) = (drops.first(), drops.iter().sum::<u32>()) else {
            return 0.0;
        };
        let (Ok(before), Ok(after)) = (
            u8::try_from(at(impact.before, 1)),
            u8::try_from(at(impact.after, 1)),
        ) else {
            return 0.0;
        };
        let (Some(hi), Some(lo)) = (
            s.with_source_current(hex, before),
            s.with_source_current(hex, after),
        ) else {
            return 0.0;
        };
        let (Ok(hi_map), Ok(lo_map)) = (hi.hex_supply(owner), lo.hex_supply(owner)) else {
            return 0.0;
        };
        let ratio = self.exchange_ratio(s, s.active_side())(owner);
        let max_drop = rules.supply.max_drop_per_phase;
        let mut units = 0.0;
        for u in s.units().filter(|u| u.side == owner && !is_air(s, u)) {
            let floor = u.supply.saturating_sub(max_drop);
            let was = hi_map.get(u.hex).max(floor);
            let now = lo_map.get(u.hex).max(floor);
            let lost = f64::from(was.saturating_sub(now))
                * rules.readiness.per_supply
                * f64::from(u.morale_pct)
                / 100.0;
            units += lost * f64::from(u.strength) * class_step_mpp(s, &u.class) * ratio;
        }
        let income = match (hi.income_now(owner), lo.income_now(owner)) {
            (Ok(x), Ok(y)) => f64::from(x.saturating_sub(y)),
            _ => 0.0,
        };
        let phase = w.source_supply_weight * units + w.source_income_weight * income;
        phase * f64::from(total) / f64::from(first)
    }

    /// R-TECH-02, R-AI-01 п. 3 (v2): the MPP of sortie value per day phase
    /// a tech level adds — for each own aircraft, over the enemy ground
    /// units it could strike with a positive value on the boosted values,
    /// the mean gain over the value now (no sortie — 0). Which target a
    /// later sortie finds is not known, so every such target counts alike.
    pub(super) fn air_boost_gain(&self, s: &GameState, boosted: &GameState, us: SideId) -> f64 {
        if !self.params.v2.air_boosts || s.is_night() {
            return 0.0;
        }
        let mut planes: Vec<&AirUnit> = s.air_units().filter(|a| a.side == us).collect();
        planes.sort_by_key(|a| a.id);
        let mut total = 0.0;
        for a in planes {
            let Some(then_a) = boosted.air_unit(a.id) else {
                continue;
            };
            let (mut sum, mut n) = (0.0, 0u32);
            for e in s.units().filter(|e| e.side != us && !is_air(s, e)) {
                let then = self
                    .ground_sortie(boosted, then_a, e)
                    .map_or(0.0, |v| v.value.max(0.0));
                if then <= 0.0 {
                    continue;
                }
                let now = self
                    .ground_sortie(s, a, e)
                    .map_or(0.0, |v| v.value.max(0.0));
                sum += then - now;
                n += 1;
            }
            if n > 0 {
                total += sum / f64::from(n);
            }
        }
        total
    }
}
