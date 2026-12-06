//! R-ECO-01..03, R-SUP-03: income, reinforcement, purchases.

use crate::error::{EconomyError, RuleError};
use crate::hex::Hex;
use crate::side::SideId;
use crate::supply::SupplyMap;

use super::{Arrival, Event, GameState, Objective, Unit, UnitId, UnitSetup};

fn refuse(reason: EconomyError) -> RuleError {
    RuleError::IllegalEconomy(reason)
}

/// Integer division rounded half up.
pub(super) fn div_half_up(num: u64, den: u64) -> u64 {
    (2 * num + den) / (2 * den)
}

/// R-ECO-01, GDD section 16: the difficulty bonus — `total × (100 + pct) / 100`,
/// rounded half up, never below 0.
pub(super) fn with_bonus(total: u64, pct: i16) -> u64 {
    let factor = u64::try_from(100 + i64::from(pct)).unwrap_or(0);
    div_half_up(total.saturating_mul(factor), 100)
}

impl GameState {
    /// R-ECO-01: `base + Σ value × supply / max + scheduled + held objectives'
    /// income`, cities summed before rounding (half up); then the side's
    /// difficulty bonus (`with_bonus`).
    pub(super) fn income(&self, side: SideId, supply: &SupplyMap) -> u32 {
        let Ok(state) = self.side_state(side) else {
            return 0;
        };
        let cities: u64 = self
            .cities
            .iter()
            .filter(|c| self.control.get(&c.hex) == Some(&side))
            .map(|c| {
                let pct = if self.port_blockaded(c.hex) {
                    self.data.rules.naval.blockade_income_pct
                } else {
                    100
                };
                u64::from(c.value) * u64::from(supply.get(c.hex)) * u64::from(pct)
            })
            .sum();
        let city_income = div_half_up(cities, 100 * u64::from(self.supply_params.max.max(1)));
        let scheduled: u64 = self
            .scheduled_income
            .iter()
            .filter(|e| e.side == side && e.from_turn <= self.turn)
            .filter(|e| e.until_turn.is_none_or(|u| self.turn <= u))
            .map(|e| u64::from(e.amount))
            .sum();
        let objectives: u64 = self
            .objectives
            .iter()
            .filter(|o| self.control.get(&o.hex) == Some(&side))
            .map(|o| u64::from(self.objective_income(o)))
            .sum();
        let total = u64::from(state.base_income) + city_income + scheduled + objectives;
        u32::try_from(with_bonus(total, state.income_bonus_pct)).unwrap_or(u32::MAX)
    }

    /// R-ECO-01: an objective's income under its modifier
    /// (`objective_income_mod`: × mult, rounded half up, never below 0).
    fn objective_income(&self, o: &Objective) -> u32 {
        match self.income_mods.get(&o.hex) {
            Some(m) => {
                let v = crate::math::round_half_up(f64::from(o.income) * m.mult);
                u32::try_from(v.max(0)).unwrap_or(u32::MAX)
            }
            None => o.income,
        }
    }

    /// R-ECO-01: after `side` collects its income, its objectives' modifiers
    /// count one phase down (and end at zero).
    pub(super) fn spend_income_mods(&mut self, side: SideId, events: &mut Vec<Event>) {
        let held: Vec<Objective> = self
            .objectives
            .iter()
            .filter(|o| self.control.get(&o.hex) == Some(&side))
            .filter(|o| self.income_mods.contains_key(&o.hex))
            .cloned()
            .collect();
        for o in held {
            let income = self.objective_income(&o);
            let Some(m) = self.income_mods.get_mut(&o.hex) else {
                continue;
            };
            m.phases_left = m.phases_left.saturating_sub(1);
            let phases_left = m.phases_left;
            if phases_left == 0 {
                self.income_mods.remove(&o.hex);
            }
            events.push(Event::ObjectiveIncomeModified {
                hex: o.hex,
                side,
                base: o.income,
                income,
                phases_left,
            });
        }
    }

    /// R-ECO-02 + R-SUP-03: price of `steps` steps for this unit now.
    /// Bought units carry no formation tag; a nation only when the side has one.
    pub fn reinforce_cost(&self, id: UnitId, steps: u8, elite: bool) -> Result<u32, RuleError> {
        let unit = self.get_unit(id)?;
        // R-ECO-02 variant: no elite steps next to an enemy unit.
        if elite
            && self.variants.reinforce_locks
            && self
                .units
                .values()
                .any(|e| e.side != unit.side && e.hex.is_adjacent(unit.hex))
        {
            return Err(refuse(EconomyError::EliteNearEnemy));
        }
        self.check_reinforce(unit, steps).map(|(_, cost_pct)| {
            let e = &self.data.rules.economy;
            let class_cost = self.class(unit).map_or(0, |c| c.cost_mpp);
            price(
                class_cost,
                steps,
                e.reinforce_cost_pct,
                cost_pct,
                elite.then_some(e.elite_cost_pct),
            )
        })
    }

    /// Returns the band's steps limit and cost percent.
    fn check_reinforce(&self, unit: &Unit, steps: u8) -> Result<(u8, u32), RuleError> {
        if steps == 0 {
            return Err(refuse(EconomyError::ZeroSteps));
        }
        if unit.acted {
            return Err(refuse(EconomyError::UnitActed));
        }
        let band = self
            .data
            .rules
            .economy
            .band(unit.supply)
            .ok_or(refuse(EconomyError::NoSupply))?;
        if unit.reinforced_steps.saturating_add(steps) > band.max_steps {
            return Err(refuse(EconomyError::StepLimit));
        }
        if unit.strength.saturating_add(steps) > self.data.rules.unit.max_strength {
            return Err(refuse(EconomyError::FullStrength));
        }
        // R-ECO-02 variant `reinforce_supply_cap` (SC adaptation): strength
        // cap by supply band.
        if self.variants.reinforce_supply_cap
            && band
                .strength_cap
                .is_some_and(|cap| unit.strength.saturating_add(steps) > cap)
        {
            return Err(refuse(EconomyError::SupplyCap));
        }
        Ok((band.max_steps, band.cost_pct))
    }

    /// R-ECO-02: elite steps keep experience; green steps dilute it
    /// (`exp × old / new`, floor, in hundredths of a star).
    pub(super) fn reinforce(
        &mut self,
        id: UnitId,
        steps: u8,
        elite: bool,
    ) -> Result<Vec<Event>, RuleError> {
        let unit = self.own_unit(id)?;
        let side = unit.side;
        let cost = self.reinforce_cost(id, steps, elite)?;
        let state = self.side_state_mut(side)?;
        if state.mpp < cost {
            return Err(refuse(EconomyError::NotEnoughMpp));
        }
        state.mpp -= cost;
        let unit = self
            .units
            .get_mut(&id)
            .ok_or(RuleError::UnknownUnit(id.0))?;
        let old = u32::from(unit.strength);
        let new = old + u32::from(steps);
        if !elite {
            unit.exp = (u32::from(unit.exp) * old / new) as u16;
        }
        unit.strength = new as u8;
        unit.reinforced_steps += steps;
        // R-ECO-02 variant: a reinforced unit neither moves nor attacks this phase.
        if self.variants.reinforce_locks {
            unit.ap_halves = 0;
            unit.strikes_left = 0;
            unit.can_move = false;
        }
        Ok(vec![Event::Reinforced {
            unit: id,
            steps,
            elite,
            cost,
        }])
    }

    /// Variant `arrival_choice` (SC п. 26): own sources of current value ≥
    /// `arrival_choice_min_value` with no enemy ground unit next to them
    /// (sorted). Empty when the variant is off.
    pub fn arrival_choices(&self, side: SideId) -> Vec<Hex> {
        if !self.variants.arrival_choice {
            return Vec::new();
        }
        let min = self.data.rules.economy.arrival_choice_min_value;
        let enemy: Vec<Hex> = self
            .units
            .values()
            .filter(|u| u.side != side)
            .filter(|u| {
                self.data
                    .units
                    .get(&u.class)
                    .is_ok_and(|c| c.target_class.is_ground())
            })
            .map(|u| u.hex)
            .collect();
        self.sources
            .iter()
            .filter(|(h, s)| {
                self.control.get(h) == Some(&side)
                    && s.current >= min
                    && !enemy.iter().any(|e| e.distance(**h) <= 1)
            })
            .map(|(&h, _)| h)
            .collect()
    }

    /// R-ECO-02, R-ECO-03; `at` — the chosen arrival source (`arrival_choice`).
    pub(super) fn purchase(
        &mut self,
        class_id: &str,
        at: Option<Hex>,
    ) -> Result<Vec<Event>, RuleError> {
        let class = self.data.units.get(class_id)?;
        if !class.target_class.is_ground() {
            return Err(RuleError::Unsupported(format!(
                "`{class_id}`: buying aircraft and ships (R-TURN-03)"
            )));
        }
        let cost = class.cost_mpp;
        let delay = self.data.rules.economy.purchase_delay_turns;
        let side = self.active_side();
        let arrives_turn = self.turn + delay;
        if let Some(h) = at {
            if !self.arrival_choices(side).contains(&h) {
                return Err(refuse(EconomyError::BadArrival));
            }
        }
        let state = self.side_state_mut(side)?;
        let limit = state.purchase_limits.get(class_id).copied().unwrap_or(0);
        let bought = state.purchased.get(class_id).copied().unwrap_or(0);
        if bought >= limit {
            return Err(refuse(EconomyError::PurchaseLimit));
        }
        if state.mpp < cost {
            return Err(refuse(EconomyError::NotEnoughMpp));
        }
        state.mpp -= cost;
        state.purchased.insert(class_id.to_owned(), bought + 1);
        self.arrivals.push(Arrival {
            side,
            class: class_id.to_owned(),
            turn: arrives_turn,
            at,
        });
        Ok(vec![Event::Purchased {
            side,
            class: class_id.to_owned(),
            cost,
            arrives_turn,
            at,
        }])
    }

    /// R-ECO-02, R-HQ-01: the nation of a bought unit — the side's only
    /// nation (all its tagged units share it), else none.
    fn single_nation(&self, side: SideId) -> Option<String> {
        let mut tags = self
            .units
            .values()
            .filter(|u| u.side == side)
            .filter_map(|u| u.nation.as_deref());
        let first = tags.next()?;
        tags.all(|n| n == first).then(|| first.to_owned())
    }

    /// R-ECO-02: due arrivals appear in free own sources of value ≥
    /// `arrival_source_value` (lowest coordinates first); otherwise they wait.
    pub(super) fn deliver_arrivals(&mut self, side: SideId, nm: u8, events: &mut Vec<Event>) {
        let min_value = self.data.rules.economy.arrival_source_value;
        let max_strength = self.data.rules.unit.max_strength;
        let (due, waiting): (Vec<Arrival>, Vec<Arrival>) = std::mem::take(&mut self.arrivals)
            .into_iter()
            .partition(|a| a.side == side && a.turn <= self.turn);
        self.arrivals = waiting;
        for arrival in due {
            let occupied = self.occupancy();
            // The chosen source if it still qualifies and is free, else the old rule.
            let chosen = arrival
                .at
                .filter(|h| self.arrival_choices(side).contains(h) && !occupied.contains_key(h));
            let spot = chosen.or_else(|| {
                self.sources
                    .iter()
                    .filter(|(h, s)| {
                        self.control.get(h) == Some(&side)
                            && s.current >= min_value
                            && !occupied.contains_key(h)
                    })
                    .map(|(&h, _)| h)
                    .next()
            });
            let Some(hex) = spot else {
                events.push(Event::ArrivalDelayed {
                    side,
                    class: arrival.class.clone(),
                });
                self.arrivals.push(arrival);
                continue;
            };
            let id = UnitId(self.next_unit_id);
            self.next_unit_id += 1;
            let nation = self.single_nation(side);
            let setup = UnitSetup {
                class: arrival.class.clone(),
                side,
                hex,
                strength: max_strength,
                morale_pct: nm,
                exp: 0,
                entrenchment: 0,
                supply: None,
                hq_rating: None,
                formation: None,
                nation,
                model: None,
                name: None,
                offmap_base: None,
            };
            let mut unit = Unit::from_setup(id, &setup, hex);
            unit.exp = self.arrival_exp(side, unit.exp);
            self.units.insert(id, unit);
            events.push(Event::UnitArrived {
                unit: id,
                class: arrival.class,
                hex,
            });
        }
    }
}

/// `class_cost × step_pct% × band_pct% × elite_pct% × steps`, rounded half up.
fn price(class_cost: u32, steps: u8, step_pct: u32, band_pct: u32, elite_pct: Option<u32>) -> u32 {
    let num = u64::from(class_cost)
        * u64::from(step_pct)
        * u64::from(band_pct)
        * u64::from(elite_pct.unwrap_or(100))
        * u64::from(steps);
    u32::try_from(div_half_up(num, 100 * 100 * 100)).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn price_examples() {
        // infantry 60: 6 per step at 100%, 9 at 150%, 12 at 200%
        assert_eq!(price(60, 3, 10, 100, None), 18);
        assert_eq!(price(60, 1, 10, 150, None), 9);
        assert_eq!(price(60, 1, 10, 200, None), 12);
        // elite +20%: 7.2 per step → 2 steps 14.4 → 14
        assert_eq!(price(60, 2, 10, 100, Some(120)), 14);
        // 7.5 rounds half up
        assert_eq!(price(50, 1, 10, 150, None), 8);
    }
}
