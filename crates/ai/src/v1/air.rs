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

use ceasefire_core::combat::FireParams;
use ceasefire_core::game::{AirBase, AirStrikeForecast, AirUnit, Command, GameState, Unit};
use ceasefire_core::hex::Hex;
use ceasefire_core::side::SideId;

use super::{is_air, AiV1, Board};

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
        let mut gain = target_lost * target_step;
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
        Some(self.sortie_value(s, a, &f, step))
    }

    /// R-AI-01 v2 «авиаудар по ожидаемой ценности»: the sortie with the best
    /// positive value; the objective bonus ranks those that pass.
    pub(super) fn air_v2(&self, b: &Board) -> Option<Command> {
        if b.s.is_night() {
            return None;
        }
        let mut planes: Vec<&AirUnit> =
            b.s.air_units()
                .filter(|a| a.side == b.side && a.sorties == 0 && !a.rebased)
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
            for h in &fields {
                let Ok(f) = b.s.forecast_airfield_strike(a.id, *h) else {
                    continue;
                };
                let parked =
                    b.s.air_units()
                        .filter(|p| p.side != b.side && p.base == AirBase::Hex { hex: *h })
                        .map(|p| class_step_mpp(b.s, &p.class) * ratio(p.side))
                        .fold(0.0, f64::max);
                let v = self.sortie_value(b.s, a, &f, parked);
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
