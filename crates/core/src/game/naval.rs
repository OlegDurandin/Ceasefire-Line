//! R-NAV-01 and R-TURN-03: vessels occupy a layer independent from the army.

mod amphibious;

use std::collections::{BTreeMap, VecDeque};

use crate::combat::{fire_params, forecast_fire, FireInput, FireParams};
use crate::data::{ap_to_halves, UnitTag};
use crate::error::{AttackError, MoveError, RuleError};
use crate::hex::Hex;
use crate::map::HexMap;
use crate::prob::LossForecast;
use crate::side::SideId;
use crate::supply::SupplyMap;
use crate::unit::readiness_pct;

use super::{Event, GameState, ReadinessBasis, Unit, UnitId};

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Vessel {
    pub(super) unit: Unit,
    home: Option<Hex>,
    embarked_turn: Option<u32>,
}

impl Vessel {
    pub(super) fn new(unit: Unit, home: Option<Hex>) -> Self {
        Self {
            unit,
            home,
            embarked_turn: None,
        }
    }

    /// R-MODE-01: an observed transport flag, without a home port or embark date.
    pub(super) fn estimate(unit: Unit, transport: bool) -> Self {
        Self {
            unit,
            home: None,
            embarked_turn: transport.then_some(0),
        }
    }
}

pub(super) fn is_sea(map: &HexMap, hex: Hex) -> bool {
    map.cell(hex).is_some_and(|cell| cell.terrain == "sea")
}

fn move_error(id: UnitId, reason: MoveError) -> RuleError {
    RuleError::IllegalMove { unit: id.0, reason }
}

fn attack_error(id: UnitId, reason: AttackError) -> RuleError {
    RuleError::IllegalAttack { unit: id.0, reason }
}

impl GameState {
    pub fn naval_units(&self) -> impl Iterator<Item = &Unit> {
        self.naval.values().map(|v| &v.unit)
    }

    pub fn naval_unit(&self, id: UnitId) -> Option<&Unit> {
        self.naval.get(&id).map(|v| &v.unit)
    }

    pub fn naval_at(&self, hex: Hex) -> Option<&Unit> {
        self.naval_units().find(|u| u.hex == hex)
    }

    fn own_vessel(&self, id: UnitId) -> Result<&Unit, RuleError> {
        let u = self.naval_unit(id).ok_or(RuleError::UnknownUnit(id.0))?;
        if u.side != self.active_side() {
            return Err(RuleError::NotYourUnit(id.0));
        }
        if self.unit_frozen(u) {
            return Err(move_error(id, MoveError::ClosedBorder));
        }
        Ok(u)
    }

    fn own_port(&self, side: SideId, hex: Hex) -> bool {
        self.map.port(hex).is_some()
            && self.controller(hex) == Some(side)
            && !self.map.is_closed(hex)
    }

    fn coast(&self, hex: Hex) -> bool {
        !self.map.is_closed(hex)
            && self.map.cell(hex).is_some_and(|cell| {
                self.data.terrain.get(&cell.terrain).is_ok_and(|terrain| {
                    !terrain.def.impassable && (!terrain.def.requires_pass || cell.pass)
                })
            })
            && hex.neighbors().into_iter().any(|h| is_sea(&self.map, h))
    }

    fn sea_cost(&self) -> Result<u32, RuleError> {
        let cost = ap_to_halves(self.data.terrain.get("sea")?.def.ap)?;
        if cost == 0 {
            return Err(RuleError::InvalidData(
                "sea AP cost must be positive".into(),
            ));
        }
        Ok(cost)
    }

    /// R-NAV-01: no ZOC or control changes at sea. Ports can start or end a route.
    fn water_routes(
        &self,
        start: Hex,
        side: SideId,
        limit: u32,
        avoid_vessels: bool,
    ) -> BTreeMap<Hex, (u32, Hex)> {
        let mut routes = BTreeMap::from([(start, (0, start))]);
        let mut queue = VecDeque::from([start]);
        while let Some(from) = queue.pop_front() {
            let distance = routes[&from].0 + 1;
            if distance > limit || (from != start && !is_sea(&self.map, from)) {
                continue;
            }
            for to in from.neighbors() {
                let sea = is_sea(&self.map, to) && !self.map.is_closed(to);
                let port = is_sea(&self.map, from) && self.own_port(side, to);
                if (sea || port)
                    && (!avoid_vessels || self.naval_at(to).is_none())
                    && !routes.contains_key(&to)
                {
                    routes.insert(to, (distance, from));
                    queue.push_back(to);
                }
            }
        }
        routes.remove(&start);
        routes
    }

    fn nearest_port(
        &self,
        start: Hex,
        side: SideId,
        limit: u32,
        avoid_vessels: bool,
    ) -> Option<Hex> {
        if self.own_port(side, start) {
            return Some(start);
        }
        self.water_routes(start, side, limit, avoid_vessels)
            .into_iter()
            .filter(|(hex, _)| self.own_port(side, *hex))
            .min_by_key(|(hex, (distance, _))| (*distance, *hex))
            .map(|(hex, _)| hex)
    }

    pub fn naval_reachable(&self, id: UnitId) -> Result<BTreeMap<Hex, u32>, RuleError> {
        let u = self.own_vessel(id)?;
        if !u.can_move {
            return Ok(BTreeMap::new());
        }
        let cost = self.sea_cost()?;
        Ok(self
            .vessel_routes(u, cost)
            .into_iter()
            .map(|(hex, (distance, _))| (hex, distance * cost))
            .collect())
    }

    pub fn naval_path_to(&self, id: UnitId, to: Hex) -> Result<Option<Vec<Hex>>, RuleError> {
        let u = self.own_vessel(id)?;
        if !u.can_move {
            return Ok(None);
        }
        let routes = self.vessel_routes(u, self.sea_cost()?);
        let mut current = to;
        if !routes.contains_key(&current) {
            return Ok(None);
        }
        let mut path = Vec::new();
        while current != u.hex {
            path.push(current);
            current = routes[&current].1;
        }
        path.reverse();
        Ok(Some(path))
    }

    fn vessel_routes(&self, unit: &Unit, sea_cost: u32) -> BTreeMap<Hex, (u32, Hex)> {
        let mut routes = self.water_routes(unit.hex, unit.side, unit.ap_halves / sea_cost, true);
        if self.naval_transported(unit.id) {
            routes.retain(|&hex, _| is_sea(&self.map, hex));
        }
        routes
    }

    pub(super) fn naval_move(&mut self, id: UnitId, path: &[Hex]) -> Result<Vec<Event>, RuleError> {
        let u = self.own_vessel(id)?;
        let Some(&last) = path.last() else {
            return Err(move_error(id, MoveError::EmptyPath));
        };
        let cost = (path.len() as u32).saturating_mul(self.sea_cost()?);
        if !u.can_move || cost > u.ap_halves {
            return Err(move_error(id, MoveError::NotEnoughAp));
        }
        let transport = self.naval_transported(id);
        let mut from = u.hex;
        for (index, &to) in path.iter().enumerate() {
            if !from.is_adjacent(to) {
                return Err(move_error(id, MoveError::NotAdjacent));
            }
            let sea = is_sea(&self.map, to) && !self.map.is_closed(to);
            let port = !transport
                && index + 1 == path.len()
                && is_sea(&self.map, from)
                && self.own_port(u.side, to);
            if !sea && !port {
                return Err(move_error(id, MoveError::Impassable));
            }
            if self.naval_at(to).is_some() {
                return Err(move_error(id, MoveError::Occupied));
            }
            from = to;
        }
        let port = self.own_port(u.side, last);
        let v = self
            .naval
            .get_mut(&id)
            .ok_or(RuleError::UnknownUnit(id.0))?;
        v.unit.hex = last;
        v.unit.ap_halves -= cost;
        v.unit.moved = true;
        v.unit.acted = true;
        if port {
            v.home = Some(last);
        }
        Ok(vec![Event::NavalMoved {
            unit: id,
            path: path.to_vec(),
            ap_spent_halves: cost,
        }])
    }

    /// R-NAV-01: shares R-COMBAT-04's half shots, fatigue and absence of reply.
    pub fn explain_naval_bombard(
        &self,
        id: UnitId,
        target: UnitId,
    ) -> Result<FireInput, RuleError> {
        if self.remembered_target(target) {
            return Err(RuleError::UnknownUnit(target.0));
        }
        let a = self.own_vessel(id)?;
        let d = self
            .naval_unit(target)
            .or_else(|| self.unit(target))
            .ok_or(RuleError::UnknownUnit(target.0))?;
        if a.side == d.side {
            return Err(attack_error(id, AttackError::NotEnemy));
        }
        if !self.class(a)?.has_tag(UnitTag::ShoreBombard) {
            return Err(attack_error(id, AttackError::CannotBombard));
        }
        if a.strikes_left == 0 {
            return Err(attack_error(id, AttackError::NoStrikes));
        }
        if a.ap_halves < self.ap.attack {
            return Err(attack_error(id, AttackError::NoAp));
        }
        let distance = a.hex.distance(d.hex);
        if distance == 0
            || distance > self.data.rules.naval.bombard_range_hexes
            || (self.naval_unit(target).is_none() && !self.coast(d.hex))
        {
            return Err(attack_error(id, AttackError::OutOfRange));
        }
        let actor = (a.side, a.nation.as_deref());
        let target = (d.side, d.nation.as_deref());
        if self.at_peace(actor, target)
            || self.border_between(actor, target)
            || self.hex_across_border(actor, d.hex)
        {
            return Err(attack_error(id, AttackError::ClosedBorder));
        }
        let mut input = self.bombard_input(&self.data, a, d)?;
        if self.naval_transported(d.id) {
            input.attack = self.combatant(&self.data, a)?.stats.attack.naval;
            input.defense_mult = self.data.rules.naval.transport_defense_mult;
        }
        Ok(input)
    }

    pub fn naval_fire_params(&self, id: UnitId, target: UnitId) -> Result<FireParams, RuleError> {
        Ok(fire_params(
            &self.data.rules.combat,
            &self.explain_naval_bombard(id, target)?,
        ))
    }

    pub fn forecast_naval_bombard(
        &self,
        id: UnitId,
        target: UnitId,
    ) -> Result<LossForecast, RuleError> {
        let params = self.naval_fire_params(id, target)?;
        let strength = self
            .naval_unit(target)
            .or_else(|| self.unit(target))
            .ok_or(RuleError::UnknownUnit(target.0))?
            .strength;
        Ok(forecast_fire(&self.data.rules.combat, &params, strength))
    }

    pub(super) fn naval_bombard(
        &mut self,
        id: UnitId,
        target: UnitId,
    ) -> Result<Vec<Event>, RuleError> {
        let params = self.naval_fire_params(id, target)?;
        let strength = self
            .naval_unit(target)
            .or_else(|| self.unit(target))
            .ok_or(RuleError::UnknownUnit(target.0))?
            .strength;
        let losses = self.hits_against_unit(&params, target, strength);
        if let Some(v) = self.naval.get_mut(&id) {
            v.unit.attacks_made += 1;
            v.unit.acted = true;
            v.unit.fought = true;
            v.unit.strikes_left -= 1;
            v.unit.ap_halves = 0;
            v.unit.can_move = false;
        }
        let mut events = vec![Event::NavalBombarded {
            unit: id,
            target,
            params,
            losses,
        }];
        let rules = &self.data.rules;
        let loss_per_step = rules.morale.loss_per_step;
        let entrench_loss = rules.bombard.entrench_loss;
        let d = self
            .naval
            .get_mut(&target)
            .map(|v| &mut v.unit)
            .or_else(|| self.units.get_mut(&target))
            .ok_or(RuleError::UnknownUnit(target.0))?;
        let lost = d.lose_steps(losses, loss_per_step);
        d.attacks_received += 1;
        d.attacked_by.push(id);
        d.fought = true;
        d.entrenchment = d.entrenchment.saturating_sub(entrench_loss);
        let (side, nation, dead) = (d.side, d.nation.clone(), d.strength == 0);
        self.note_nation_losses(nation.as_deref(), lost);
        self.charge_losses(side, lost, &mut events)?;
        if dead && self.naval.contains_key(&target) {
            self.remove_vessel(target, &mut events)?;
        }
        self.remove_destroyed(&mut events)?;
        Ok(events)
    }

    fn remove_vessel(&mut self, id: UnitId, events: &mut Vec<Event>) -> Result<(), RuleError> {
        let v = self.naval.remove(&id).ok_or(RuleError::UnknownUnit(id.0))?;
        let penalty = self.unit_nm_loss(&v.unit.class, false) as i32;
        events.push(Event::NavalDestroyed { unit: id });
        self.change_nm(
            v.unit.side,
            -penalty,
            super::NmReason::UnitDestroyed {
                unit: id,
                encircled: false,
            },
            events,
        )
    }

    /// R-TURN-03: a lost berth is evacuated immediately, with deterministic ties.
    pub(super) fn evacuate_port(
        &mut self,
        from: Hex,
        controller: SideId,
        events: &mut Vec<Event>,
    ) -> Result<(), RuleError> {
        if self.map.port(from).is_none() {
            return Ok(());
        }
        let Some(unit) = self.naval_at(from).filter(|unit| unit.side != controller) else {
            return Ok(());
        };
        let (id, side) = (unit.id, unit.side);
        let limit = self.data.rules.naval.rebase_range_hexes;
        if let Some(to) = self.nearest_port(from, side, limit, true) {
            let v = self
                .naval
                .get_mut(&id)
                .ok_or(RuleError::UnknownUnit(id.0))?;
            v.home = Some(to);
            v.unit.hex = to;
            let penalty = self.data.rules.naval.rebase_readiness_loss_pct;
            v.unit.event_penalty_pct = v.unit.event_penalty_pct.saturating_add(penalty);
            events.push(Event::NavalRebased { unit: id, from, to });
        } else {
            let (strength, nation) = (unit.strength, unit.nation.clone());
            self.note_nation_losses(nation.as_deref(), strength);
            self.charge_losses(side, strength, events)?;
            self.remove_vessel(id, events)?;
        }
        Ok(())
    }

    pub(super) fn initialize_fleet(
        &mut self,
        supply: &BTreeMap<SideId, SupplyMap>,
    ) -> Result<(), RuleError> {
        for (&side, map) in supply {
            self.refresh_fleet(side, map)?;
        }
        Ok(())
    }

    /// R-SUP-02: each vessel uses the current supply of its home port.
    pub(super) fn refresh_fleet(
        &mut self,
        side: SideId,
        supply: &SupplyMap,
    ) -> Result<(), RuleError> {
        let homes: BTreeMap<_, _> = self
            .naval
            .values()
            .filter(|v| v.unit.side == side && !self.unit_frozen(&v.unit))
            .map(|v| {
                let home = v.home.filter(|&h| self.own_port(side, h)).or_else(|| {
                    self.nearest_port(v.unit.hex, side, self.map.hexes().count() as u32, false)
                });
                (v.unit.id, home)
            })
            .collect();
        let data = &self.data;
        let difficulty = i32::from(self.side_state(side)?.readiness_bonus_pct);
        let morale_factor = self.readiness_morale_factor_pct(side);
        for (id, home) in homes {
            let v = self
                .naval
                .get_mut(&id)
                .ok_or(RuleError::UnknownUnit(id.0))?;
            v.home = home;
            let u = &mut v.unit;
            let class = data.units.get(&u.class)?;
            u.supply = home.map_or(0, |h| supply.get(h));
            let morale = super::nm::scale_morale(u.morale_pct, morale_factor);
            u.base_readiness_pct = readiness_pct(
                &data.rules.readiness,
                u.supply,
                morale,
                u.exp_stars(),
                difficulty,
            );
            u.readiness_basis = ReadinessBasis {
                supply: u.supply,
                morale_pct: morale,
                exp_stars: u.exp_stars(),
                hq_pct: 0,
                difficulty_pct: difficulty,
            };
            u.attacks_made = 0;
            u.attacks_received = 0;
            u.attacked_by.clear();
            u.can_move = true;
            u.moved = false;
            u.acted = false;
            u.fought = false;
            if v.embarked_turn.is_some() {
                u.strikes_left = 0;
                u.ap_halves = ap_to_halves(f64::from(data.rules.naval.transport_ap))?;
            } else {
                u.strikes_left = class.strikes;
                u.ap_halves = ap_to_halves(class.ap.unwrap_or(0.0))?;
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DistantBlockade {
    mpp: u32,
    phases_left: u32,
}

impl GameState {
    pub fn port_blockaded(&self, hex: Hex) -> bool {
        self.blockaded_ports
            .get(&hex)
            .is_some_and(|&owner| self.controller(hex) == Some(owner))
    }

    /// R-NAV-02: record blockade at phase end; effects persist to the next check.
    pub(super) fn update_port_blockades(&mut self) {
        self.blockaded_ports = self
            .map
            .ports()
            .filter_map(|(hex, _)| {
                let side = self.controller(hex)?;
                (self.own_port(side, hex)
                    && self.naval_units().any(|unit| {
                        unit.side != side
                            && unit.hex.is_adjacent(hex)
                            && is_sea(&self.map, unit.hex)
                            && !self.at_peace(
                                (unit.side, unit.nation.as_deref()),
                                (side, self.nation_hexes.get(&hex).map(String::as_str)),
                            )
                            && self
                                .class(unit)
                                .is_ok_and(|class| class.has_tag(UnitTag::Blockade))
                    }))
                .then_some((hex, side))
            })
            .collect();
    }

    pub(super) fn set_distant_blockade(&mut self, side: SideId, id: &str, mpp: u32, phases: u32) {
        let key = (side, id.to_owned());
        if phases == 0 || mpp == 0 {
            self.distant_blockades.remove(&key);
        } else {
            self.distant_blockades.insert(
                key,
                DistantBlockade {
                    mpp,
                    phases_left: phases,
                },
            );
        }
    }

    fn deduct_blockade(&mut self, side: SideId, mpp: u32) -> Result<u32, RuleError> {
        let state = self.side_state_mut(side)?;
        let lost = state.mpp.min(mpp);
        state.mpp -= lost;
        Ok(lost)
    }

    pub(super) fn charge_distant_blockades(
        &mut self,
        side: SideId,
        events: &mut Vec<Event>,
    ) -> Result<(), RuleError> {
        let blockades: Vec<_> = self
            .distant_blockades
            .iter()
            .filter(|((owner, _), _)| *owner == side)
            .map(|((_, id), &blockade)| (id.clone(), blockade))
            .collect();
        for (id, mut blockade) in blockades {
            let mpp_lost = self.deduct_blockade(side, blockade.mpp)?;
            blockade.phases_left -= 1;
            let phases_left = blockade.phases_left;
            self.set_distant_blockade(side, &id, blockade.mpp, phases_left);
            events.push(Event::DistantBlockadeCharged {
                id,
                side,
                mpp_lost,
                phases_left,
            });
        }
        Ok(())
    }
}
