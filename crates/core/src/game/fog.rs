//! R-MODE-01: deterministic observations and combat estimates from known information.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::{combat::ExchangeForecast, error::RuleError, hex::Hex, side::SideId};

use super::{AirBase, AirUnit, Event, GameState, Unit, UnitId, UnitSetup};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Visibility {
    pub hexes: BTreeSet<Hex>,
    pub units: BTreeSet<UnitId>,
    /// R-MODE-01 (designer, 2026-12-05): hexes in contact — an own ground
    /// unit there or adjacent, day or night. Only contact (or a fight)
    /// confirms strength and experience; air reconnaissance and ground sight
    /// reveal position and class only.
    pub contact: BTreeSet<Hex>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Contact {
    pub id: UnitId,
    pub side: SideId,
    pub class: String,
    pub hex: Hex,
    pub air: bool,
    pub naval: Option<&'static str>,
    pub nation: Option<String>,
    pub strength: Option<u8>,
    pub exp: Option<u16>,
    pub sam_radius_hexes: Option<u32>,
    /// R-MODE-01 (designer, 2026-12-05): the turn strength and experience
    /// were last confirmed (contact — an own ground unit adjacent — or a
    /// fight); `None` — unknown.
    pub confirmed_turn: Option<u32>,
    /// Turn when this position was last observed, independently of its stats.
    pub seen_turn: u32,
}

impl Contact {
    /// R-MODE-01 (designer, 2026-12-05): the turn to show beside strength and
    /// experience («по данным хода 3»), or `None` while they are current — the
    /// unit is in sight and was confirmed this turn.
    pub fn dated(&self, now: u32, in_sight: bool) -> Option<u32> {
        let turn = self.strength.and(self.confirmed_turn)?;
        (!in_sight || turn < now).then_some(turn)
    }
}

#[derive(Debug, Serialize)]
pub struct Observation<'a> {
    pub side: SideId,
    pub visibility: Visibility,
    pub own_units: Vec<&'a Unit>,
    pub own_air: Vec<&'a AirUnit>,
    pub enemies: BTreeMap<UnitId, Contact>,
    pub last_known: BTreeMap<UnitId, Contact>,
    /// Ownership is public.
    pub control: &'a BTreeMap<Hex, SideId>,
}

impl GameState {
    fn contact_units(&self) -> impl Iterator<Item = &Unit> {
        self.units().chain(self.naval_units())
    }

    /// R-MODE-01 (designer, 2026-12-05): a side has aircraft ready to fly —
    /// an aircraft with a combat radius, readiness above zero and not grounded
    /// by a ceasefire (the per-phase sortie count and rebasing do not matter).
    pub fn air_recon_ready(&self, side: SideId) -> bool {
        self.air_units().any(|a| {
            a.side == side
                && a.strength > 0
                && self
                    .data
                    .units
                    .get(&a.class)
                    .is_ok_and(|c| c.radius_km.is_some())
                && a.readiness_pct(&self.data) > 0
                && !self.air_frozen(a)
        })
    }

    /// R-MODE-01 (designer, 2026-12-05): air reconnaissance depth in hexes —
    /// `recon_depth_km` (rules, or the scenario's `ranges`) converted by
    /// R-SCALE-01; 0 km — none.
    pub fn recon_depth_hexes(&self) -> u32 {
        let km = self.data.rules.fog.recon_depth_km;
        if km > 0.0 {
            crate::scale::range_in_hexes(km, self.hex_km)
        } else {
            0
        }
    }

    /// R-MODE-01: how far a side's ground units see now — the ground radius,
    /// plus the reconnaissance depth by day with aircraft ready to fly, plus
    /// the difficulty spotting bonus.
    pub fn spotting_radius(&self, side: SideId) -> u32 {
        let bonus = self.side(side).map_or(0, |s| u32::from(s.spotting_bonus));
        self.data
            .rules
            .fog
            .ground_radius_hexes
            .saturating_add(self.recon_reach(side))
            .saturating_add(bonus)
    }

    fn recon_reach(&self, side: SideId) -> u32 {
        if !self.is_night() && self.air_recon_ready(side) {
            self.recon_depth_hexes()
        } else {
            0
        }
    }

    fn visibility(&self, side: SideId) -> Visibility {
        let radius = self.spotting_radius(side);
        let spotters: Vec<_> = self
            .units
            .values()
            .filter(|u| u.side == side)
            .map(|u| u.hex)
            .collect();
        let mut v = Visibility::default();
        for hex in self.map.hexes() {
            let spotted = spotters.iter().any(|origin| origin.distance(hex) <= radius);
            if spotted || !self.variants.fog {
                v.hexes.insert(hex);
            }
        }
        for origin in &spotters {
            v.contact.insert(*origin);
            v.contact.extend(origin.neighbors());
        }
        v.units.extend(
            self.contact_units()
                .filter(|u| u.side == side || v.hexes.contains(&u.hex))
                .map(|u| u.id),
        );
        v.units.extend(
            self.air_units()
                .filter(|a| {
                    a.side == side
                        || !self.variants.fog
                        || matches!(a.base, AirBase::Hex { hex } if v.hexes.contains(&hex))
                })
                .map(|a| a.id),
        );
        v
    }

    /// R-MODE-01: all observable hexes and units of this viewer right now.
    pub fn visible_to(&self, side: SideId) -> Visibility {
        self.visibility(side)
    }

    fn ground_contact(&self, unit: &Unit) -> Contact {
        Contact {
            id: unit.id,
            side: unit.side,
            class: unit.class.clone(),
            hex: unit.hex,
            air: false,
            nation: unit.nation.clone(),
            strength: None,
            exp: None,
            naval: self.naval_unit(unit.id).map(|_| {
                if self.naval_transported(unit.id) {
                    "transport"
                } else {
                    "ship"
                }
            }),
            sam_radius_hexes: self.sam_radius_hexes(unit),
            confirmed_turn: None,
            seen_turn: self.turn,
        }
    }

    fn enemy_contacts(&self, side: SideId, visible: &Visibility) -> BTreeMap<UnitId, Contact> {
        let known = self.contacts.get(&side);
        let enrich = |mut c: Contact, unit_strength, unit_exp| {
            let previous = known.and_then(|m| m.get(&c.id));
            if !self.variants.fog || visible.contact.contains(&c.hex) {
                c.strength = Some(unit_strength);
                c.exp = Some(unit_exp);
                c.confirmed_turn = Some(self.turn);
            } else if let Some(previous) = previous {
                c.strength = previous.strength;
                c.exp = previous.exp;
                c.confirmed_turn = previous.confirmed_turn;
            }
            (c.id, c)
        };
        let ground = self
            .contact_units()
            .filter(|u| u.side != side && visible.units.contains(&u.id))
            .map(|u| enrich(self.ground_contact(u), u.strength, u.exp));
        let air = self
            .air_units()
            .filter(|a| a.side != side && visible.units.contains(&a.id))
            .filter_map(|a| {
                let AirBase::Hex { hex } = a.base else {
                    return None;
                };
                Some(enrich(
                    Contact {
                        id: a.id,
                        side: a.side,
                        class: a.class.clone(),
                        hex,
                        air: true,
                        naval: None,
                        nation: a.nation.clone(),
                        strength: None,
                        exp: None,
                        sam_radius_hexes: None,
                        confirmed_turn: None,
                        seen_turn: self.turn,
                    },
                    a.strength,
                    a.exp,
                ))
            });
        ground.chain(air).collect()
    }

    /// R-MODE-01: own forces, public ownership, current and remembered enemy contacts.
    pub fn observation(&self, side: SideId) -> Observation<'_> {
        let visibility = self.visibility(side);
        let enemies = self.enemy_contacts(side, &visibility);
        let last_known = self
            .contacts
            .get(&side)
            .into_iter()
            .flatten()
            .filter(|(id, c)| !enemies.contains_key(id) && !visibility.hexes.contains(&c.hex))
            .map(|(&id, c)| (id, c.clone()))
            .collect();
        Observation {
            side,
            visibility,
            enemies,
            last_known,
            control: &self.control,
            own_units: self.contact_units().filter(|u| u.side == side).collect(),
            own_air: self.air_units().filter(|a| a.side == side).collect(),
        }
    }

    fn combatants(event: &Event) -> Option<(UnitId, UnitId)> {
        match *event {
            Event::CombatResolved {
                attacker, defender, ..
            } => Some((attacker, defender)),
            Event::Bombarded { unit, target, .. }
            | Event::NavalBombarded { unit, target, .. }
            | Event::AirStrike { unit, target, .. } => Some((unit, target)),
            Event::AirBattle { a, b, .. } => Some((a, b)),
            _ => None,
        }
    }

    pub(super) fn update_contacts(&mut self, before: Option<&Self>, events: &[Event]) {
        if !self.variants.fog {
            return;
        }
        let mut memory = BTreeMap::new();
        for side in self.sides.iter().map(|side| side.id) {
            let view = self.observation(side);
            let mut contacts = view.last_known;
            contacts.extend(view.enemies);
            if let Some(before) = before {
                let owned = |id| {
                    before
                        .unit(id)
                        .or_else(|| before.naval_unit(id))
                        .map(|u| u.side)
                        .or_else(|| before.air_unit(id).map(|a| a.side))
                        == Some(side)
                };
                for (a, b) in events.iter().filter_map(Self::combatants) {
                    let enemy = if owned(a) {
                        b
                    } else if owned(b) {
                        a
                    } else {
                        continue;
                    };
                    if let Some(unit) = self.unit(enemy).or_else(|| self.naval_unit(enemy)) {
                        let mut seen = self.ground_contact(unit);
                        seen.strength = Some(unit.strength);
                        seen.exp = Some(unit.exp);
                        seen.confirmed_turn = Some(self.turn);
                        // A retreat into unobserved ground does not reveal the destination.
                        if !view.visibility.hexes.contains(&seen.hex) {
                            let Some(old) = before.contacts.get(&side).and_then(|c| c.get(&enemy))
                            else {
                                continue;
                            };
                            seen.hex = old.hex;
                            seen.seen_turn = old.seen_turn;
                        }
                        contacts.insert(enemy, seen);
                    } else if let Some(air) = self.air_unit(enemy) {
                        if let Some(seen) = contacts.get_mut(&enemy) {
                            seen.strength = Some(air.strength);
                            seen.exp = Some(air.exp);
                            seen.confirmed_turn = Some(self.turn);
                        }
                    } else {
                        contacts.remove(&enemy);
                    }
                }
            }
            // R-MODE-01 (SC adaptation): a move stopped by a hidden enemy
            // shows the mover the units it ran into (normal observation:
            // position and class; strength only in contact).
            for event in events {
                let Event::MoveStopped { unit, detected, .. } = event else {
                    continue;
                };
                if self.unit(*unit).map(|u| u.side) != Some(side) {
                    continue;
                }
                for enemy in detected {
                    if contacts.contains_key(enemy) {
                        continue;
                    }
                    if let Some(found) = self.unit(*enemy) {
                        let mut seen = self.ground_contact(found);
                        if view.visibility.contact.contains(&found.hex) {
                            seen.strength = Some(found.strength);
                            seen.exp = Some(found.exp);
                            seen.confirmed_turn = Some(self.turn);
                        }
                        contacts.insert(*enemy, seen);
                    }
                }
            }
            memory.insert(side, contacts);
        }
        self.contacts = memory;
    }

    fn estimate_unit(&self, contact: &Contact, strength: u8) -> Unit {
        let readiness = self.data.rules.fog.estimated_readiness_pct;
        let mut unit = Unit::from_setup(
            contact.id,
            &UnitSetup {
                class: contact.class.clone(),
                side: contact.side,
                hex: contact.hex,
                strength,
                exp: contact.exp.unwrap_or(0),
                morale_pct: readiness,
                entrenchment: 0,
                supply: None,
                hq_rating: None,
                formation: None,
                nation: contact.nation.clone(),
                model: None,
                name: None,
                offmap_base: None,
            },
            contact.hex,
        );
        unit.base_readiness_pct = readiness;
        unit.supply = self.supply_params.max;
        unit
    }

    /// R-MODE-01: use the same rule queries with public inputs and known forces.
    /// The copy is a hypothesis; never apply real commands to it.
    pub fn observed_estimate(
        &self,
        side: SideId,
        unknown_strength: u8,
        remembered_sams: bool,
    ) -> Self {
        let mut guess = self.clone();
        if !self.variants.fog {
            return guess;
        }
        let observation = self.observation(side);
        guess.units.retain(|_, u| u.side == side);
        guess.naval.retain(|_, vessel| {
            vessel.unit.side == side || observation.enemies.contains_key(&vessel.unit.id)
        });
        for vessel in guess.naval.values_mut().filter(|v| v.unit.side != side) {
            if let Some(contact) = observation.enemies.get(&vessel.unit.id) {
                vessel.unit =
                    self.estimate_unit(contact, contact.strength.unwrap_or(unknown_strength));
            }
        }
        let contacts = observation.enemies.values().chain(
            observation
                .last_known
                .values()
                .filter(|u| remembered_sams && u.sam_radius_hexes.is_some()),
        );
        for contact in contacts.filter(|u| !u.air && u.naval.is_none()) {
            guess.units.insert(
                contact.id,
                self.estimate_unit(contact, contact.strength.unwrap_or(unknown_strength)),
            );
        }
        guess
            .air
            .retain(|id, a| a.side == side || observation.enemies.contains_key(id));
        for a in guess.air.values_mut().filter(|a| a.side != side) {
            if let Some(contact) = observation.enemies.get(&a.id) {
                a.strength = contact.strength.unwrap_or(unknown_strength);
                a.exp = contact.exp.unwrap_or(0);
                a.morale_pct = self.data.rules.fog.estimated_readiness_pct;
                a.fatigue_pct = 0;
                a.intercepted = false;
                // R-AIR-01: the enemy's «on the ground» order is not observed.
                a.on_ground = false;
                a.rebased = false;
                a.readiness_bonus_pct = 0;
            }
        }
        guess
    }

    pub(super) fn remembered_target(&self, id: UnitId) -> bool {
        self.estimated_ghosts.contains(&id)
    }

    /// R-MODE-01: a read-only planning hypothesis for an observation of this state.
    /// The caller specifies confidence and strength for each contact. Returning
    /// None forgets the contact. Remembered positions can exert threat, but a
    /// remembered identifier is never an attack target.
    pub fn planning_estimate(
        &self,
        view: &Observation<'_>,
        mut estimate: impl FnMut(&Contact, bool) -> Option<u8>,
    ) -> Self {
        let mut guess = self.clone();
        let side = view.side;
        let known_hex = |h: Hex| view.visibility.hexes.contains(&h);
        // A trial may resolve an engagement on the copy. Its dice must not
        // depend on RNG advances from unobserved battles in the live game.
        guess.rng = crate::rng::Pcg32::new(u64::from(self.turn), u64::from(side.0));
        guess.variants.fog = false; // trial commands do not update anyone's observations
        guess.contacts.clear();
        guess.estimated_ghosts.clear();
        guess.units.retain(|_, u| u.side == side);
        guess.naval.retain(|_, v| v.unit.side == side);
        guess.air.retain(|_, a| a.side == side);
        guess.pending_bridges.retain(|p| {
            p.side == side
                || (known_hex(p.a) && known_hex(p.b) && view.enemies.contains_key(&p.engineer))
        });
        guess
            .forts
            .retain(|h| known_hex(*h) || self.controller(*h) == Some(side));
        guess.fort_work.retain(|h, work| {
            known_hex(*h) || self.unit(work.unit).is_some_and(|u| u.side == side)
        });
        guess.arrivals.retain(|a| a.side == side);
        guess.pending_boosts.retain(|b| b.side == side);
        guess.offmap_bases.retain(|b| b.side == side);
        guess.blockaded_ports.retain(|h, _| known_hex(*h));
        guess
            .distant_blockades
            .retain(|(owner, _), _| *owner == side);
        for (h, source) in &mut guess.sources {
            if self.controller(*h) != Some(side) && !known_hex(*h) {
                source.current = source.base;
                source.stockpile = 0;
                source.stocked = false;
            }
        }
        for state in guess.sides.iter_mut().filter(|s| s.id != side) {
            state.mpp = 0;
            state.purchased.clear();
            state.steps_lost = 0;
            state.readiness_bonus_pct = 0;
            state.exp_bonus = 0;
            state.income_bonus_pct = 0;
        }
        for (contacts, remembered) in [(&view.enemies, false), (&view.last_known, true)] {
            for c in contacts.values() {
                let Some(strength) = estimate(c, remembered) else {
                    continue;
                };
                if remembered {
                    guess.estimated_ghosts.insert(c.id);
                }
                if c.air {
                    guess.air.insert(
                        c.id,
                        AirUnit {
                            id: c.id,
                            class: c.class.clone(),
                            side: c.side,
                            base: AirBase::Hex { hex: c.hex },
                            strength,
                            exp: c.exp.unwrap_or(0),
                            nation: c.nation.clone(),
                            morale_pct: self.data.rules.fog.estimated_readiness_pct,
                            fatigue_pct: 0,
                            sorties: 0,
                            flew: false,
                            rebased: false,
                            intercepted: false,
                            on_ground: false,
                            readiness_bonus_pct: 0,
                            model: None,
                            name: None,
                        },
                    );
                } else {
                    let unit = self.estimate_unit(c, strength);
                    if let Some(kind) = c.naval {
                        guess.naval.insert(
                            c.id,
                            super::naval::Vessel::estimate(unit, kind == "transport"),
                        );
                    } else {
                        guess.units.insert(c.id, unit);
                    }
                }
            }
        }
        guess
    }

    /// R-MODE-01: visible estimates use the same forecast as resolution, with
    /// the percentile envelope at minimum, median and maximum unknown steps.
    pub fn forecast_observed_attack(
        &self,
        side: SideId,
        attacker: UnitId,
        target: UnitId,
    ) -> Result<ExchangeForecast, RuleError> {
        if !self.variants.fog {
            return self.forecast_attack(attacker, target);
        }
        let max = self.data.rules.unit.max_strength;
        let mut middle = self
            .observed_estimate(side, max.div_ceil(2), false)
            .forecast_attack(attacker, target)?;
        for strength in [1, max] {
            let edge = self
                .observed_estimate(side, strength, false)
                .forecast_attack(attacker, target)?;
            widen(&mut middle.attacker_losses, edge.attacker_losses);
            widen(&mut middle.defender_losses, edge.defender_losses);
        }
        Ok(middle)
    }
}

pub(super) fn widen(band: &mut crate::prob::LossForecast, edge: crate::prob::LossForecast) {
    band.low = band.low.min(edge.low);
    band.high = band.high.max(edge.high);
}
