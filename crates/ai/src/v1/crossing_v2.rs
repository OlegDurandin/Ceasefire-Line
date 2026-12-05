//! R-MOVE-02, R-ENG-01, R-AI-01 «переправа v2» (designer decisions
//! 2026-12-05): one task for the engineers, weights `v2.crossing_*` and
//! `v2.sapper_*` (off in v1).
//!
//! The engineer's priority: a bridge if the crossing is needed → «сапёр»
//! (fortify a bridgehead or an objective under threat) → the rear.
//!
//! **Where to bridge — by value, no historical edge.** For a canal edge
//! near → far, the flow of own ground units on the near bank within
//! `crossing_flow_radius` of the near hex: each unit's power / (1 + its way
//! through the edge to the nearest objective not held beyond the canal).
//! A unit another own crossing (built, being built or planned this phase)
//! serves — its way through it at most `crossing_detour` longer — counts
//! only with that crossing's loss chance: a backup bridge is worth the forces
//! it keeps moving if the first one falls. The flow × the chance the new
//! bridge survives (enemy artillery with the bank in range, enemy strike
//! aircraft, less under an own umbrella) × `crossing_zoc_factor` in enemy
//! ZOC, discounted for the builder's way to the bank (+1 when the far bank
//! still needs boats: «у своего плацдарма» is cheapest).
//!
//! **Roller bridge** (R-MOVE-02): by the same value, over the edges its road
//! reaches and whose far bank the side controls; it is driven along the road
//! and deployed at once on reaching the near hex, stopping on the way only
//! where no enemy ground unit can attack it (an attack destroys it).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use ceasefire_core::data::UnitTag;
use ceasefire_core::game::{Command, GameState, Unit, UnitId};
use ceasefire_core::hex::Hex;
use ceasefire_core::scale::range_in_hexes;
use ceasefire_core::side::SideId;

use super::crossing::{bank, edge, has_tag, passable, Site};
use super::{accepted, is_air, power, AiV1, Board};

/// The land on one side of the canals: reachable from `from` without
/// crossing any canal side, bridged or not.
pub(super) fn canal_side(s: &GameState, from: Hex) -> BTreeSet<Hex> {
    let mut seen = BTreeSet::from([from]);
    let mut queue = VecDeque::from([from]);
    while let Some(h) = queue.pop_front() {
        for n in h.neighbors() {
            if seen.contains(&n) || !passable(s, n) || s.map().has_canal(h, n) {
                continue;
            }
            seen.insert(n);
            queue.push_back(n);
        }
    }
    seen
}

/// The side's home bank: the canal side with the most supply source value
/// it controls (ties: the lowest hex).
pub(super) fn home_bank(s: &GameState, side: SideId) -> BTreeSet<Hex> {
    let mut banks: Vec<(BTreeSet<Hex>, u32)> = Vec::new();
    for h in s.source_hexes() {
        if s.controller(h) != Some(side) || !passable(s, h) {
            continue;
        }
        let v = s.source(h).map_or(0, |x| u32::from(x.base));
        if let Some(e) = banks.iter_mut().find(|(b, _)| b.contains(&h)) {
            e.1 += v;
        } else {
            banks.push((canal_side(s, h), v));
        }
    }
    banks
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.first().cmp(&a.0.first())))
        .map(|(b, _)| b)
        .unwrap_or_default()
}

/// Road distances (hexes) from `from` over road sides, not through an enemy
/// unit and over a canal only by a built bridge (the roller's way).
fn road_distances(s: &GameState, from: Hex, side: SideId) -> BTreeMap<Hex, u32> {
    let map = s.map();
    let mut dist = BTreeMap::from([(from, 0u32)]);
    let mut queue = VecDeque::from([from]);
    while let Some(h) = queue.pop_front() {
        let d = dist[&h];
        for n in h.neighbors() {
            if dist.contains_key(&n)
                || !map.has_road(h, n)
                || !passable(s, n)
                || (map.has_canal(h, n) && !map.has_bridge(h, n))
                || s.unit_at(n).is_some_and(|u| u.side != side)
            {
                continue;
            }
            dist.insert(n, d + 1);
            queue.push_back(n);
        }
    }
    dist
}

/// A crossing serving the side: built, being built or planned this phase.
struct Crossing {
    a: Hex,
    b: Hex,
    lost: f64,
}

/// What the phase's assignment gives: engineers' sites (needed only) and
/// the roller bridges' sites.
#[derive(Debug, Default)]
pub(super) struct Assignment {
    pub(super) engineers: Vec<Site>,
    pub(super) rollers: Vec<Site>,
}

impl AiV1 {
    /// «Переправа v2» is on for the side.
    pub(super) fn crossing_v2(&self) -> bool {
        self.params.v2.crossing_flow_radius > 0
    }

    /// The side has a roller bridge (driven by «переправа v2»).
    pub(super) fn has_roller(b: &Board) -> bool {
        b.own.iter().any(|u| has_tag(b.s, u, UnitTag::RollerBridge))
    }

    /// R-MOVE-02 + R-AIR-02: the chance the bridge over `x`–`y` is lost by
    /// the enemy's next phase — artillery with either bank in range (a
    /// bombardment destroys it with `bridge.bombard_destroy_chance`), strike
    /// aircraft (`crossing_air_threat` of a sortie each, ×
    /// `crossing_umbrella_air` under an own umbrella).
    fn bridge_loss(&self, b: &Board, umbrella: &BTreeSet<Hex>, x: Hex, y: Hex) -> f64 {
        let s = b.s;
        let w = &self.params.v2;
        let rules = &s.data().rules.bridge;
        let mut keep = 1.0;
        for g in &b.enemy {
            let Ok(c) = s.data().units.get(&g.class) else {
                continue;
            };
            let Some(km) = c.range_km.filter(|_| c.has_tag(UnitTag::Bombard)) else {
                continue;
            };
            if g.hex.distance(x).min(g.hex.distance(y)) <= range_in_hexes(km, s.hex_km()) {
                keep *= 1.0 - rules.bombard_destroy_chance;
            }
        }
        let cover = if umbrella.contains(&x) || umbrella.contains(&y) {
            w.crossing_umbrella_air
        } else {
            1.0
        };
        for a in s.air_units().filter(|a| a.side != b.side && a.strength > 0) {
            if s.data()
                .units
                .get(&a.class)
                .is_ok_and(|c| c.has_tag(UnitTag::StrikeInfrastructure))
            {
                keep *= 1.0 - rules.air_strike_destroy_chance * w.crossing_air_threat * cover;
            }
        }
        1.0 - keep
    }

    /// The phase's crossing assignment (R-AI-02: recomputed per command,
    /// cheap — canal sides, a road search per roller).
    pub(super) fn assign_v2(&self, b: &Board) -> Assignment {
        let s = b.s;
        let w = &self.params.v2;
        let mut out = Assignment::default();
        let umbrella = s.umbrella_hexes(b.side);
        let zoc = Self::enemy_zoc(b);
        let mut sides: Vec<BTreeSet<Hex>> = Vec::new();
        let mut side_of = |h: Hex| -> usize {
            if let Some(i) = sides.iter().position(|x| x.contains(&h)) {
                return i;
            }
            sides.push(canal_side(s, h));
            sides.len() - 1
        };
        // Taken edges: bridged, being built.
        let mut taken: BTreeSet<(Hex, Hex)> =
            s.pending_bridges().iter().map(|p| edge(p.a, p.b)).collect();
        let mut crossings: Vec<Crossing> = Vec::new();
        for (e, _) in s.map().bridges() {
            let (x, y) = e.hexes();
            if !s.map().has_bridge(x, y) || !s.map().has_canal(x, y) {
                continue;
            }
            taken.insert(edge(x, y));
            let enemy_on = |h: Hex| s.unit_at(h).is_some_and(|u| u.side != b.side);
            if !enemy_on(x) && !enemy_on(y) {
                crossings.push(Crossing {
                    a: x,
                    b: y,
                    lost: self.bridge_loss(b, &umbrella, x, y),
                });
            }
        }
        for p in s.pending_bridges().iter().filter(|p| p.side == b.side) {
            crossings.push(Crossing {
                a: p.a,
                b: p.b,
                lost: self.bridge_loss(b, &umbrella, p.a, p.b),
            });
        }
        let building: BTreeSet<UnitId> = s.pending_bridges().iter().map(|p| p.engineer).collect();
        // Objectives not held, per canal side.
        let open: Vec<Hex> = s
            .objectives()
            .iter()
            .map(|o| o.hex)
            .filter(|h| s.controller(*h) != Some(b.side))
            .collect();
        let open_sides: Vec<(Hex, usize)> = open.iter().map(|h| (*h, side_of(*h))).collect();
        let goal_dist = |h: Hex, far: usize| -> Option<u32> {
            open_sides
                .iter()
                .filter(|(_, i)| *i == far)
                .map(|(o, _)| h.distance(*o))
                .min()
        };
        let flowing: Vec<&Unit> = b
            .own
            .iter()
            .copied()
            .filter(|u| {
                !is_air(s, u)
                    && !has_tag(s, u, UnitTag::BuildBridge)
                    && !has_tag(s, u, UnitTag::RollerBridge)
                    && power(s, u) > 0.0
            })
            .collect();
        let unit_side: Vec<usize> = flowing.iter().map(|u| side_of(u.hex)).collect();
        let canals: Vec<(Hex, Hex)> = s
            .map()
            .canals()
            .flat_map(|c| {
                let (p, q) = c.hexes();
                [(p, q), (q, p)]
            })
            .collect();
        let edge_sides: Vec<(usize, usize)> = canals
            .iter()
            .map(|(x, y)| (side_of(*x), side_of(*y)))
            .collect();
        let mut builders: Vec<(&Unit, bool)> = b
            .own
            .iter()
            .copied()
            .filter(|u| has_tag(s, u, UnitTag::BuildBridge) && !building.contains(&u.id))
            .map(|u| (u, false))
            .collect();
        builders.extend(
            b.own
                .iter()
                .copied()
                .filter(|u| has_tag(s, u, UnitTag::RollerBridge))
                .map(|u| (u, true)),
        );
        for (e, roller) in builders {
            let reach = if roller {
                road_distances(s, e.hex, b.side)
            } else {
                bank(s, e.hex).into_iter().map(|h| (h, 0)).collect()
            };
            let mut best: Option<(f64, f64, Hex, Hex)> = None;
            for (&(x, y), &(near, far)) in canals.iter().zip(&edge_sides) {
                if near == far
                    || !reach.contains_key(&x)
                    || !passable(s, y)
                    || taken.contains(&edge(x, y))
                    || s.unit_at(x).is_some_and(|u| u.id != e.id)
                    || s.unit_at(y).is_some_and(|u| u.side != b.side)
                    || (roller && s.controller(y) != Some(b.side))
                {
                    continue;
                }
                let Some(gd) = goal_dist(y, far) else {
                    continue;
                };
                let (mut full, mut marg) = (0.0, 0.0);
                for (u, us) in flowing.iter().zip(&unit_side) {
                    let d = u.hex.distance(x);
                    if *us != near || d > w.crossing_flow_radius {
                        continue;
                    }
                    let way = d + 1 + gd;
                    let weight = power(s, u) / f64::from(1 + way);
                    let mut cover = 1.0;
                    for c in &crossings {
                        let (cn, cf) = if sides[near].contains(&c.a) && sides[far].contains(&c.b) {
                            (c.a, c.b)
                        } else if sides[near].contains(&c.b) && sides[far].contains(&c.a) {
                            (c.b, c.a)
                        } else {
                            continue;
                        };
                        let Some(cg) = goal_dist(cf, far) else {
                            continue;
                        };
                        if u.hex.distance(cn) + 1 + cg <= way + w.crossing_detour {
                            cover *= c.lost;
                        }
                    }
                    full += weight;
                    marg += weight * cover;
                }
                if full <= 0.0 {
                    continue;
                }
                let way = if roller {
                    reach[&x]
                } else {
                    let boats = u32::from(!s.unit_at(y).is_some_and(|u| u.side == b.side));
                    e.hex.distance(x) + boats
                };
                let mut factor = (1.0 - self.bridge_loss(b, &umbrella, x, y))
                    / (1.0 + w.crossing_delay_weight * f64::from(way));
                if zoc.contains(&x) || zoc.contains(&y) {
                    factor *= w.crossing_zoc_factor;
                }
                let (value, whole) = (marg * factor, full * factor);
                let needed = if roller {
                    value > 0.0
                } else {
                    whole > 0.0 && value >= w.crossing_backup_share * whole
                };
                if !needed {
                    continue;
                }
                let better = best
                    .is_none_or(|(v, _, bx, by)| value > v || (value == v && (x, y) < (bx, by)));
                if better {
                    best = Some((value, whole, x, y));
                }
            }
            if let Some((_, _, x, y)) = best {
                taken.insert(edge(x, y));
                crossings.push(Crossing {
                    a: x,
                    b: y,
                    lost: self.bridge_loss(b, &umbrella, x, y),
                });
                let site = Site {
                    engineer: e.id,
                    near: x,
                    far: y,
                };
                if roller {
                    out.rollers.push(site);
                } else {
                    out.engineers.push(site);
                }
            }
        }
        out
    }

    /// R-MOVE-02: the roller bridge — deploy on its near hex, else drive
    /// along the road towards it, stopping only where no enemy ground unit
    /// can attack it (the near hex itself is fine: it deploys at once).
    pub(super) fn roller_move(&self, b: &Board, sites: &[Site]) -> Option<Command> {
        let s = b.s;
        for site in sites {
            let r = s.unit(site.engineer)?;
            if r.hex == site.near {
                let c = Command::BuildBridge {
                    unit: r.id,
                    toward: site.far,
                };
                if accepted(s, &c) {
                    return Some(c);
                }
                continue;
            }
            if !r.can_move || r.ap_halves == 0 {
                continue;
            }
            let to_near = road_distances(s, site.near, b.side);
            let exposed = |h: Hex| {
                b.enemy.iter().any(|e| {
                    !is_air(s, e)
                        && e.hex.is_adjacent(h)
                        && s.data()
                            .units
                            .get(&e.class)
                            .is_ok_and(|c| c.attack.soft.max(c.attack.hard) > 0.0)
                })
            };
            let Ok(reach) = s.reachable(r.id) else {
                continue;
            };
            let here = to_near.get(&r.hex).copied().unwrap_or(u32::MAX);
            let Some((d, _, h)) = reach
                .iter()
                .filter(|(h, _)| **h == site.near || !exposed(**h))
                .filter_map(|(h, cost)| to_near.get(h).map(|d| (*d, *cost, *h)))
                .min()
            else {
                continue;
            };
            if d >= here {
                continue;
            }
            if let Ok(Some(path)) = s.path_to(r.id, h) {
                return Some(Command::Move { unit: r.id, path });
            }
        }
        None
    }

    /// «Плацдарм»: own bridgehead hexes — ends of built bridges off the
    /// side's home bank, held by the side, no enemy unit on the bridge.
    pub(super) fn bridgeheads(&self, b: &Board) -> BTreeSet<Hex> {
        let s = b.s;
        if self.params.v2.sapper_bridgehead_vp <= 0.0 {
            return BTreeSet::new();
        }
        let home = home_bank(s, b.side);
        let mut out = BTreeSet::new();
        for (e, _) in s.map().bridges() {
            let (x, y) = e.hexes();
            if !s.map().has_bridge(x, y) || !s.map().has_canal(x, y) {
                continue;
            }
            for h in [x, y] {
                if !home.contains(&h)
                    && s.controller(h) == Some(b.side)
                    && !s.unit_at(h).is_some_and(|u| u.side != b.side)
                {
                    out.insert(h);
                }
            }
        }
        out
    }
}
