//! R-NAV-04: embark a ground unit and land it using the ordinary ground exchange.

use crate::combat::{forecast_ground, ground_inputs, ExchangeForecast, FireInput};
use crate::error::{MoveError, RuleError};
use crate::hex::Hex;

use super::super::DeclaredAttack;
use super::{is_sea, move_error, Event, GameState, Unit, UnitId, Vessel};

struct LandingAttack {
    declared: DeclaredAttack,
    inputs: [FireInput; 2],
}

impl GameState {
    pub fn naval_transported(&self, id: UnitId) -> bool {
        self.naval
            .get(&id)
            .is_some_and(|v| v.embarked_turn.is_some())
    }

    /// R-NAV-04: one idle ground unit launches into one adjacent free sea hex.
    pub fn embark_targets(&self, id: UnitId) -> Result<Vec<Hex>, RuleError> {
        let u = self.own_unit(id)?;
        if !self.own_port(u.side, u.hex)
            || u.acted
            || u.reinforced_steps > 0
            || !u.can_move
            || self.unit_frozen(u)
            || self.in_combat(id)
        {
            return Ok(Vec::new());
        }
        Ok(u.hex
            .neighbors()
            .into_iter()
            .filter(|&h| {
                is_sea(&self.map, h) && !self.map.is_closed(h) && self.naval_at(h).is_none()
            })
            .collect())
    }

    pub(in crate::game) fn naval_embark(
        &mut self,
        id: UnitId,
        at: Hex,
    ) -> Result<Vec<Event>, RuleError> {
        if !self.embark_targets(id)?.contains(&at) {
            return Err(move_error(id, MoveError::CannotMove));
        }
        let mut unit = self.units.remove(&id).ok_or(RuleError::UnknownUnit(id.0))?;
        let from = unit.hex;
        unit.hex = at;
        Self::finish_amphibious_action(&mut unit);
        unit.attached_hq = None;
        let mut vessel = Vessel::new(unit, Some(from));
        vessel.embarked_turn = Some(self.turn);
        self.naval.insert(id, vessel);
        Ok(vec![Event::NavalEmbarked { unit: id, from, at }])
    }

    /// R-NAV-04: count the launch hex once and follow traversable sea to shore.
    pub fn landing_targets(&self, id: UnitId) -> Result<Vec<Hex>, RuleError> {
        let u = self.own_vessel(id)?;
        if u.acted
            || !self
                .naval
                .get(&id)
                .and_then(|v| v.embarked_turn)
                .is_some_and(|turn| turn < self.turn)
        {
            return Ok(Vec::new());
        }
        let range = self.data.rules.naval.landing_range_hexes;
        if range == 0 {
            return Ok(Vec::new());
        }
        let seas = self.water_routes(u.hex, u.side, range - 1, true);
        let beaches: std::collections::BTreeSet<_> = seas
            .keys()
            .copied()
            .filter(|&h| is_sea(&self.map, h))
            .chain(std::iter::once(u.hex))
            .flat_map(Hex::neighbors)
            .filter(|&hex| {
                self.coast(hex)
                    && !self.hex_across_border((u.side, u.nation.as_deref()), hex)
                    && self.unit_at(hex).is_none_or(|d| {
                        let actor = (u.side, u.nation.as_deref());
                        let enemy = (d.side, d.nation.as_deref());
                        u.side != d.side
                            && !self.in_combat(d.id)
                            && !self.at_peace(actor, enemy)
                            && !self.border_between(actor, enemy)
                    })
            })
            .collect();
        Ok(beaches.into_iter().collect())
    }

    fn landing_plan(
        &self,
        id: UnitId,
        to: Hex,
    ) -> Result<(Unit, Option<LandingAttack>), RuleError> {
        if !self.landing_targets(id)?.contains(&to) {
            return Err(move_error(id, MoveError::CannotMove));
        }
        let mut unit = self.own_vessel(id)?.clone();
        Self::finish_amphibious_action(&mut unit);
        unit.naval_landing_penalty_pct = self.data.rules.naval.landing_readiness_loss_pct;
        let Some(defender) = self.unit_at(to) else {
            return Ok((unit, None));
        };
        let (att, def, mut ctx) = self.ground_sides(&self.data, &unit, defender)?;
        ctx.across_canal = false;
        ctx.attack_mult *= self.data.rules.naval.landing_attack_mult;
        let forecast = forecast_ground(&self.data.rules.combat, &att, &def, &ctx)?;
        let attack = DeclaredAttack {
            attacker: id,
            defender: defender.id,
            forecast,
            defender_readiness_pct: def.readiness_pct,
            attacker_strength: unit.strength,
            defender_strength: defender.strength,
            defender_hex: to,
            occupies: false,
            by_boat: false,
        };
        let inputs = ground_inputs(&self.data.rules.combat, &att, &def, &ctx)?;
        Ok((
            unit,
            Some(LandingAttack {
                declared: attack,
                inputs,
            }),
        ))
    }

    pub fn forecast_naval_landing(
        &self,
        id: UnitId,
        to: Hex,
    ) -> Result<Option<ExchangeForecast>, RuleError> {
        Ok(self
            .landing_plan(id, to)?
            .1
            .map(|attack| attack.declared.forecast))
    }

    pub fn explain_naval_landing(
        &self,
        id: UnitId,
        to: Hex,
    ) -> Result<Option<[FireInput; 2]>, RuleError> {
        Ok(self.landing_plan(id, to)?.1.map(|attack| attack.inputs))
    }

    pub(in crate::game) fn naval_land(
        &mut self,
        id: UnitId,
        to: Hex,
    ) -> Result<Vec<Event>, RuleError> {
        let (mut unit, attack) = self.landing_plan(id, to)?;
        let from = unit.hex;
        let mut vessel = self.naval.remove(&id).ok_or(RuleError::UnknownUnit(id.0))?;
        let mut events = Vec::new();
        if let Some(attack) = attack {
            unit.attacks_made += 1;
            unit.fought = true;
            self.units.insert(id, unit);
            events.extend(self.conclude(&attack.declared, crate::tactical::CombatSource::Auto)?);
            let remaining = self.units.remove(&id);
            if remaining.is_none() || self.unit_at(to).is_some() {
                if let Some(mut remaining) = remaining {
                    remaining.naval_landing_penalty_pct = 0;
                    vessel.unit = remaining;
                    self.naval.insert(id, vessel);
                }
                events.push(Event::NavalLandingRepelled { unit: id, to });
                return Ok(events);
            }
            unit = remaining.ok_or(RuleError::UnknownUnit(id.0))?;
        }
        unit.hex = to;
        self.take_hex(to, unit.side, &mut events)?;
        self.units.insert(id, unit);
        events.push(Event::NavalLanded { unit: id, from, to });
        Ok(events)
    }

    fn finish_amphibious_action(unit: &mut Unit) {
        unit.ap_halves = 0;
        unit.strikes_left = 0;
        unit.can_move = false;
        unit.acted = true;
        unit.moved = true;
        unit.entrenchment = 0;
        unit.breakthrough = false;
    }
}
