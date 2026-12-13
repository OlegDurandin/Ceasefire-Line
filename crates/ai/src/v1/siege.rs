//! R-AI-01 operation «осада» (stage 4b step 8.0c, designer decision
//! 2026-11-30): a fortress objective — the side's next objective of a sector
//! (or of the side), on stronghold terrain, with an enemy ground combat unit
//! on it (not an HQ) —
//! is not stormed head-on. The side:
//!
//! 1. puts `siege_min_enemies` units of at least `siege_enemy_min_strength`
//!    next to it (R-SUP-01 variant `source_isolation`: a besieged source
//!    loses value every phase);
//! 2. holds ring hexes that cut the fortress off from the holder's main
//!    sources — cutting the link path (`main_source_path_if`) at the hex
//!    nearest the fortress we can enter, until no path is left (a ring
//!    that does not close within `max_ring` hexes is dropped);
//! 3. assaults once the garrison's supply is 0 or its entrenchment is at
//!    most `siege.assault_entrenchment` (bombardments and attacks strip it,
//!    П1): such attacks get `siege.assault_bonus` (see `strike_options`).

use std::collections::{BTreeMap, BTreeSet};

use ceasefire_core::game::{GameState, Unit, UnitId};
use ceasefire_core::hex::Hex;
use ceasefire_core::side::SideId;

use super::{is_air, takeable, AiV1, Plan};

/// One siege of the phase: the fortress and whether its ring is closed
/// (hex supply of the holder there at most the isolated cap).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Siege {
    pub fortress: Hex,
    pub closed: bool,
}

impl AiV1 {
    /// Fortress objectives the side goes for now: per sector its next
    /// objective (without sectors, the side's), if it is a fortress.
    fn fortresses(&self, s: &GameState, us: SideId) -> Vec<Hex> {
        let mut targets: BTreeSet<Hex> = BTreeSet::new();
        if self.hints.sectors.is_empty() {
            targets.extend(self.next_objective(s, us, None));
        } else {
            for (_, hexes) in &self.hints.sectors {
                if let Some(h) = hexes.first() {
                    if let Some(t) = self.next_objective(s, us, Some(*h)) {
                        if self.sector_of.get(&t) == self.sector_of.get(h) {
                            targets.insert(t);
                        }
                    }
                }
            }
        }
        targets
            .into_iter()
            .filter(|t| takeable(s, us, *t))
            .filter(|t| {
                s.unit_at(*t).is_some_and(|u| {
                    u.side != us && u.hq_rating.is_none() && !is_air(s, u) && !s.unit_frozen(u)
                })
            })
            .filter(|t| {
                s.map()
                    .cell(*t)
                    .and_then(|c| s.data().terrain.get(&c.terrain).ok())
                    .is_some_and(|tt| tt.def.stronghold)
            })
            .collect()
    }

    /// R-AI-01 «осада»: ring and siege roles of the phase (`plan.siege`).
    pub(super) fn siege(&self, s: &GameState, plan: &mut Plan) {
        let w = &self.params.siege;
        if !w.enabled {
            return;
        }
        let us = s.active_side();
        let rules = &s.data().rules.supply;
        let busy: BTreeSet<UnitId> = plan
            .envelop
            .keys()
            .chain(plan.guard.keys())
            .chain(plan.withdraw.keys())
            .chain(plan.exit.keys())
            .chain(plan.hold.iter())
            .chain(plan.defence.iter())
            .chain(plan.rearguard.iter())
            .copied()
            .collect();
        let mut taken: BTreeSet<UnitId> = BTreeSet::new();
        for t in self.fortresses(s, us) {
            let Some(holder) = s.controller(t) else {
                continue;
            };
            let passable = |h: Hex| {
                h != t
                    && s.map()
                        .cell(h)
                        .and_then(|c| s.data().terrain.get(&c.terrain).ok())
                        .is_some_and(|tt| !tt.def.impassable)
                    && s.unit_at(h).is_none_or(|u| u.side == us)
                    && !s.border_closed(us, h)
                    && !s.is_frozen_hex(h)
            };
            let mut units: Vec<&Unit> = s
                .units()
                .filter(|u| u.side == us && u.hq_rating.is_none() && !is_air(s, u))
                .filter(|u| !s.unit_frozen(u) && !busy.contains(&u.id))
                .filter(|u| !taken.contains(&u.id) && u.hex.distance(t) <= w.reach)
                .collect();
            units.sort_by_key(|u| (u.hex.distance(t), u.id));
            if units.is_empty() {
                continue;
            }
            // 1. Siege: strong enough units next to the fortress.
            let strong = |u: &Unit| u.strength >= rules.siege_enemy_min_strength;
            let mut slots: Vec<Hex> = Vec::new();
            let mut have = 0usize;
            for u in units.iter().filter(|u| u.hex.distance(t) == 1 && strong(u)) {
                slots.push(u.hex);
                have += 1;
            }
            let mut free: Vec<Hex> = t
                .neighbors()
                .iter()
                .copied()
                .filter(|h| passable(*h) && s.unit_at(*h).is_none())
                .collect();
            free.sort_by_key(|h| {
                let d = units.iter().map(|u| u.hex.distance(*h)).min();
                (d, *h)
            });
            let need = usize::from(rules.siege_min_enemies).saturating_sub(have);
            slots.extend(free.into_iter().take(need));
            // 2. Ring: cut the path that links the fortress to the holder's
            // main sources (R-SUP-01 `source_isolation`) where it passes a hex
            // we can enter nearest the fortress, until no path is left.
            let link = |held: &[Hex]| -> Option<Vec<Hex>> {
                let trial: Vec<(Hex, SideId)> = held.iter().map(|h| (*h, us)).collect();
                s.main_source_path_if(holder, t, &trial).ok().flatten()
            };
            let mut held: Vec<Hex> = slots.clone();
            let mut ring: Vec<Hex> = Vec::new();
            let mut path = link(&held);
            while let Some(p) = &path {
                if ring.len() >= w.max_ring {
                    break;
                }
                let cut = p
                    .iter()
                    .rev()
                    .copied()
                    .filter(|h| h.distance(t) <= w.radius && passable(*h))
                    .find(|h| !held.contains(h));
                let Some(h) = cut else { break };
                ring.push(h);
                held.push(h);
                path = link(&held);
            }
            let closes = path.is_none();
            if !closes {
                // A ring that does not close is not worth the units.
                ring.clear();
            }
            // 3. Roles: the nearest free unit to each slot, then each ring hex.
            let mut roles: BTreeMap<UnitId, Hex> = BTreeMap::new();
            for h in slots.iter().chain(ring.iter()) {
                if let Some(u) = units
                    .iter()
                    .find(|u| u.hex == *h && !roles.contains_key(&u.id))
                {
                    roles.insert(u.id, *h);
                    continue;
                }
                let pick = units
                    .iter()
                    .filter(|u| !roles.contains_key(&u.id) && !slots.contains(&u.hex))
                    .filter(|u| !slots.contains(h) || strong(u))
                    .min_by_key(|u| (u.hex.distance(*h), u.id));
                if let Some(u) = pick {
                    roles.insert(u.id, *h);
                }
            }
            taken.extend(roles.keys().copied());
            plan.siege.extend(roles);
            plan.sieges.push(Siege {
                fortress: t,
                closed: link(&[]).is_none(),
            });
        }
    }

    /// R-AI-01 «осада»: the assault bonus for attacking `e` (in the
    /// attacker's MPP per step, × `own_step` by the caller): a besieged
    /// garrison at supply 0 or entrenchment ≤ `assault_entrenchment`.
    pub(super) fn assault_ready(&self, e: &Unit, siege_unit: bool) -> bool {
        let w = &self.params.siege;
        let ready = e.supply == 0 || e.entrenchment <= w.assault_entrenchment;
        // «Добивание котла» (v2): infantry, paratroopers and artillery (not the
        // exploitation brigades) assault an encircled unit like a
        // besieged fortress — hex supply 0, or cut by an operation.
        if self.params.v2.pocket_assault
            && siege_unit
            && ready
            && (e.supply == 0
                || self
                    .plan
                    .as_ref()
                    .is_some_and(|p| p.pockets.iter().any(|k| k.cut.contains(&e.id))))
        {
            return true;
        }
        w.enabled
            && ready
            && self
                .plan
                .as_ref()
                .is_some_and(|p| p.sieges.iter().any(|x| x.fortress == e.hex))
    }
}
