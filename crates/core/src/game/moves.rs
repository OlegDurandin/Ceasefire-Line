//! R-MOVE-01..04, R-MOVE-06: movement along a path.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use crate::data::UnitTag;
use crate::error::{MoveError, RuleError};
use crate::hex::Hex;
use crate::movement::{enemy_zoc, enemy_zoc_counts, entry_cost_with_rail, Mobility, Occupancy};
use crate::side::SideId;

use super::{Event, GameState, Unit, UnitId};

struct Step {
    cost: u32,
    /// The step ends the move: enemy ZOC (R-MOVE-03), or in a breakthrough
    /// ZOC of `breakthrough_stop` enemy units (R-MOVE-07).
    enters_zoc: bool,
    /// R-MOVE-02: across a canal without a bridge; costs all remaining AP.
    boat: bool,
    /// R-TURN-02: along a road or dirt road and not into enemy ZOC — no
    /// night surcharge.
    on_road: bool,
}

/// Snapshot of what matters for one unit's movement.
struct MoveView<'a> {
    state: &'a GameState,
    unit: &'a Unit,
    road_only: bool,
    zoc: BTreeSet<Hex>,
    /// R-MOVE-07: enemy units whose ZOC covers each hex.
    zoc_units: BTreeMap<Hex, u8>,
    ground: BTreeMap<Hex, SideId>,
}

impl<'a> MoveView<'a> {
    fn new(state: &'a GameState, unit: &'a Unit) -> Self {
        Self::with(
            state,
            unit,
            state.occupancy_for(Some((unit.side, unit.nation.as_deref()))),
        )
    }

    /// The view over a given occupancy (R-MODE-01: the mover's known one).
    fn with(state: &'a GameState, unit: &'a Unit, occupancy: Occupancy) -> Self {
        let zoc_units = enemy_zoc_counts(&state.map, &occupancy, unit.side);
        Self {
            state,
            unit,
            road_only: state
                .class(unit)
                .is_ok_and(|class| class.has_tag(UnitTag::RollerBridge)),
            zoc: zoc_units.keys().copied().collect(),
            zoc_units,
            ground: occupancy.iter().map(|(&h, o)| (h, o.side)).collect(),
        }
    }

    fn illegal(&self, reason: MoveError) -> RuleError {
        RuleError::IllegalMove {
            unit: self.unit.id.0,
            reason,
        }
    }

    /// R-MOVE-01..03: one step. Friendly units may be passed through.
    fn step(&self, from: Hex, to: Hex, first: bool) -> Result<Step, RuleError> {
        if !from.is_adjacent(to) {
            return Err(self.illegal(MoveError::NotAdjacent));
        }
        if self.ground.get(&to).is_some_and(|&s| s != self.unit.side) {
            return Err(self.illegal(MoveError::Occupied));
        }
        // R-MOVE-06: a closed border to the nation holding `to`.
        if self.state.border_closed(self.unit.side, to) {
            return Err(self.illegal(MoveError::ClosedBorder));
        }
        let from_zoc = self.zoc.contains(&from);
        let to_zoc = self.zoc.contains(&to);
        let breakthrough = self.breakthrough();
        if from_zoc && to_zoc && !breakthrough {
            return Err(self.illegal(MoveError::ZocToZoc));
        }
        let map = &self.state.map;
        if self.road_only && !map.has_road(from, to) {
            return Err(self.illegal(MoveError::RoadRequired));
        }
        if map.needs_bridge(from, to) && !map.has_bridge(from, to) {
            // R-MOVE-02: only infantry, by boat; the far hex must be enterable.
            let class = self.state.class(self.unit)?;
            let cell = map
                .cell(to)
                .ok_or_else(|| self.illegal(MoveError::Impassable))?;
            let terrain = self.state.data.terrain.get(&cell.terrain)?;
            if !class.has_tag(UnitTag::BoatCrossing)
                || map.is_closed(to)
                || terrain.def.impassable
                || (terrain.def.requires_pass && !cell.pass)
            {
                return Err(self.illegal(MoveError::Impassable));
            }
            return Ok(Step {
                cost: 0,
                enters_zoc: self.stops_at(to),
                boat: true,
                on_road: false,
            });
        }
        let use_rail = !self.road_only
            && map.has_rail(from, to)
            && !from_zoc
            && !to_zoc
            && self.state.controller(from) == Some(self.unit.side)
            && self.state.controller(to) == Some(self.unit.side);
        let cost = entry_cost_with_rail(
            map,
            &self.state.data.terrain,
            from,
            to,
            Mobility::Tracked,
            to_zoc,
            use_rail,
        )?
        .ok_or_else(|| self.illegal(MoveError::Impassable))?;
        // Exit surcharge only for units that began the phase in ZOC; a
        // breakthrough pays per ZOC hex entered instead (R-MOVE-07).
        let surcharge = if breakthrough {
            if to_zoc {
                self.state.ap.breakthrough_zoc
            } else {
                0
            }
        } else if first && from_zoc && self.unit.started_in_zoc {
            self.state.ap.zoc_exit
        } else {
            0
        };
        Ok(Step {
            cost: cost + surcharge,
            enters_zoc: self.stops_at(to),
            boat: false,
            on_road: use_rail || ((map.has_road(from, to) || map.has_track(from, to)) && !to_zoc),
        })
    }

    /// R-TURN-02: the night surcharge for this step when still `due`;
    /// returns the extra cost and whether it is still due after the step.
    fn night(&self, step: &Step, due: bool) -> (u32, bool) {
        if due && !step.on_road {
            (self.state.ap.night_penalty, false)
        } else {
            (0, due)
        }
    }

    /// R-MOVE-07: the unit is in a breakthrough and the variant is on.
    fn breakthrough(&self) -> bool {
        self.unit.breakthrough && self.state.variants.breakthrough
    }

    /// Entering `hex` ends the move: enemy ZOC (R-MOVE-03); in a
    /// breakthrough only the ZOC of `breakthrough_stop` or more enemy units.
    fn stops_at(&self, hex: Hex) -> bool {
        let units = self.zoc_units.get(&hex).copied().unwrap_or(0);
        if self.breakthrough() {
            units >= self.state.ap.breakthrough_stop
        } else {
            units > 0
        }
    }

    fn can_end_at(&self, hex: Hex) -> bool {
        !self.ground.contains_key(&hex)
    }
}

impl GameState {
    fn movable_unit(&self, id: UnitId) -> Result<&Unit, RuleError> {
        let unit = self.own_unit(id)?;
        if !unit.can_move || unit.ap_halves == 0 {
            return Err(RuleError::IllegalMove {
                unit: id.0,
                reason: MoveError::CannotMove,
            });
        }
        Ok(unit)
    }

    /// Validates a path; returns its AP cost, whether it ends in enemy ZOC,
    /// whether its last step is a boat crossing and whether the night
    /// surcharge (R-TURN-02) is still due after it.
    fn plan_move(&self, id: UnitId, path: &[Hex]) -> Result<Plan, RuleError> {
        let unit = self.movable_unit(id)?;
        Self::plan_with(unit, &MoveView::new(self, unit), path)
    }

    /// [`Self::plan_move`] over a given view.
    fn plan_with(unit: &Unit, view: &MoveView, path: &[Hex]) -> Result<Plan, RuleError> {
        let Some(&last) = path.last() else {
            return Err(view.illegal(MoveError::EmptyPath));
        };
        let mut from = unit.hex;
        let mut total = 0u32;
        let mut in_zoc_stop = false;
        let mut boat = false;
        let mut night_due = unit.night_surcharge_due;
        for (i, &to) in path.iter().enumerate() {
            if in_zoc_stop {
                return Err(view.illegal(MoveError::ZocStop));
            }
            if boat {
                return Err(view.illegal(MoveError::BoatCrossingNotLast));
            }
            let step = view.step(from, to, i == 0)?;
            let (night, due) = view.night(&step, night_due);
            night_due = due;
            total = total.saturating_add(step.cost + night);
            in_zoc_stop = step.enters_zoc;
            boat = step.boat;
            from = to;
        }
        if !view.can_end_at(last) {
            return Err(view.illegal(MoveError::Occupied));
        }
        // A boat crossing needs at least the minimum AP left, then takes all.
        let needed = if boat {
            total.saturating_add(view.state.ap.min)
        } else {
            total
        };
        if needed > unit.ap_halves {
            return Err(view.illegal(MoveError::NotEnoughAp));
        }
        let cost = if boat { unit.ap_halves } else { total };
        Ok((cost, in_zoc_stop, boat, night_due))
    }

    /// R-MOVE-01..04, R-MOVE-06; R-MODE-01: under fog a move into a hidden
    /// enemy stops where the enemy is detected.
    pub(super) fn move_unit(&mut self, id: UnitId, path: &[Hex]) -> Result<Vec<Event>, RuleError> {
        if let Some((cut, detected)) = self.fog_stop(id, path)? {
            return self.stopped_move(id, &cut, detected);
        }
        let plan = self.plan_move(id, path)?;
        self.execute_move(id, path, plan)
    }

    /// R-MODE-01 (SC adaptation, designer 2026-12-06): enemy ground units
    /// the mover's side does not see now, by hex; empty without fog.
    fn hidden_enemies(&self, unit: &Unit) -> BTreeMap<Hex, UnitId> {
        if !self.variants.fog {
            return BTreeMap::new();
        }
        let seen = self.visible_to(unit.side).units;
        self.units
            .values()
            .filter(|u| u.side != unit.side && !seen.contains(&u.id))
            .map(|u| (u.hex, u.id))
            .collect()
    }

    /// R-MODE-01 (SC adaptation, designer 2026-12-06): the path is checked
    /// against what the mover's side knows (a refusal reveals nothing
    /// hidden). If it enters a hidden enemy's ZOC, the move is cut at that
    /// hex — the unit enters it and stops as at an ordinary ZOC stop
    /// (R-MOVE-03); if the next hex is held by a hidden enemy, the move is
    /// cut before it. When the cut path is not legal against the real
    /// position (an occupied end hex, ZOC to ZOC, the dearer ZOC entry), it
    /// is shortened until it is. Returns the cut path and the detected
    /// units; `None` — nothing hidden in the way.
    fn fog_stop(&self, id: UnitId, path: &[Hex]) -> Result<Option<FogStop>, RuleError> {
        let unit = self.movable_unit(id)?;
        let hidden = self.hidden_enemies(unit);
        if hidden.is_empty() {
            return Ok(None);
        }
        let full = self.occupancy_for(Some((unit.side, unit.nation.as_deref())));
        let mut known_occupancy = full.clone();
        known_occupancy.retain(|h, _| !hidden.contains_key(h));
        let known = MoveView::with(self, unit, known_occupancy);
        Self::plan_with(unit, &known, path)?;
        let truth = MoveView::with(self, unit, full.clone());
        let Some(i) = path.iter().position(|h| {
            hidden.contains_key(h) || truth.zoc_units.get(h) > known.zoc_units.get(h)
        }) else {
            return Ok(None);
        };
        let hex = path[i];
        let detected = hidden
            .iter()
            .filter(|(&h, _)| {
                h == hex
                    || full.get(&h).is_some_and(|&o| {
                        enemy_zoc(&self.map, &Occupancy::from([(h, o)]), unit.side).contains(&hex)
                    })
            })
            .map(|(_, &id)| id)
            .collect();
        let last = if hidden.contains_key(&hex) { i } else { i + 1 };
        let end = (1..=last)
            .rev()
            .find(|&n| Self::plan_with(unit, &truth, &path[..n]).is_ok())
            .unwrap_or(0);
        Ok(Some((path[..end].to_vec(), detected)))
    }

    /// R-MODE-01 (SC adaptation, designer 2026-12-06): the cut move, as an
    /// ordinary ZOC stop (R-MOVE-03): the unit pays for the hexes it
    /// entered, moves no more this phase, and keeps the rest of its AP and
    /// its strikes for attacks (R-MOVE-04) exactly as after entering a
    /// visible enemy's ZOC; the AP of the unexecuted part of the order is
    /// not given back as movement. No ambush bonus.
    fn stopped_move(
        &mut self,
        id: UnitId,
        cut: &[Hex],
        detected: Vec<UnitId>,
    ) -> Result<Vec<Event>, RuleError> {
        let mut events = if cut.is_empty() {
            Vec::new()
        } else {
            let plan = self.plan_move(id, cut)?;
            self.execute_move(id, cut, plan)?
        };
        let unit = self
            .units
            .get_mut(&id)
            .ok_or(RuleError::UnknownUnit(id.0))?;
        unit.can_move = false;
        unit.acted = true;
        events.push(Event::MoveStopped {
            unit: id,
            at: unit.hex,
            detected,
        });
        Ok(events)
    }

    /// Applies a planned move (R-MOVE-01..04, R-MOVE-06).
    fn execute_move(
        &mut self,
        id: UnitId,
        path: &[Hex],
        (cost, ends_in_zoc, by_boat, night_due): Plan,
    ) -> Result<Vec<Event>, RuleError> {
        let side = self.get_unit(id)?.side;
        // R-MOVE-06: a hex of the path in enemy ZOC (as the move began)
        // does not change hands; the final hex always does.
        let zoc = MoveView::new(self, self.get_unit(id)?).zoc;
        let boat_penalty = self.data.rules.movement.boat_crossing_readiness_pct;
        let mut events = vec![Event::UnitMoved {
            unit: id,
            path: path.to_vec(),
            ap_spent_halves: cost,
            by_boat,
        }];
        for (i, &hex) in path.iter().enumerate() {
            if i + 1 == path.len() || !zoc.contains(&hex) {
                self.take_hex(hex, side, &mut events)?;
            }
        }
        let unit = self
            .units
            .get_mut(&id)
            .ok_or(RuleError::UnknownUnit(id.0))?;
        if let Some(&last) = path.last() {
            unit.hex = last;
        }
        unit.ap_halves -= cost;
        unit.night_surcharge_due = night_due;
        unit.entrenchment = 0;
        unit.moved = true;
        unit.acted = true;
        if ends_in_zoc {
            unit.can_move = false;
        }
        if by_boat {
            unit.can_move = false;
            unit.crossing_penalty_pct = boat_penalty;
        }
        Ok(events)
    }

    /// Dijkstra over legal steps and the night surcharge state (R-TURN-02):
    /// best cost and predecessor per (hex, surcharge still due). Boat
    /// crossings are terminal and cost all remaining AP.
    fn search(&self, unit: &Unit) -> Result<BTreeMap<Node, (u32, Node)>, RuleError> {
        let view = MoveView::new(self, unit);
        let start: Node = (unit.hex, unit.night_surcharge_due);
        let mut best: BTreeMap<Node, (u32, Node)> = BTreeMap::from([(start, (0, start))]);
        let mut heap = BinaryHeap::from([Reverse((0u32, start))]);
        let mut boats: BTreeMap<Node, Node> = BTreeMap::new();
        while let Some(Reverse((cost, node))) = heap.pop() {
            let (hex, due) = node;
            if best.get(&node).is_some_and(|&(b, _)| cost > b) {
                continue;
            }
            if hex != start.0 && view.stops_at(hex) {
                continue;
            }
            for next in hex.neighbors() {
                let step = match view.step(hex, next, hex == start.0) {
                    Ok(s) => s,
                    Err(RuleError::IllegalMove { .. }) => continue,
                    Err(e) => return Err(e),
                };
                if next == start.0 {
                    continue;
                }
                let (night, next_due) = view.night(&step, due);
                let next_node = (next, next_due);
                if step.boat {
                    if cost.saturating_add(night).saturating_add(self.ap.min) <= unit.ap_halves {
                        boats.entry(next_node).or_insert(node);
                    }
                    continue;
                }
                let next_cost = cost.saturating_add(step.cost + night);
                if next_cost > unit.ap_halves {
                    continue;
                }
                if best.get(&next_node).is_none_or(|&(b, _)| next_cost < b) {
                    best.insert(next_node, (next_cost, node));
                    heap.push(Reverse((next_cost, next_node)));
                }
            }
        }
        for (node, from) in boats {
            best.entry(node).or_insert((unit.ap_halves, from));
        }
        Ok(best)
    }

    /// Cheapest search node per hex (ties: surcharge still due first).
    fn cheapest(best: &BTreeMap<Node, (u32, Node)>) -> BTreeMap<Hex, (u32, Node)> {
        let mut out: BTreeMap<Hex, (u32, Node)> = BTreeMap::new();
        for (&node, &(cost, _)) in best {
            let better = out
                .get(&node.0)
                .is_none_or(|&(c, n)| cost < c || (cost == c && node.1 && !n.1));
            if better {
                out.insert(node.0, (cost, node));
            }
        }
        out
    }

    /// R-MOVE-01..03: hexes the unit can end its move in, with AP cost (half-points).
    pub fn reachable(&self, id: UnitId) -> Result<BTreeMap<Hex, u32>, RuleError> {
        let unit = self.get_unit(id)?;
        if !unit.can_move || unit.side != self.active_side() {
            return Ok(BTreeMap::new());
        }
        let view = MoveView::new(self, unit);
        Ok(Self::cheapest(&self.search(unit)?)
            .into_iter()
            .filter(|&(hex, _)| hex != unit.hex && view.can_end_at(hex))
            .map(|(hex, (cost, _))| (hex, cost))
            .collect())
    }

    /// Cheapest legal path to `to` (hexes after the start), ready for
    /// [`super::Command::Move`]; `None` if `to` is not reachable.
    pub fn path_to(&self, id: UnitId, to: Hex) -> Result<Option<Vec<Hex>>, RuleError> {
        if !self.reachable(id)?.contains_key(&to) {
            return Ok(None);
        }
        let unit = self.get_unit(id)?;
        let best = self.search(unit)?;
        let Some(&(_, mut cur)) = Self::cheapest(&best).get(&to) else {
            return Ok(None);
        };
        let start = (unit.hex, unit.night_surcharge_due);
        let mut path = vec![to];
        while let Some(&(_, prev)) = best.get(&cur) {
            if prev == start || prev.0 == unit.hex {
                break;
            }
            path.push(prev.0);
            cur = prev;
        }
        path.reverse();
        Ok(Some(path))
    }
}

/// A search state: hex and whether the night surcharge is still due.
type Node = (Hex, bool);

/// R-MODE-01: a move cut by a hidden enemy — the path left and the units detected.
type FogStop = (Vec<Hex>, Vec<UnitId>);

/// A checked path: AP cost, ends in enemy ZOC, last step by boat, night
/// surcharge still due (R-TURN-02).
type Plan = (u32, bool, bool, bool);
