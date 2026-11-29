//! R-AI-01 «сектора», R-MOVE-05 (stage 4 step 7, designer decisions
//! 2026-11-26): the operational level counts threat and forces by the
//! scenario's sectors and moves a free reserve by road to the sector whose
//! threat exceeds its forces.
//!
//! - Threat of a sector: weight (strength × best ground attack, see `size`)
//!   of enemy ground units within `transfer.threat_radius` hexes of its
//!   hexes; forces: weight of own ground units in its hexes (HQs and
//!   aircraft do not count).
//! - A sector needs help when the threat to the hexes it holds there (not
//!   frozen by a ceasefire) > forces × `need_ratio`; a donor has
//!   forces > threat. The donor's reserve: an own ground unit there, out of
//!   contact, in no operation or chokepoint role, whose departure keeps the
//!   donor's forces ≥ its threat; the strongest such.
//! - Destination: a free hex of the needy sector the transfer route reaches,
//!   nearest the enemy there (of the `max_destinations` nearest, R-AI-02). At most `max_per_phase` transfers a phase, when
//!   the MPP cover it.
//!
//! Stage 4b («Шестидневная война», step 7): nations and borders.
//!
//! - Units of a nation in ceasefire (R-EVT-01) count for neither side: an
//!   enemy one is no threat, an own one is no force and no reserve — a
//!   front that closes frees the other side's forces there.
//! - An enemy unit behind a closed border (R-MOVE-06) to every own nation in
//!   the sector is a *latent* threat: it does not make the sector needy
//!   (nobody can fight across the border), but a donor keeps forces against
//!   it — the border will open. When it opens, the threat becomes active and
//!   the sector calls for reserves.
//! - A sector whose only enemies are behind a closed border is a «Оборона»
//!   front: its units hold their hexes (see `AiV1::defence`) and are no
//!   transfer reserves.
//! - Offensive need: an attacking side wants `attack_ratio` × the active
//!   enemy weight in a sector holding an objective it can take now.
//! - Stage 4b step 8.0b «подготовка удара»: an attacking side with an own
//!   decision that opens a closed border (not taken, not expired) wants
//!   `attack_ratio` × the enemy behind it in a sector with an objective
//!   behind that border — it masses reserves there before opening it.
//! - Stage 4b step 8.0b (`hold_objectives`): a sector holding an objective
//!   of a side's `sequence` that side can take now gives no reserves.

use std::collections::BTreeSet;

use ceasefire_core::game::{Command, GameState, Unit, UnitId};
use ceasefire_core::hex::Hex;
use ceasefire_core::side::SideId;

use super::{is_air, AiV1, Board};

/// One sector seen by a side this phase.
pub(super) struct SectorView {
    pub hexes: BTreeSet<Hex>,
    /// Weight of enemy ground units the side can fight near the sector.
    pub active: f64,
    /// Of those, the ones near hexes the side holds there and can lose (not
    /// frozen by a ceasefire): the threat a defender answers.
    pub exposed: f64,
    /// Power of enemy ground units near it behind a closed border.
    pub latent: f64,
    /// Of those, the ones behind a border an own decision still to be taken
    /// opens (R-EVT-02 `open_border`): the side may open it itself.
    pub openable: f64,
    /// Power of own ground units in it that may act (not in ceasefire).
    pub forces: f64,
}

/// A unit's weight in a sector: strength × its best ground attack. Not
/// readiness (stage 4b step 7): a side whose NM has fallen keeps its units
/// and its hexes — a front of worn units still has to be beaten.
fn size(s: &GameState, u: &Unit) -> f64 {
    let attack = s
        .data()
        .units
        .get(&u.class)
        .map(|c| c.attack.soft.max(c.attack.hard))
        .unwrap_or(1.0);
    f64::from(u.strength) * attack
}

/// A ground combat unit (no HQ, no aircraft or ships).
fn ground(s: &GameState, u: &Unit) -> bool {
    u.hq_rating.is_none() && !is_air(s, u)
}

/// R-EVT-02, R-AI-01 (stage 4b step 8.0b): nations whose closed border to
/// `us` an own decision not yet taken and not expired would open.
pub(super) fn openable_nations(s: &GameState, us: SideId) -> BTreeSet<String> {
    s.decisions()
        .into_iter()
        .filter(|d| d.decision.side == us && !d.taken)
        .filter(|d| d.blocked != Some(ceasefire_core::game::DecisionError::Expired))
        .flat_map(|d| d.decision.effects)
        .filter_map(|e| match e {
            ceasefire_core::game::Effect::OpenBorder { side, nation } if side == us => Some(nation),
            _ => None,
        })
        .filter(|n| {
            s.closed_borders()
                .iter()
                .any(|b| !b.open && b.side == us && &b.nation == n)
        })
        .collect()
}

/// R-AI-01 «сектора»: threat (active and latent) and forces per sector of
/// the scenario's hints, for side `us`.
pub(super) fn sector_views(
    s: &GameState,
    us: SideId,
    sectors: &[(String, Vec<Hex>)],
    radius: u32,
) -> Vec<SectorView> {
    let enemy: Vec<&Unit> = s
        .units()
        .filter(|u| u.side != us && ground(s, u) && !s.unit_frozen(u))
        .collect();
    let own: Vec<&Unit> = s
        .units()
        .filter(|u| u.side == us && ground(s, u) && !s.unit_frozen(u))
        .collect();
    let opens = openable_nations(s, us);
    sectors
        .iter()
        .map(|(_, hexes)| {
            let set: BTreeSet<Hex> = hexes.iter().copied().collect();
            let inside: Vec<&&Unit> = own.iter().filter(|u| set.contains(&u.hex)).collect();
            // Own nations of the sector: of its units, else of its own hexes.
            let mut nations: BTreeSet<Option<&str>> =
                inside.iter().map(|u| u.nation.as_deref()).collect();
            if nations.is_empty() {
                nations = set
                    .iter()
                    .filter(|h| s.controller(**h) == Some(us))
                    .map(|h| s.nation_of_hex(*h))
                    .collect();
            }
            let fenced = |e: &Unit| {
                !nations.is_empty()
                    && nations
                        .iter()
                        .all(|n| s.border_between((us, *n), (e.side, e.nation.as_deref())))
            };
            let held: Vec<Hex> = set
                .iter()
                .copied()
                .filter(|h| s.controller(*h) == Some(us) && !s.is_frozen_hex(*h))
                .collect();
            let (mut active, mut exposed, mut latent, mut openable) = (0.0, 0.0, 0.0, 0.0);
            for e in enemy
                .iter()
                .filter(|e| set.iter().any(|h| h.distance(e.hex) <= radius))
            {
                if fenced(e) {
                    latent += size(s, e);
                    if e.nation.as_ref().is_some_and(|n| opens.contains(n)) {
                        openable += size(s, e);
                    }
                } else {
                    active += size(s, e);
                    if held.iter().any(|h| h.distance(e.hex) <= radius) {
                        exposed += size(s, e);
                    }
                }
            }
            let forces = inside.iter().map(|u| size(s, u)).sum();
            SectorView {
                hexes: set,
                active,
                exposed,
                latent,
                openable,
                forces,
            }
        })
        .collect()
}

/// R-MOVE-05: hexes a transfer of `u` could reach by the core's route rule
/// (road sides, a canal only by a bridge, own hexes out of enemy ZOC, no
/// enemy unit), searched once from the unit. The ZOC is the side's view, so
/// the set may miss hexes the core allows; the core's route decides.
fn road_reach(s: &GameState, u: &Unit, zoc: &BTreeSet<Hex>) -> BTreeSet<Hex> {
    let map = s.map();
    let mut seen = BTreeSet::from([u.hex]);
    let mut queue = std::collections::VecDeque::from([u.hex]);
    while let Some(h) = queue.pop_front() {
        for n in h.neighbors() {
            let ok = map.has_road(h, n)
                && (!map.has_canal(h, n) || map.has_bridge(h, n))
                && s.controller(n) == Some(u.side)
                && s.transfer_nation_ok(u.nation.as_deref(), n)
                && !zoc.contains(&n)
                && s.unit_at(n).is_none_or(|o| o.side == u.side);
            if ok && seen.insert(n) {
                queue.push_back(n);
            }
        }
    }
    seen
}

impl AiV1 {
    /// R-AI-01 role «Оборона» (stage 4b step 7, designer decision
    /// 2026-11-29): in a sector whose enemies near it are all behind a closed
    /// border — latent threat, none active — the side's ground units hold
    /// their hexes inside own supply instead of leaving for other goals. The
    /// border opening (an event or a decision) ends the role.
    pub(super) fn defence(&self, s: &GameState, plan: &mut super::Plan) {
        if self.hints.sectors.is_empty() {
            return;
        }
        let us = s.active_side();
        let views = sector_views(
            s,
            us,
            &self.hints.sectors,
            self.params.transfer.threat_radius,
        );
        for v in views.iter().filter(|v| v.latent > 0.0 && v.active == 0.0) {
            for u in s.units().filter(|u| {
                u.side == us && ground(s, u) && !s.unit_frozen(u) && v.hexes.contains(&u.hex)
            }) {
                plan.defence.insert(u.id);
            }
        }
    }

    /// R-AI-01 «сектора»: each sector's view and the forces it asks for —
    /// the defensive need (threat to own hexes / `need_ratio`) and, for an
    /// attacking side (stage 4b step 7), `attack_ratio` × the active enemy
    /// power in a sector holding an objective it can take now («ось удара»).
    /// A sector asks for help when its demand exceeds its forces.
    pub(super) fn sector_demand(&self, s: &GameState, us: SideId) -> (Vec<SectorView>, Vec<f64>) {
        let t = &self.params.transfer;
        let sectors = sector_views(s, us, &self.hints.sectors, t.threat_radius);
        let attacking = self.aggressiveness(us) >= self.params.moves.attack_from_aggressiveness;
        let demand: Vec<f64> = sectors
            .iter()
            .map(|v| {
                let target = attacking
                    && t.attack_ratio > 0.0
                    && s.objectives()
                        .iter()
                        .any(|o| v.hexes.contains(&o.hex) && super::takeable(s, us, o.hex));
                // Defensive need: threat to own hexes > forces × `need_ratio`.
                let defend = if t.need_ratio > 0.0 {
                    v.exposed / t.need_ratio
                } else {
                    v.exposed
                };
                // Stage 4b step 8.0b «подготовка удара»: an objective behind a
                // border an own decision opens — the attacker masses
                // `attack_ratio` × the enemy behind it before opening it.
                let prepare = attacking
                    && t.attack_ratio > 0.0
                    && v.openable > 0.0
                    && s.objectives().iter().any(|o| {
                        v.hexes.contains(&o.hex)
                            && s.controller(o.hex) != Some(us)
                            && s.border_closed(us, o.hex)
                            && !s.nation_of_hex(o.hex).is_some_and(|n| s.in_ceasefire(n))
                    });
                let mut d = defend;
                if target {
                    d = d.max(v.active * t.attack_ratio);
                }
                if prepare {
                    d = d.max(v.openable * t.attack_ratio);
                }
                d
            })
            .collect();
        (sectors, demand)
    }

    /// R-AI-01 «сектора»: whether sector `id` asks the active side for help
    /// now (its demand exceeds its forces); `None` — no such sector.
    pub fn sector_asks_for_help(&self, s: &GameState, id: &str) -> Option<bool> {
        let i = self.hints.sectors.iter().position(|(sid, _)| sid == id)?;
        let (views, need) = self.sector_demand(s, s.active_side());
        Some(need[i] > views[i].forces)
    }

    /// R-AI-01 «сектор держит цель» (stage 4b step 8.0b, designer decision
    /// 2026-11-29; `transfer.hold_objectives`): sector `d` gives no reserves,
    /// to either side, while it holds an objective of a side's `sequence`
    /// that side can take now (not held by it, not behind a closed border,
    /// not frozen by a ceasefire) — the attacker keeps its assault force, the
    /// holder its garrison, until the objective is taken or frozen.
    fn holds_objective(&self, s: &GameState, d: usize) -> bool {
        self.params.transfer.hold_objectives
            && self.hints.sides.iter().any(|(side, h)| {
                h.sequence
                    .iter()
                    .any(|o| self.sector_of.get(o) == Some(&d) && super::takeable(s, *side, *o))
            })
    }

    pub(super) fn transfer(&self, b: &Board) -> Option<Command> {
        let t = &self.params.transfer;
        if !t.enabled || self.hints.sectors.len() < 2 || self.transfers_done >= t.max_per_phase {
            return None;
        }
        let s = b.s;
        let enemy: Vec<&Unit> = b
            .enemy
            .iter()
            .copied()
            .filter(|u| ground(s, u) && !s.unit_frozen(u))
            .collect();
        let (sectors, demand) = self.sector_demand(s, b.side);
        // The neediest sector first.
        let mut needy: Vec<usize> = (0..sectors.len())
            .filter(|&i| demand[i] > sectors[i].forces)
            .collect();
        needy.sort_by(|&a, &c| {
            let gap = |i: usize| demand[i] - sectors[i].forces;
            gap(c).total_cmp(&gap(a)).then(a.cmp(&c))
        });
        let mpp = s.side(b.side).map_or(0, |x| x.mpp);
        let zoc = s.zoc_against(b.side);
        let busy: BTreeSet<UnitId> = self.plan.as_ref().map_or_else(BTreeSet::new, |p| {
            p.envelop
                .keys()
                .chain(p.guard.keys())
                .chain(p.withdraw.keys())
                .chain(p.pin.keys())
                .chain(p.hold.iter())
                // «Оборона»: a closed-border front keeps its units.
                .chain(p.defence.iter())
                .copied()
                .collect()
        });
        for n in needy {
            let target = &sectors[n].hexes;
            for (d, donor) in sectors.iter().enumerate() {
                // A donor keeps forces against its latent threat too: the border will open.
                let keep = donor.active + donor.latent;
                if d == n || donor.forces <= keep || self.holds_objective(s, d) {
                    continue;
                }
                let mut reserves: Vec<&Unit> = b
                    .own
                    .iter()
                    .copied()
                    .filter(|u| ground(s, u) && !s.unit_frozen(u))
                    .filter(|u| donor.hexes.contains(&u.hex) && !busy.contains(&u.id))
                    .filter(|u| !u.acted && !enemy.iter().any(|e| e.hex.distance(u.hex) <= 1))
                    .filter(|u| donor.forces - size(s, u) >= keep)
                    .collect();
                reserves.sort_by(|a, c| size(s, c).total_cmp(&size(s, a)).then(a.id.cmp(&c.id)));
                for u in reserves {
                    let Ok(cost) = s.transfer_cost(u.id) else {
                        continue;
                    };
                    if cost > mpp {
                        continue;
                    }
                    let near_enemy = |h: Hex| {
                        enemy
                            .iter()
                            .map(|e| e.hex.distance(h))
                            .min()
                            .unwrap_or(u32::MAX)
                    };
                    // Nearest the enemy first; the route search only until one is found.
                    // Variant `transfer_own_nation` (diagnostics A): only hexes of its nation.
                    let mut free: Vec<(u32, Hex)> = target
                        .iter()
                        .copied()
                        .filter(|h| {
                            s.unit_at(*h).is_none() && s.transfer_nation_ok(u.nation.as_deref(), *h)
                        })
                        .map(|h| (near_enemy(h), h))
                        .collect();
                    free.sort();
                    // R-AI-02: the hexes the road network reaches (one search per
                    // reserve) are tried first; then at most `max_destinations` others.
                    let reach = road_reach(s, u, &zoc);
                    let (near, far): (Vec<Hex>, Vec<Hex>) = free
                        .into_iter()
                        .map(|(_, h)| h)
                        .partition(|h| reach.contains(h));
                    let dest = near
                        .into_iter()
                        .chain(far.into_iter().take(t.max_destinations))
                        .find(|h| s.transfer_route(u.id, *h).is_ok());
                    if let Some(to) = dest {
                        return Some(Command::Transfer { unit: u.id, to });
                    }
                }
            }
        }
        None
    }
}
