//! R-ENG-01: a capable unit digs field fortifications in its own hex.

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
        if self.variants.fortify && self.forts.contains(&hex) {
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
        if !self.variants.fortify {
            return Err(refuse(FortifyError::Disabled));
        }
        let unit = self.own_unit(id)?;
        if !self.class(unit)?.can_fortify {
            return Err(refuse(FortifyError::ClassCannotFortify));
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
        if terrain.def.impassable
            || (terrain.def.requires_pass && self.map.cell(hex).is_none_or(|cell| !cell.pass))
        {
            return Err(refuse(FortifyError::Impassable));
        }
        if self.forts.contains(&hex) || self.fort_work.contains_key(&hex) {
            return Err(refuse(FortifyError::AlreadyFortified));
        }
        if self.zoc_for(unit).contains(&hex) {
            return Err(refuse(FortifyError::EnemyZoc));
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

    pub(super) fn lose_fortifications(&mut self, hex: Hex, events: &mut Vec<Event>) {
        if let Some(work) = self.fort_work.remove(&hex) {
            events.push(Event::FortificationCancelled {
                unit: work.unit,
                hex,
            });
        }
        if self.forts.remove(&hex) {
            events.push(Event::FortificationRemoved { hex });
        }
    }

    /// R-ENG-01: the work belongs to the hex from the moment it starts.
    pub(super) fn finish_forts(&mut self, side: SideId, events: &mut Vec<Event>) {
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
