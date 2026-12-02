//! R-AIR-03 (stage 5): SAM umbrellas fire at sorties before the strike and
//! at helicopter landings (R-AIR-04); R-TECH-01 EW lowers their chance;
//! R-AIR-02 «подавление ПВО» halves the barrage against a SEAD strike.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::air::sam_barrage;
use crate::combat::{Combatant, FireParams};
use crate::data::{GameData, UnitTag};
use crate::error::RuleError;
use crate::hex::Hex;
use crate::prob::{hits_distribution, LossForecast};
use crate::scale::range_in_hexes;
use crate::side::SideId;
use crate::tech::{SideModifier, TechBranch};

use super::{Event, GameState, Unit, UnitId};

/// R-AIR-03: one covering SAM's fire, in firing order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SamFire {
    pub sam: UnitId,
    pub params: FireParams,
}

/// R-AIR-03 + R-COMBAT-03: the umbrella's fire at a sortie or a landing,
/// with the code the resolution uses. Empty when no SAM covers the hex.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UmbrellaForecast {
    /// Covering SAMs, best hit chance first.
    pub fire: Vec<SamFire>,
    /// Steps the target loses before the strike (or the landing).
    pub losses: LossForecast,
    /// R-TECH-01: EW subtracted from every SAM's chance (before clamping).
    pub ew_penalty: f64,
    /// R-AIR-02 «подавление ПВО»: the barrage is × `sam.sead_barrage_mult`.
    pub sead: bool,
}

/// Why a helicopter transfer is refused (R-AIR-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeliError {
    NotHeliborne,
    Night,
    /// Moved, attacked or fired this phase: the transfer replaces movement.
    AlreadyActed,
    LowSupply,
    OutOfRange,
    Occupied,
    Impassable,
    ClosedBorder,
    Ceasefire,
}

fn refuse(id: UnitId, reason: HeliError) -> RuleError {
    RuleError::IllegalHeli { unit: id.0, reason }
}

/// R-AIR-04 forecast: the SAM fire at the landing hex.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeliForecast {
    pub umbrella: UmbrellaForecast,
}

impl GameState {
    /// R-AIR-03, R-SCALE-01: a SAM's umbrella radius in hexes, after its
    /// side's technology (R-TECH-01: mobile SAMs +1 hex at air defence 3);
    /// `None` for other units.
    pub fn sam_radius_hexes(&self, u: &Unit) -> Option<u32> {
        let class = self.data.units.get(&u.class).ok()?;
        if !class.has_tag(UnitTag::Sam) {
            return None;
        }
        let tech = &self.side_state(u.side).ok()?.tech;
        let km = self.data.tech.unit_stats(class, tech).ok()?.sam_radius_km?;
        Some(range_in_hexes(km, self.hex_km))
    }

    /// R-AIR-03: does `u` fire now? A SAM with strength left, not one that
    /// moved since its own phase began when its class may not fire after a
    /// move (`no_fire_after_move`: the static SAM).
    fn sam_ready(&self, u: &Unit) -> bool {
        let Ok(class) = self.data.units.get(&u.class) else {
            return false;
        };
        class.has_tag(UnitTag::Sam)
            && u.strength > 0
            && !(u.moved && class.has_tag(UnitTag::NoFireAfterMove))
    }

    /// R-AIR-03: SAMs hostile to `actor` (side, nation) whose umbrella covers
    /// `hex` and that fire now, by id. A nation in ceasefire with the actor
    /// (R-EVT-01) does not fire.
    pub fn covering_sams(&self, actor: (SideId, Option<&str>), hex: Hex) -> Vec<UnitId> {
        self.units
            .values()
            .filter(|u| u.side != actor.0 && self.sam_ready(u))
            .filter(|u| !self.at_peace(actor, (u.side, u.nation.as_deref())))
            .filter(|u| {
                self.sam_radius_hexes(u)
                    .is_some_and(|r| u.hex.distance(hex) <= r)
            })
            .map(|u| u.id)
            .collect()
    }

    /// R-AIR-03, R-UI-02: hexes under the umbrellas of `side`'s SAMs that
    /// fire now (the «зонтики ПВО» layer, AI hints).
    pub fn umbrella_hexes(&self, side: SideId) -> BTreeSet<Hex> {
        let mut out = BTreeSet::new();
        for u in self.units.values().filter(|u| u.side == side) {
            if !self.sam_ready(u) {
                continue;
            }
            let Some(r) = self.sam_radius_hexes(u) else {
                continue;
            };
            out.extend(self.map.hexes().filter(|h| h.distance(u.hex) <= r));
        }
        out
    }

    /// R-TECH-01: the EW reduction of SAM hit chance against `side`.
    fn ew_penalty(&self, side: SideId) -> Result<f64, RuleError> {
        let tech = &self.side_state(side)?.tech;
        self.data
            .tech
            .side_modifier(SideModifier::SamHitPenalty, tech)
    }

    /// R-AIR-02: may `side`'s strike aircraft of `class` fly «подавление
    /// ПВО»? The class carries `sead` and the side has EW level
    /// `sam.sead_ew_level` (3).
    pub(super) fn sead_capable(&self, side: SideId, class: &str) -> Result<bool, RuleError> {
        let has = self.data.units.get(class)?.has_tag(UnitTag::Sead);
        let level = self.side_state(side)?.tech.level(TechBranch::Ew)?;
        Ok(has && level >= self.data.rules.sam.sead_ew_level)
    }

    /// R-AIR-03: the barrage of the SAMs covering `hex` at `target` (an
    /// aircraft, or a heliborne unit as if it were one, R-AIR-04).
    pub(super) fn umbrella_forecast(
        &self,
        data: &GameData,
        actor: (SideId, Option<&str>),
        hex: Hex,
        target: &Combatant<'_>,
        sead: bool,
    ) -> Result<UmbrellaForecast, RuleError> {
        let ids = self.covering_sams(actor, hex);
        if ids.is_empty() {
            return Ok(UmbrellaForecast::default());
        }
        let sams = ids
            .iter()
            .map(|id| self.combatant(data, self.get_unit(*id)?))
            .collect::<Result<Vec<_>, _>>()?;
        let ew = self.ew_penalty(actor.0)?;
        let mult = if sead {
            data.rules.sam.sead_barrage_mult
        } else {
            1.0
        };
        let fire: Vec<SamFire> = sam_barrage(&data.rules, &sams, target, ew, mult)
            .into_iter()
            .map(|s| SamFire {
                sam: ids[s.sam_index],
                params: s.params,
            })
            .collect();
        let groups: Vec<(u32, f64)> = fire.iter().map(|f| (f.params.n, f.params.p)).collect();
        let dist = hits_distribution(&groups, u32::from(target.strength));
        let losses = LossForecast::from_distribution(
            &dist,
            data.rules.combat.forecast_low_percentile,
            data.rules.combat.forecast_high_percentile,
        );
        Ok(UmbrellaForecast {
            fire,
            losses,
            ew_penalty: ew,
            sead,
        })
    }

    /// R-AIR-03: draws the umbrella's hits, SAM by SAM, capped by what is
    /// left of the target (`strength`); one `SamFire` event per SAM. Returns
    /// the total steps lost. Draws nothing when no SAM fires.
    pub(super) fn umbrella_hits(
        &mut self,
        target: UnitId,
        strength: u8,
        f: &UmbrellaForecast,
        events: &mut Vec<Event>,
    ) -> u8 {
        let mut left = strength;
        for shot in &f.fire {
            let hits = if left == 0 {
                0
            } else {
                u8::try_from(self.hits(&shot.params, Some(left)))
                    .unwrap_or(u8::MAX)
                    .min(left)
            };
            left -= hits;
            events.push(Event::SamFire {
                target,
                sam: shot.sam,
                params: shot.params,
                losses: hits,
            });
        }
        strength - left
    }

    fn check_heli(&self, id: UnitId, to: Hex) -> Result<Unit, RuleError> {
        let u = self.own_unit(id)?.clone();
        let class = self.data.units.get(&u.class)?;
        let Some(km) = class
            .heli_range_km
            .filter(|_| class.has_tag(UnitTag::HeliTransfer))
        else {
            return Err(refuse(id, HeliError::NotHeliborne));
        };
        if self.unit_frozen(&u) {
            return Err(refuse(id, HeliError::Ceasefire));
        }
        if self.is_night() {
            return Err(refuse(id, HeliError::Night));
        }
        if u.acted || !u.can_move {
            return Err(refuse(id, HeliError::AlreadyActed));
        }
        if u.supply < self.data.rules.heli.min_supply {
            return Err(refuse(id, HeliError::LowSupply));
        }
        let d = u.hex.distance(to);
        if d == 0 || d > range_in_hexes(km, self.hex_km) {
            return Err(refuse(id, HeliError::OutOfRange));
        }
        if self.units.values().any(|o| o.hex == to) {
            return Err(refuse(id, HeliError::Occupied));
        }
        let cell = self
            .map
            .cell(to)
            .ok_or_else(|| refuse(id, HeliError::Impassable))?;
        let terrain = self.data.terrain.get(&cell.terrain)?;
        if self.map.is_closed(to)
            || terrain.def.impassable
            || (terrain.def.requires_pass && !cell.pass)
        {
            return Err(refuse(id, HeliError::Impassable));
        }
        if self.border_closed(u.side, to) {
            return Err(refuse(id, HeliError::ClosedBorder));
        }
        Ok(u)
    }

    /// R-AIR-04 forecast: what the umbrella over `to` costs the landing.
    pub fn forecast_heli_transfer(&self, id: UnitId, to: Hex) -> Result<HeliForecast, RuleError> {
        let u = self.check_heli(id, to)?;
        let data = std::sync::Arc::clone(&self.data);
        let me = self.combatant(&data, &u)?;
        Ok(HeliForecast {
            umbrella: self.umbrella_forecast(
                &data,
                (u.side, u.nation.as_deref()),
                to,
                &me,
                false,
            )?,
        })
    }

    /// R-AIR-04: by day, instead of moving, a heliborne unit with supply ≥
    /// `heli.min_supply` flies up to its `heli_range_km`, ignoring ZOC. SAMs
    /// covering the landing hex fire at it as at aircraft (R-AIR-03); after
    /// the landing it loses `heli.landing_readiness_loss_pct` readiness until
    /// its next own phase and does not attack this phase.
    pub(super) fn heli_transfer(&mut self, id: UnitId, to: Hex) -> Result<Vec<Event>, RuleError> {
        let f = self.forecast_heli_transfer(id, to)?;
        let (from, side, strength) = {
            let u = self.get_unit(id)?;
            (u.hex, u.side, u.strength)
        };
        let mut events = Vec::new();
        let lost = self.umbrella_hits(id, strength, &f.umbrella, &mut events);
        let data = std::sync::Arc::clone(&self.data);
        if lost > 0 {
            if let Some(u) = self.units.get_mut(&id) {
                let steps = u.lose_steps(lost, data.rules.morale.loss_per_step);
                let nation = u.nation.clone();
                self.note_nation_losses(nation.as_deref(), steps);
                self.charge_losses(side, steps, &mut events)?;
            }
        }
        if self.get_unit(id)?.strength == 0 {
            self.remove_destroyed(&mut events)?;
            return Ok(events);
        }
        events.push(Event::HeliTransferred { unit: id, from, to });
        // R-MOVE-06: the landing hex changes hands.
        self.take_hex(to, side, &mut events)?;
        let loss = data.rules.heli.landing_readiness_loss_pct;
        let unit = self
            .units
            .get_mut(&id)
            .ok_or(RuleError::UnknownUnit(id.0))?;
        unit.hex = to;
        unit.ap_halves = 0;
        unit.strikes_left = 0;
        unit.can_move = false;
        unit.moved = true;
        unit.acted = true;
        unit.entrenchment = 0;
        unit.landing_penalty_pct = loss;
        Ok(events)
    }
}
