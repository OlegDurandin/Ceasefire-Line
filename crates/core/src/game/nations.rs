//! Stage 4b («Шестидневная война»): nations inside a side.
//!
//! - R-MOVE-06: the nation of a hex (map `nation_legend`) and closed borders
//!   (`closed_borders`): while a border is closed, ground units of the side
//!   do not enter hexes the nation holds, and nothing crosses it in either
//!   direction — no ground attack, bombardment, air strike or interception.
//! - R-EVT-01 `nation_ceasefire`: a nation leaves the war — its units freeze,
//!   its hexes close, and it and the enemy no longer fight.
//! - R-EVT-02: scenario decisions (`TakeDecision`).
//! - R-NM-02: the game ends when a side has no nation at war.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::error::RuleError;
use crate::hex::Hex;
use crate::side::SideId;

use super::{
    AirUnit, Effect, EndReason, Event, GameState, NmReason, Outcome, Predicate, ScenarioSetup, Unit,
};

/// R-MOVE-06 (stage 4b): while not `open`, ground units of `side` do not
/// enter hexes of `nation` held by the nation's side (movement, retreat,
/// advance after combat, transfer), and `side` and `nation` do not fight:
/// no ground attack, bombardment, air strike (on units, airfields, bridges)
/// or interception by `side` against the nation's units and hexes, nor by
/// the nation's units against `side` (designer decision 2026-11-29).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosedBorder {
    pub side: SideId,
    pub nation: String,
    pub open: bool,
}

/// R-EVT-02: what taking a decision costs. All parts are paid at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct DecisionCost {
    /// NM points the side loses (R-NM-01; never below 0).
    #[serde(default)]
    pub nm: u8,
    /// MPP paid; not enough MPP refuses the decision.
    #[serde(default)]
    pub mpp: u32,
    /// The ceasefire moves by this many turns (negative = earlier), never
    /// before the current turn — as the effect `shift_last_turn`.
    #[serde(default)]
    pub last_turn_shift: i32,
}

/// R-EVT-02: a decision the scenario offers one side.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    pub id: String,
    pub side: SideId,
    /// Locale keys of the title and the text («Решения» tab).
    pub title: String,
    pub text: String,
    /// First turn it may be taken.
    pub from_turn: u32,
    /// Last turn it may be taken (inclusive); `None` — until the end.
    pub until_turn: Option<u32>,
    pub cost: DecisionCost,
    /// Applied in order, like an event's effects (R-EVT-01).
    pub effects: Vec<Effect>,
    /// R-AI-01: the computer takes it when this holds (and it is available);
    /// `None` — the computer never takes it.
    pub ai_when: Option<Predicate>,
}

/// R-EVT-02: why a decision cannot be taken now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionError {
    Unknown,
    /// Not the active side's decision (or not its phase).
    NotYourPhase,
    Taken,
    /// Before `from_turn`.
    NotYet,
    /// After `until_turn`.
    Expired,
    NotEnoughMpp,
}

/// R-EVT-02: a decision with its availability now («Решения» tab).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionStatus {
    #[serde(flatten)]
    pub decision: Decision,
    pub taken: bool,
    /// `None` — it can be taken now.
    pub blocked: Option<DecisionError>,
}

/// The scenario's nations, borders and decisions (stage 4b).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WarSetup {
    /// R-MOVE-06: nation of each tagged hex (map `nation_legend`).
    pub nation_hexes: BTreeMap<Hex, String>,
    /// Nation → side as the map's legend gives it; units add their nations
    /// when the game is built ([`scenario_nations`]).
    pub nation_sides: BTreeMap<String, SideId>,
    pub closed_borders: Vec<ClosedBorder>,
    pub decisions: Vec<Decision>,
}

/// R-EVT-01: a nation out of the war — since `turn`, with its frozen hexes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NationCeasefire {
    pub nation: String,
    pub side: SideId,
    pub turn: u32,
    /// Closed to ground units and supply of every side; their owner never changes.
    pub hexes: BTreeSet<Hex>,
}

/// Nations of the scenario and their sides: the map's legend plus the
/// nations of every unit (start, event and decision reinforcements).
/// `Err(nation)` — a nation on two sides.
pub fn scenario_nations(setup: &ScenarioSetup) -> Result<BTreeMap<String, SideId>, String> {
    let mut out = setup.war.nation_sides.clone();
    let reinforcements = setup
        .events
        .iter()
        .flat_map(|e| &e.effects)
        .chain(setup.war.decisions.iter().flat_map(|d| &d.effects))
        .flat_map(|e| match e {
            Effect::Reinforcements { units } => units.as_slice(),
            _ => &[],
        });
    for u in setup.units.iter().chain(reinforcements) {
        if let Some(n) = &u.nation {
            if *out.entry(n.clone()).or_insert(u.side) != u.side {
                return Err(n.clone());
            }
        }
    }
    Ok(out)
}

impl GameState {
    // ------------------------------------------------------------ queries

    /// R-MOVE-06: the nation a hex belongs to (map `nation_legend`), if any.
    pub fn nation_of_hex(&self, hex: Hex) -> Option<&str> {
        self.nation_hexes.get(&hex).map(String::as_str)
    }

    /// R-MOVE-05 variant `transfer_own_nation` (stage 4b step 8.0): a unit of
    /// `nation` may be transferred through and into `hex` — the hex is of its
    /// nation (map `nation_legend`), or untagged and the nation has no tagged
    /// hexes (the side's home land, e.g. Israel in «Шестидневная война»).
    /// Always true with the variant off or for a unit without a nation.
    pub fn transfer_nation_ok(&self, nation: Option<&str>, hex: Hex) -> bool {
        let Some(n) = nation.filter(|_| self.variants.transfer_own_nation) else {
            return true;
        };
        match self.nation_hexes.get(&hex) {
            Some(tag) => tag == n,
            None => !self.tagged_nations.contains(n),
        }
    }

    /// Nations of the scenario and their sides.
    pub fn nations(&self) -> &BTreeMap<String, SideId> {
        &self.nation_sides
    }

    /// R-EVT-01: nations out of the war, with their frozen hexes («серая вуаль»).
    pub fn ceasefires(&self) -> impl Iterator<Item = &NationCeasefire> {
        self.ceasefires.values()
    }

    pub fn in_ceasefire(&self, nation: &str) -> bool {
        self.ceasefires.contains_key(nation)
    }

    /// R-EVT-01: a hex frozen by a nation's ceasefire.
    pub fn is_frozen_hex(&self, hex: Hex) -> bool {
        self.ceasefires.values().any(|c| c.hexes.contains(&hex))
    }

    /// R-MOVE-06: borders of the scenario, open or closed.
    pub fn closed_borders(&self) -> &[ClosedBorder] {
        &self.closed_borders
    }

    /// R-EVT-01 `nation_losses`: steps lost by the nation's units so far.
    pub fn nation_steps_lost(&self, nation: &str) -> u32 {
        self.nation_steps_lost.get(nation).copied().unwrap_or(0)
    }

    fn frozen_nation(&self, nation: Option<&str>) -> bool {
        nation.is_some_and(|n| self.ceasefires.contains_key(n))
    }

    /// R-EVT-01: a ground unit of a nation in ceasefire (no moves, attacks, ZOC).
    pub fn unit_frozen(&self, unit: &Unit) -> bool {
        self.frozen_nation(unit.nation.as_deref())
    }

    /// R-EVT-01: an aircraft of a nation in ceasefire (no sorties,
    /// interception, escort or rebasing).
    pub fn air_frozen(&self, a: &AirUnit) -> bool {
        self.frozen_nation(a.nation.as_deref())
    }

    /// R-EVT-01: two forces of different sides do not fight once either
    /// belongs to a nation in ceasefire.
    pub(super) fn at_peace(&self, a: (SideId, Option<&str>), b: (SideId, Option<&str>)) -> bool {
        a.0 != b.0 && (self.frozen_nation(a.1) || self.frozen_nation(b.1))
    }

    /// R-MOVE-06: a closed border stands between two forces of different
    /// sides — `(side, nation)` each: one is of the border's side, the other
    /// of its nation (designer decision 2026-11-29: no fire across it in
    /// either direction).
    pub fn border_between(&self, a: (SideId, Option<&str>), b: (SideId, Option<&str>)) -> bool {
        a.0 != b.0
            && self.closed_borders.iter().any(|c| {
                !c.open
                    && ((c.side == a.0 && b.1 == Some(c.nation.as_str()))
                        || (c.side == b.0 && a.1 == Some(c.nation.as_str())))
            })
    }

    /// R-MOVE-06: a force `(side, nation)` may not strike at `hex` across a
    /// closed border — the hex is held by a nation the side's border to is
    /// closed, or by a side whose border to the force's nation is closed.
    pub fn hex_across_border(&self, actor: (SideId, Option<&str>), hex: Hex) -> bool {
        if self.border_closed(actor.0, hex) {
            return true;
        }
        let Some(holder) = self.control.get(&hex).filter(|s| **s != actor.0) else {
            return false;
        };
        let holder_nation = self.nation_hexes.get(&hex).map(String::as_str);
        self.border_between(actor, (*holder, holder_nation))
    }

    /// R-MOVE-06: ground units of `side` may not enter `hex` — a closed
    /// border to the nation holding it.
    pub fn border_closed(&self, side: SideId, hex: Hex) -> bool {
        let Some(nation) = self.nation_hexes.get(&hex) else {
            return false;
        };
        let holder = self.control.get(&hex);
        self.closed_borders.iter().any(|b| {
            !b.open
                && b.side == side
                && &b.nation == nation
                && holder.is_some()
                && holder == self.nation_sides.get(nation)
        })
    }

    /// R-NM-02: nations of `side` (from the map and its units).
    fn side_nations(&self, side: SideId) -> impl Iterator<Item = &String> {
        self.nation_sides
            .iter()
            .filter(move |(_, s)| **s == side)
            .map(|(n, _)| n)
    }

    /// R-EVT-01 `nation_objectives_lost`: objectives in the nation's hexes,
    /// and how many of them its side does not hold now.
    pub fn nation_objectives(&self, nation: &str) -> (u32, u32) {
        let side = self.nation_sides.get(nation);
        let mut total = 0;
        let mut lost = 0;
        for o in &self.objectives {
            if self.nation_hexes.get(&o.hex).map(String::as_str) == Some(nation) {
                total += 1;
                if self.control.get(&o.hex) != side {
                    lost += 1;
                }
            }
        }
        (total, lost)
    }

    // ------------------------------------------------------------ predicates

    /// R-EVT-01: the stage 4b predicates.
    pub(super) fn holds_nation(&self, p: &Predicate) -> Option<bool> {
        Some(match p {
            Predicate::NationCeasefire { nation } => self.in_ceasefire(nation),
            Predicate::NationLosses { nation, steps } => self.nation_steps_lost(nation) >= *steps,
            Predicate::NationObjectivesLost { nation, count } => {
                let (total, lost) = self.nation_objectives(nation);
                match count {
                    Some(n) => lost >= *n,
                    None => total > 0 && lost == total,
                }
            }
            Predicate::ForceRatio {
                side,
                nation,
                km,
                ratio_pct,
            } => {
                let r = crate::scale::range_in_hexes(f64::from(*km), self.hex_km);
                let combat: Vec<&Unit> = self
                    .units
                    .values()
                    .filter(|u| u.hq_rating.is_none() && !self.unit_frozen(u))
                    .filter(|u| {
                        self.data
                            .units
                            .get(&u.class)
                            .is_ok_and(|c| c.target_class.is_ground())
                    })
                    .collect();
                let weight = |u: &Unit| {
                    let attack = self
                        .data
                        .units
                        .get(&u.class)
                        .map_or(1.0, |c| c.attack.soft.max(c.attack.hard));
                    f64::from(u.strength) * attack
                };
                let theirs: Vec<&&Unit> = combat
                    .iter()
                    .filter(|u| u.nation.as_deref() == Some(nation.as_str()))
                    .collect();
                let threat: f64 = theirs.iter().map(|u| weight(u)).sum();
                let ours: f64 = combat
                    .iter()
                    .filter(|u| u.side == *side)
                    .filter(|u| theirs.iter().any(|e| e.hex.distance(u.hex) <= r))
                    .map(|u| weight(u))
                    .sum();
                threat <= 0.0 || ours * 100.0 >= f64::from(*ratio_pct) * threat
            }
            _ => return None,
        })
    }

    // ------------------------------------------------------------ changes

    /// R-EVT-01: counts steps lost by a unit of `nation` (for `nation_losses`).
    pub(super) fn note_nation_losses(&mut self, nation: Option<&str>, steps: u8) {
        if let Some(n) = nation.filter(|_| steps > 0) {
            *self.nation_steps_lost.entry(n.to_owned()).or_insert(0) += u32::from(steps);
        }
    }

    /// R-EVT-01 effect `nation_ceasefire`: the nation's hexes held by its side
    /// (but not those with a unit of another nation) and the hexes of its
    /// ground units close to every ground unit and to supply, and keep their
    /// owner; objectives in the nation's hexes keep their owner too. Its
    /// units stop where they are. A second ceasefire of the nation does nothing.
    pub(super) fn nation_ceasefire(
        &mut self,
        nation: &str,
        events: &mut Vec<Event>,
    ) -> Result<(), RuleError> {
        if self.ceasefires.contains_key(nation) {
            return Ok(());
        }
        let side = *self
            .nation_sides
            .get(nation)
            .ok_or_else(|| RuleError::InvalidData(format!("unknown nation `{nation}`")))?;
        let ground = |u: &&Unit| {
            self.data
                .units
                .get(&u.class)
                .is_ok_and(|c| c.target_class.is_ground())
        };
        let own_nation = |u: &Unit| u.nation.as_deref() == Some(nation);
        let others: BTreeSet<Hex> = self
            .units
            .values()
            .filter(ground)
            .filter(|u| !own_nation(u))
            .map(|u| u.hex)
            .collect();
        let mut hexes: BTreeSet<Hex> = self
            .nation_hexes
            .iter()
            .filter(|(h, n)| {
                n.as_str() == nation && self.control.get(h) == Some(&side) && !others.contains(h)
            })
            .map(|(h, _)| *h)
            .collect();
        hexes.extend(
            self.units
                .values()
                .filter(ground)
                .filter(|u| own_nation(u))
                .map(|u| u.hex),
        );
        for h in &hexes {
            self.map.close(*h);
            self.locked_control.insert(*h);
        }
        for o in &self.objectives {
            if self.nation_hexes.get(&o.hex).map(String::as_str) == Some(nation) {
                self.locked_control.insert(o.hex);
            }
        }
        for u in self.units.values_mut().filter(|u| own_nation(u)) {
            u.ap_halves = 0;
            u.strikes_left = 0;
            u.can_move = false;
            u.acted = true;
            u.breakthrough = false;
        }
        if self
            .pending_advance
            .is_some_and(|p| self.units.get(&p.unit).is_some_and(own_nation))
        {
            self.pending_advance = None;
        }
        events.push(Event::NationCeasefire {
            nation: nation.to_owned(),
            side,
            hexes: hexes.iter().copied().collect(),
        });
        self.ceasefires.insert(
            nation.to_owned(),
            NationCeasefire {
                nation: nation.to_owned(),
                side,
                turn: self.turn,
                hexes,
            },
        );
        Ok(())
    }

    /// R-MOVE-06 effect `open_border`.
    pub(super) fn open_border(&mut self, side: SideId, nation: &str, events: &mut Vec<Event>) {
        let mut opened = false;
        for b in self
            .closed_borders
            .iter_mut()
            .filter(|b| b.side == side && b.nation == nation && !b.open)
        {
            b.open = true;
            opened = true;
        }
        if opened {
            events.push(Event::BorderOpened {
                side,
                nation: nation.to_owned(),
            });
        }
    }

    /// R-NM-02: a side whose every nation is in ceasefire ends the game —
    /// decided by victory points now, as by date. Sides without nations
    /// never end it this way.
    pub(super) fn ceasefire_end(&self) -> Option<Outcome> {
        let done = self.sides.iter().any(|s| {
            let mut nations = self.side_nations(s.id).peekable();
            nations.peek().is_some() && nations.all(|n| self.ceasefires.contains_key(n))
        });
        done.then(|| self.vp_outcome(EndReason::Ceasefire))
    }

    /// After effects that may end the war: sets the outcome and reports it.
    pub(super) fn check_ceasefire_end(&mut self, events: &mut Vec<Event>) {
        if self.outcome.is_none() {
            if let Some(outcome) = self.ceasefire_end() {
                self.outcome = Some(outcome.clone());
                events.push(Event::GameOver { outcome });
            }
        }
    }

    // ------------------------------------------------------------ decisions

    /// R-EVT-02: decisions of the scenario with their availability now.
    pub fn decisions(&self) -> Vec<DecisionStatus> {
        self.decisions
            .iter()
            .map(|d| DecisionStatus {
                decision: d.clone(),
                taken: self.taken_decisions.contains(&d.id),
                blocked: self.decision_block(d),
            })
            .collect()
    }

    fn decision_block(&self, d: &Decision) -> Option<DecisionError> {
        if self.taken_decisions.contains(&d.id) {
            return Some(DecisionError::Taken);
        }
        if self.outcome.is_some() || d.side != self.active_side() {
            return Some(DecisionError::NotYourPhase);
        }
        if self.turn < d.from_turn {
            return Some(DecisionError::NotYet);
        }
        if d.until_turn.is_some_and(|t| self.turn > t) {
            return Some(DecisionError::Expired);
        }
        if self.side(d.side).is_none_or(|s| s.mpp < d.cost.mpp) {
            return Some(DecisionError::NotEnoughMpp);
        }
        None
    }

    /// R-EVT-02, R-AI-01: decisions the active side's computer player takes
    /// now — available, with an `ai.when` that holds — in file order.
    pub fn ai_decisions(&self) -> Result<Vec<String>, RuleError> {
        let mut supply = BTreeMap::new();
        let mut out = Vec::new();
        for d in &self.decisions {
            let Some(when) = &d.ai_when else { continue };
            if self.decision_block(d).is_none() && self.holds(when, &mut supply)? {
                out.push(d.id.clone());
            }
        }
        Ok(out)
    }

    /// R-EVT-02 `TakeDecision`: once per game, in the side's own phase, within
    /// its window; the cost is paid, then the effects apply in order.
    pub(super) fn take_decision(&mut self, id: &str) -> Result<Vec<Event>, RuleError> {
        let d = self
            .decisions
            .iter()
            .find(|d| d.id == id)
            .cloned()
            .ok_or_else(|| RuleError::IllegalDecision {
                id: id.to_owned(),
                reason: DecisionError::Unknown,
            })?;
        if let Some(reason) = self.decision_block(&d) {
            return Err(RuleError::IllegalDecision {
                id: id.to_owned(),
                reason,
            });
        }
        self.taken_decisions.insert(d.id.clone());
        let mut events = vec![Event::DecisionTaken {
            id: d.id.clone(),
            side: d.side,
            cost: d.cost,
            effects: d.effects.clone(),
        }];
        if d.cost.mpp > 0 {
            let s = self.side_state_mut(d.side)?;
            s.mpp -= d.cost.mpp;
            let total = s.mpp;
            events.push(Event::MppChanged {
                side: d.side,
                amount: -i32::try_from(d.cost.mpp).unwrap_or(i32::MAX),
                total,
            });
        }
        if d.cost.nm > 0 {
            self.change_nm(
                d.side,
                -i32::from(d.cost.nm),
                NmReason::Decision { id: d.id.clone() },
                &mut events,
            )?;
        }
        if d.cost.last_turn_shift != 0 {
            self.apply_effect(
                &d.id,
                &Effect::ShiftLastTurn {
                    turns: d.cost.last_turn_shift,
                },
                &mut events,
            )?;
        }
        for effect in &d.effects {
            self.apply_effect(&d.id, effect, &mut events)?;
        }
        self.check_ceasefire_end(&mut events);
        Ok(events)
    }
}
