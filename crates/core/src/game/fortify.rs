//! R-ENG-01: an engineer digs field fortifications in its own hex.

use crate::data::UnitTag;
use crate::error::{FortifyError, RuleError};
use crate::hex::Hex;
use crate::side::SideId;

use super::{Event, GameState, UnitId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct FortWork {
    pub(super) unit: UnitId,
    side: SideId,
}

impl GameState {
    pub fn fortifications(&self) -> impl Iterator<Item = (Hex, bool)> + '_ {
        self.forts
            .iter()
            .copied()
            .map(|hex| (hex, true))
            .chain(self.fort_work.keys().copied().map(|hex| (hex, false)))
    }

    pub fn entrenchment_cap(&self, hex: Hex) -> Result<u8, RuleError> {
        let base = self
            .data
            .terrain
            .get(&self.map_terrain(hex)?)?
            .def
            .max_entrench;
        Ok(self.fort_entrenchment_cap(hex, base))
    }

    pub(super) fn fort_entrenchment_cap(&self, hex: Hex, base: u8) -> u8 {
        if self.variants.engineer_fortify && self.forts.contains(&hex) {
            let rule = &self.data.rules.fortify;
            base.saturating_add(rule.extra_entrenchment)
                .min(rule.entrenchment_ceiling)
                .max(base)
        } else {
            base
        }
    }

    pub(super) fn fortify(&mut self, id: UnitId) -> Result<Vec<Event>, RuleError> {
        let refuse = |reason| RuleError::IllegalFortify { unit: id.0, reason };
        if !self.variants.engineer_fortify {
            return Err(refuse(FortifyError::Disabled));
        }
        let unit = self.own_unit(id)?;
        if !self.class(unit)?.has_tag(UnitTag::BuildBridge) {
            return Err(refuse(FortifyError::NotEngineer));
        }
        if unit.acted || unit.reinforced_steps != 0 {
            return Err(refuse(FortifyError::Acted));
        }
        let hex = unit.hex;
        let side = unit.side;
        if self.controller(hex) != Some(side) || self.map.is_closed(hex) || self.unit_frozen(unit) {
            return Err(refuse(FortifyError::NotOwnHex));
        }
        let terrain = self.data.terrain.get(&self.map_terrain(hex)?)?;
        if terrain.def.stronghold
            || terrain.def.impassable
            || (terrain.def.requires_pass && self.map.cell(hex).is_none_or(|cell| !cell.pass))
            || self.sources.contains_key(&hex)
            || self.map.port(hex).is_some()
            || self.map.is_airfield(hex)
            || self.cities.iter().any(|city| city.hex == hex)
            || self.objectives.iter().any(|objective| objective.hex == hex)
            || self.key_hexes.iter().any(|key| key.hex == hex)
        {
            return Err(refuse(FortifyError::ReservedHex));
        }
        if self.forts.contains(&hex) || self.fort_work.contains_key(&hex) {
            return Err(refuse(FortifyError::AlreadyFortified));
        }
        if unit.supply < self.data.rules.fortify.min_supply {
            return Err(refuse(FortifyError::LowSupply));
        }
        let actor = (side, unit.nation.as_deref());
        if self.zoc_for(unit).contains(&hex)
            || self.units.values().any(|enemy| {
                let other = (enemy.side, enemy.nation.as_deref());
                enemy.side != side
                    && hex.is_adjacent(enemy.hex)
                    && !self.at_peace(actor, other)
                    && !self.border_between(actor, other)
                    && !self.hex_across_border(actor, enemy.hex)
            })
        {
            return Err(refuse(FortifyError::EnemyNearby));
        }
        let unit = self
            .units
            .get_mut(&id)
            .ok_or(RuleError::UnknownUnit(id.0))?;
        unit.ap_halves = 0;
        unit.strikes_left = 0;
        unit.can_move = false;
        unit.acted = true;
        self.fort_work.insert(hex, FortWork { unit: id, side });
        Ok(vec![Event::FortificationStarted { unit: id, hex }])
    }

    /// R-ENG-01: cancel work as soon as its engineer leaves the site.
    pub(super) fn cancel_abandoned_forts(&mut self, events: &mut Vec<Event>) {
        self.fort_work.retain(|&hex, work| {
            let valid = self
                .units
                .get(&work.unit)
                .is_some_and(|u| u.hex == hex && u.side == work.side && u.strength > 0)
                && self.control.get(&hex) == Some(&work.side);
            if !valid {
                events.push(Event::FortificationCancelled {
                    unit: work.unit,
                    hex,
                });
            }
            valid
        });
    }

    pub(super) fn finish_forts(&mut self, side: SideId, events: &mut Vec<Event>) {
        self.cancel_abandoned_forts(events);
        self.fort_work.retain(|&hex, work| {
            if work.side != side {
                return true;
            }
            self.forts.insert(hex);
            events.push(Event::FortificationCompleted {
                unit: work.unit,
                hex,
            });
            false
        });
    }
}
