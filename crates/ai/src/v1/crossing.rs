//! R-AI-01, R-MOVE-02 (stage 5): canal crossing.
//!
//! The attacker crosses as GDD R-MOVE-02 assembles a 1973 crossing: the
//! engineer goes to the near bank, infantry takes the far bank by boat, the
//! engineer bridges the canal the same phase, and the armour crosses the
//! next phase by the bridge (the ordinary v1 moves: the bridge joins the far
//! bank to the near one). The defender strikes the enemy's bridges with
//! aircraft and artillery, fires at the engineer of a bridge being built and
//! attacks the bridgehead from its own bank.
//!
//! The module plays only while a side has an engineer or a bridge is being
//! built; on every other board v1 is unchanged command for command.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ceasefire_core::data::UnitTag;
use ceasefire_core::game::{Command, GameState, Unit, UnitId};
use ceasefire_core::hex::Hex;

use super::{accepted, step_value, AiV1, Board};

pub(super) fn has_tag(s: &GameState, u: &Unit, tag: UnitTag) -> bool {
    s.data().units.get(&u.class).is_ok_and(|c| c.has_tag(tag))
}

/// An edge as an ordered pair (one key for both directions).
pub(super) fn edge(a: Hex, b: Hex) -> (Hex, Hex) {
    (a.min(b), a.max(b))
}

/// Ground units may stand in the hex (terrain and closed borders).
pub(super) fn passable(s: &GameState, h: Hex) -> bool {
    let Some(cell) = s.map().cell(h) else {
        return false;
    };
    if s.map().is_closed(h) {
        return false;
    }
    s.data()
        .terrain
        .get(&cell.terrain)
        .is_ok_and(|t| !t.def.impassable && !(t.def.requires_pass && !cell.pass))
}

/// The crossing logic is on: some unit can bridge, or a bridge is being built.
pub(super) fn active(s: &GameState) -> bool {
    !s.pending_bridges().is_empty() || s.units().any(|u| has_tag(s, u, UnitTag::BuildBridge))
}

/// The land reachable from `from` without crossing a canal side that has no
/// built bridge (units ignored): one bank of the canal.
pub(super) fn bank(s: &GameState, from: Hex) -> BTreeSet<Hex> {
    let map = s.map();
    let mut seen = BTreeSet::from([from]);
    let mut queue = VecDeque::from([from]);
    while let Some(h) = queue.pop_front() {
        for n in h.neighbors() {
            if seen.contains(&n) || !passable(s, n) {
                continue;
            }
            if map.has_canal(h, n) && !map.has_bridge(h, n) {
                continue;
            }
            seen.insert(n);
            queue.push_back(n);
        }
    }
    seen
}

/// One crossing site: the engineer, its near bank hex and the far bank hex.
#[derive(Debug, Clone, Copy)]
pub(super) struct Site {
    pub(super) engineer: UnitId,
    pub(super) near: Hex,
    pub(super) far: Hex,
}

impl AiV1 {
    /// The crossing command for the active side, if any: the defender's
    /// strikes first, then the attacker's crossing steps.
    pub(super) fn crossing(&self, b: &Board) -> Option<Command> {
        if !self.crossing_on(b) {
            return None;
        }
        self.cross_defend(b).or_else(|| self.cross_attack(b))
    }

    /// Units the ordinary moves leave in place: engineers (they move only for
    /// a crossing) and infantry standing ready for the boats.
    pub(super) fn crossing_hold(&self, b: &Board) -> BTreeSet<UnitId> {
        if !self.crossing_on(b) {
            return BTreeSet::new();
        }
        // «Переправа v2»: the roller bridge moves only for its bridge.
        let v2 = self.crossing_v2();
        let mut hold: BTreeSet<UnitId> = b
            .own
            .iter()
            .filter(|u| {
                has_tag(b.s, u, UnitTag::BuildBridge)
                    || (v2 && has_tag(b.s, u, UnitTag::RollerBridge))
            })
            .map(|u| u.id)
            .collect();
        for site in self.sites(b) {
            if let Some(inf) = boat_infantry(b, &site) {
                if inf.hex.distance(site.far) == 1 {
                    hold.insert(inf.id);
                }
            }
        }
        hold
    }

    /// R-ENG-01 (v2 «Укрепить»): the engineers with a crossing site to
    /// bridge — their phase belongs to the crossing.
    pub(super) fn crossing_builders(&self, b: &Board) -> BTreeSet<UnitId> {
        if !self.crossing_on(b) {
            return BTreeSet::new();
        }
        self.sites(b).iter().map(|x| x.engineer).collect()
    }

    /// R-AI-01, R-MOVE-02: the phase's crossing sites — (builder, near hex,
    /// far hex) of the engineers, then of the roller bridges («переправа
    /// v2»); for checks of the AI's choices.
    pub fn crossing_sites(&mut self, s: &GameState) -> Vec<(UnitId, Hex, Hex)> {
        let view = crate::fog::PlanningView::new(s, &self.params_for(s.active_side()).fog, None);
        self.plan_for_board(&view.state);
        let b = self.board(&view.state);
        if !self.crossing_on(&b) {
            return Vec::new();
        }
        let (engineers, rollers) = if self.crossing_v2() {
            let a = self.assign_v2(&b);
            (a.engineers, a.rollers)
        } else {
            (self.sites(&b), Vec::new())
        };
        engineers
            .iter()
            .chain(&rollers)
            .map(|x| (x.engineer, x.near, x.far))
            .collect()
    }

    /// The crossing logic plays: engineers or a bridge being built (v1), or
    /// a roller bridge under «переправа v2».
    fn crossing_on(&self, b: &Board) -> bool {
        active(b.s) || (self.crossing_v2() && Self::has_roller(b))
    }

    /// Per engineer free to work: the canal side to bridge towards the
    /// nearest objective not held beyond the canal (v1), or the edge of most
    /// value when the crossing is needed («переправа v2»).
    fn sites(&self, b: &Board) -> Vec<Site> {
        if self.crossing_v2() {
            return self.assign_v2(b).engineers;
        }
        let s = b.s;
        let mut taken: BTreeSet<(Hex, Hex)> =
            s.pending_bridges().iter().map(|p| edge(p.a, p.b)).collect();
        let builders: BTreeSet<UnitId> = s.pending_bridges().iter().map(|p| p.engineer).collect();
        let mut out = Vec::new();
        for e in b
            .own
            .iter()
            .filter(|u| has_tag(s, u, UnitTag::BuildBridge) && !builders.contains(&u.id))
        {
            let near = bank(s, e.hex);
            let Some(goal) = b
                .objectives
                .keys()
                .filter(|h| s.controller(**h) != Some(b.side) && !near.contains(h))
                .min_by_key(|h| (e.hex.distance(**h), **h))
                .copied()
            else {
                continue;
            };
            let mut best: Option<(u32, Hex, Hex)> = None;
            for c in s.map().canals() {
                let (p, q) = c.hexes();
                for (x, y) in [(p, q), (q, p)] {
                    if !near.contains(&x)
                        || near.contains(&y)
                        || !passable(s, y)
                        || taken.contains(&edge(x, y))
                        || s.map().has_bridge(x, y)
                    {
                        continue;
                    }
                    // The engineer's bank hex is free (or its own); the far
                    // bank is not held by an enemy unit.
                    if s.unit_at(x).is_some_and(|u| u.id != e.id)
                        || s.unit_at(y).is_some_and(|u| u.side != b.side)
                    {
                        continue;
                    }
                    let key = (e.hex.distance(x) + y.distance(goal), x, y);
                    if best.is_none_or(|bk| key < bk) {
                        best = Some(key);
                    }
                }
            }
            if let Some((_, x, y)) = best {
                taken.insert(edge(x, y));
                out.push(Site {
                    engineer: e.id,
                    near: x,
                    far: y,
                });
            }
        }
        out
    }

    /// R-MOVE-02 in the order of GDD: boats, the bridge, then the armour;
    /// under «переправа v2» the roller bridge after the engineers.
    fn cross_attack(&self, b: &Board) -> Option<Command> {
        if self.crossing_v2() {
            let a = self.assign_v2(b);
            return self
                .cross_sites(b, &a.engineers)
                .or_else(|| self.roller_move(b, &a.rollers));
        }
        self.cross_sites(b, &self.sites(b))
    }

    fn cross_sites(&self, b: &Board, sites: &[Site]) -> Option<Command> {
        let s = b.s;
        for site in sites.iter().copied() {
            let e = s.unit(site.engineer)?;
            let far = s.unit_at(site.far);
            if e.hex == site.near && !e.acted {
                if far.is_some_and(|u| u.side == b.side) {
                    let c = Command::BuildBridge {
                        unit: e.id,
                        toward: site.far,
                    };
                    if accepted(s, &c) {
                        return Some(c);
                    }
                } else if far.is_none() {
                    // Infantry takes the far bank by boat, the engineer starts
                    // the bridge right after.
                    let mut boats: Vec<&&Unit> = b
                        .own
                        .iter()
                        .filter(|u| has_tag(s, u, UnitTag::BoatCrossing) && u.can_move)
                        .collect();
                    boats.sort_by_key(|u| (std::cmp::Reverse(u.strength), u.id));
                    for u in boats {
                        if let Ok(Some(path)) = s.path_to(u.id, site.far) {
                            return Some(Command::Move { unit: u.id, path });
                        }
                    }
                }
            } else if e.hex != site.near && !e.acted && e.can_move {
                if let Some(c) = toward(s, e, site.near, None) {
                    return Some(c);
                }
            }
            if let Some(inf) = boat_infantry(b, &site) {
                if inf.hex.distance(site.far) > 1 && !inf.moved {
                    if let Some(c) = toward(s, inf, site.far, Some(site.near)) {
                        return Some(c);
                    }
                }
            }
        }
        None
    }

    /// The defender: the enemy's bridges, the engineer of a bridge being
    /// built, then the bridgehead.
    fn cross_defend(&self, b: &Board) -> Option<Command> {
        let s = b.s;
        let enemy_side = |h: Hex| s.controller(h).is_some_and(|c| c != b.side);
        // Bridges with both banks the enemy's serve only the enemy.
        let mut bridges: Vec<(Hex, Hex)> = s
            .map()
            .bridges()
            .filter(|(e, _)| {
                let (x, y) = e.hexes();
                s.map().has_bridge(x, y) && enemy_side(x) && enemy_side(y)
            })
            .map(|(e, _)| e.hexes())
            .collect();
        bridges.sort();
        let mut planes: Vec<UnitId> = s
            .air_units()
            .filter(|a| {
                a.side == b.side && a.sorties == 0 && !a.rebased && !b.refused_units.contains(&a.id)
            })
            .map(|a| a.id)
            .collect();
        planes.sort();
        let gunners: Vec<&Unit> = b
            .own
            .iter()
            .copied()
            .filter(|u| has_tag(s, u, UnitTag::Bombard) && u.strikes_left > 0)
            .collect();
        for &(x, y) in &bridges {
            for &p in &planes {
                let c = Command::AirStrikeBridge {
                    unit: p,
                    a: x,
                    b: y,
                };
                // R-AIR-03: not into an umbrella that costs more than the cap.
                let max = self.params.air.max_priority_sam_losses;
                if accepted(s, &c)
                    && s.forecast_bridge_strike(p, x, y)
                        .is_ok_and(|f| f.umbrella.losses.expected <= max)
                {
                    return Some(c);
                }
            }
            for g in &gunners {
                let c = Command::BombardBridge {
                    unit: g.id,
                    a: x,
                    b: y,
                };
                if accepted(s, &c) {
                    return Some(c);
                }
            }
        }
        // The engineers of the enemy's bridges being built: no engineer, no bridge.
        let mut builders: Vec<UnitId> = s
            .pending_bridges()
            .iter()
            .filter(|p| p.side != b.side)
            .map(|p| p.engineer)
            .collect();
        builders.sort();
        builders.dedup();
        let targets: Vec<&Unit> = builders.iter().filter_map(|id| s.unit(*id)).collect();
        if let Some(c) = self.fire_at(b, &targets, &planes, &gunners, true) {
            return Some(c);
        }
        // The bridgehead: enemy units on a canal bank whose other side the
        // enemy holds, attacked from our bank.
        let head: Vec<&Unit> = b
            .enemy
            .iter()
            .copied()
            .filter(|e| {
                e.hex
                    .neighbors()
                    .iter()
                    .any(|n| s.map().has_canal(e.hex, *n) && enemy_side(*n))
            })
            .collect();
        self.fire_at(b, &head, &[], &gunners, false)
    }

    /// Bombardment, air strike (only for `air`) and the best attack with a
    /// gain in MPP (forecast) on `targets`; ground attacks from a hex not
    /// across a canal from the target.
    fn fire_at(
        &self,
        b: &Board,
        targets: &[&Unit],
        planes: &[UnitId],
        gunners: &[&Unit],
        air: bool,
    ) -> Option<Command> {
        let s = b.s;
        let ratio = self.exchange_ratio(s, b.side);
        for t in targets {
            for g in gunners {
                if s.forecast_bombard(g.id, t.id).is_ok() {
                    return Some(Command::Bombard {
                        unit: g.id,
                        target: t.id,
                    });
                }
            }
            if air {
                let max = self.params.air.max_priority_sam_losses;
                for &p in planes {
                    if s.forecast_air_strike(p, t.id)
                        .is_ok_and(|f| f.umbrella.losses.expected <= max)
                    {
                        return Some(Command::AirStrike {
                            unit: p,
                            target: t.id,
                        });
                    }
                }
            }
        }
        let mut best: BTreeMap<(i64, UnitId, UnitId), Command> = BTreeMap::new();
        for t in targets {
            let def_step = step_value(s, t) * ratio(t.side);
            for u in b.own.iter().filter(|u| {
                u.strikes_left > 0 && u.hex.is_adjacent(t.hex) && !s.map().has_canal(u.hex, t.hex)
            }) {
                let Ok(f) = s.forecast_attack(u.id, t.id) else {
                    continue;
                };
                let gain = f.defender_losses.expected * def_step
                    - f.attacker_losses.expected * step_value(s, u);
                if gain < 0.0 {
                    continue;
                }
                // Highest gain first (a fixed-point key keeps the order total).
                let key = (-(gain * 1000.0).round() as i64, u.id, t.id);
                best.insert(
                    key,
                    Command::Attack {
                        unit: u.id,
                        target: t.id,
                    },
                );
            }
        }
        best.into_values().next()
    }
}

/// The infantry that takes the site's far bank: the nearest own boat
/// infantry on the near bank, not the engineer's hex.
fn boat_infantry<'a>(b: &Board<'a>, site: &Site) -> Option<&'a Unit> {
    let s = b.s;
    let near = bank(s, site.near);
    b.own
        .iter()
        .copied()
        .filter(|u| {
            has_tag(s, u, UnitTag::BoatCrossing) && near.contains(&u.hex) && u.hex != site.near
        })
        .min_by_key(|u| (u.hex.distance(site.far), u.id))
}

/// A move of `u` to the hex it reaches closest to `to` (not `avoid`), if
/// that is closer than where it stands.
pub(super) fn toward(s: &GameState, u: &Unit, to: Hex, avoid: Option<Hex>) -> Option<Command> {
    let reach = s.reachable(u.id).ok()?;
    let near = bank(s, u.hex);
    let (_, _, h) = reach
        .iter()
        .filter(|(h, _)| near.contains(h) && Some(**h) != avoid)
        .map(|(h, cost)| (h.distance(to), *cost, *h))
        .min()?;
    if h.distance(to) >= u.hex.distance(to) {
        return None;
    }
    let path = s.path_to(u.id, h).ok().flatten()?;
    Some(Command::Move { unit: u.id, path })
}
