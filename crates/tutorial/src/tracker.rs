//! R-TUT-02, R-TUT-03: which step of a lesson the player is on. The client
//! (through WASM) and `sim tutorial` feed it the core's events after every
//! command and the client's facts; it checks the current step's condition
//! on the game state and moves on while steps are done.

use std::collections::{BTreeMap, BTreeSet};

use ceasefire_core::game::{Event, GameState, UnitId};
use ceasefire_core::scenario::{axial_to_offset, offset_to_axial};
use ceasefire_core::side::SideId;
use serde::{Deserialize, Serialize};

use crate::lesson::{ActionKind, Cell, CombatOutcome, Condition, Lesson};

/// What only the client knows (R-TUT-02): layers switched on, the selected
/// unit, the target whose forecast is on screen. Sent whole each time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientFacts {
    #[serde(default)]
    pub layers: Vec<String>,
    #[serde(default)]
    pub selected: Option<u32>,
    #[serde(default)]
    pub forecast: Option<u32>,
    /// R-UI-04 tab of the top bar on screen (`map` when none is open).
    #[serde(default)]
    pub tab: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ActionRecord {
    kind: ActionKind,
    unit: Option<UnitId>,
    prepared: bool,
    attack_no: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CombatRecord {
    outcome: CombatOutcome,
    attacker: Option<UnitId>,
    defender: Option<UnitId>,
}

/// Since the start of the current step.
#[derive(Debug, Clone, Default)]
struct Seen {
    actions: Vec<ActionRecord>,
    combats: Vec<CombatRecord>,
    phases_ended: Vec<SideId>,
    selected: BTreeSet<u32>,
    forecasts: BTreeSet<u32>,
    tabs: BTreeSet<String>,
    /// R-AIR-02: the player's aircraft in an air battle (interception).
    intercepted: Vec<UnitId>,
}

/// R-TUT-03: what the lesson window shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    /// 0-based index of the current step (= `total` when finished).
    pub index: usize,
    pub total: usize,
    pub finished: bool,
    pub id: Option<String>,
    /// Locale key of the task.
    pub text: Option<String>,
    /// Hex to pulse (the unit's current hex for a unit highlight).
    pub hex: Option<Cell>,
    /// Stable id of the interface element to light up.
    pub ui: Option<String>,
    /// R-TUT-04: locale key of the explanation when the shown outcome did not happen.
    pub failed: Option<String>,
    /// Locale key of «чему вы научились».
    pub summary: String,
    pub passed: Vec<String>,
    pub skipped: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Tracker {
    lesson: Lesson,
    player: SideId,
    step: usize,
    seen: Seen,
    facts: ClientFacts,
    failed: bool,
    /// Unit → side, kept for units that are gone (destroyed attackers).
    sides: BTreeMap<UnitId, SideId>,
    passed: Vec<String>,
    skipped: Vec<String>,
}

impl Tracker {
    pub fn new(lesson: Lesson, state: &GameState) -> Self {
        let mut t = Self {
            player: SideId(lesson.player),
            lesson,
            step: 0,
            seen: Seen::default(),
            facts: ClientFacts::default(),
            failed: false,
            sides: BTreeMap::new(),
            passed: Vec::new(),
            skipped: Vec::new(),
        };
        t.learn_sides(state);
        t.evaluate(state);
        t
    }

    pub fn lesson(&self) -> &Lesson {
        &self.lesson
    }

    pub fn finished(&self) -> bool {
        self.step >= self.lesson.steps.len()
    }

    fn learn_sides(&mut self, s: &GameState) {
        for u in s.units() {
            self.sides.insert(u.id, u.side);
        }
        for a in s.air_units() {
            self.sides.insert(a.id, a.side);
        }
    }

    fn mine(&self, u: UnitId) -> bool {
        self.sides.get(&u) == Some(&self.player)
    }

    /// The events of one accepted command, then the check. Returns the ids
    /// of the steps it completed.
    pub fn observe(&mut self, s: &GameState, events: &[Event]) -> Vec<String> {
        self.learn_sides(s);
        let mut combat: Option<usize> = None;
        for e in events {
            match e {
                Event::UnitMoved { unit, .. } if self.mine(*unit) => {
                    self.act(ActionKind::Moved, Some(*unit), false, 0)
                }
                Event::CombatResolved {
                    attacker, defender, ..
                } => {
                    if self.mine(*attacker) {
                        let u = s.unit(*attacker);
                        // Attacking does not set `moved`: still false → from place.
                        let prepared = u.is_some_and(|u| !u.moved);
                        let n = u.map_or(0, |u| u.attacks_made);
                        self.act(ActionKind::Attacked, Some(*attacker), prepared, n);
                    }
                    // Held until a retreat or destruction says otherwise.
                    self.seen.combats.push(CombatRecord {
                        outcome: CombatOutcome::Held,
                        attacker: Some(*attacker),
                        defender: Some(*defender),
                    });
                    combat = Some(self.seen.combats.len() - 1);
                }
                Event::Retreated { unit, .. } => {
                    self.settle(combat, *unit, CombatOutcome::Retreated)
                }
                Event::UnitDestroyed { unit } => {
                    self.settle(combat, *unit, CombatOutcome::Destroyed)
                }
                Event::Bombarded { unit, .. } if self.mine(*unit) => {
                    self.act(ActionKind::Bombarded, Some(*unit), false, 0)
                }
                Event::Advanced { unit, .. } => {
                    if self.mine(*unit) {
                        self.act(ActionKind::Advanced, Some(*unit), false, 0);
                    }
                    let rec = |outcome| CombatRecord {
                        outcome,
                        attacker: Some(*unit),
                        defender: None,
                    };
                    self.seen.combats.push(rec(CombatOutcome::Occupied));
                    if s.unit(*unit).is_some_and(|u| u.breakthrough) {
                        self.seen.combats.push(rec(CombatOutcome::Breakthrough));
                    }
                }
                Event::Reinforced { unit, .. } if self.mine(*unit) => {
                    self.act(ActionKind::Reinforced, Some(*unit), false, 0)
                }
                Event::Purchased { side, .. } if *side == self.player => {
                    self.act(ActionKind::Bought, None, false, 0)
                }
                Event::Transferred { unit, .. } if self.mine(*unit) => {
                    self.act(ActionKind::Transferred, Some(*unit), false, 0)
                }
                Event::AirStrike { unit, .. } | Event::AirfieldStrike { unit, .. }
                    if self.mine(*unit) =>
                {
                    self.act(ActionKind::AirStrike, Some(*unit), false, 0)
                }
                Event::AirBattle { a, b, .. } => {
                    for u in [a, b] {
                        if self.mine(*u) {
                            self.seen.intercepted.push(*u);
                        }
                    }
                }
                Event::PhaseEnded { side, .. } => self.seen.phases_ended.push(*side),
                _ => {}
            }
        }
        self.evaluate(s)
    }

    fn act(&mut self, kind: ActionKind, unit: Option<UnitId>, prepared: bool, attack_no: u32) {
        self.seen.actions.push(ActionRecord {
            kind,
            unit,
            prepared,
            attack_no,
        });
    }

    /// A retreat or destruction of the last combat's defender.
    fn settle(&mut self, combat: Option<usize>, unit: UnitId, outcome: CombatOutcome) {
        if let Some(c) = combat.and_then(|i| self.seen.combats.get_mut(i)) {
            if c.defender == Some(unit) && c.outcome == CombatOutcome::Held {
                c.outcome = outcome;
            }
        }
    }

    /// The client's facts now (sent after every refresh); the selected unit
    /// and the forecast target count for the rest of the step.
    pub fn set_facts(&mut self, s: &GameState, facts: ClientFacts) -> Vec<String> {
        self.facts = facts;
        self.latch_facts();
        self.evaluate(s)
    }

    fn latch_facts(&mut self) {
        if let Some(u) = self.facts.selected {
            self.seen.selected.insert(u);
        }
        if let Some(u) = self.facts.forecast {
            self.seen.forecasts.insert(u);
        }
        if let Some(tab) = &self.facts.tab {
            self.seen.tabs.insert(tab.clone());
        }
    }

    /// R-TUT-03 «Пропустить шаг».
    pub fn skip(&mut self, s: &GameState) -> Vec<String> {
        if let Some(step) = self.lesson.steps.get(self.step) {
            self.skipped.push(step.id.clone());
            self.next_step();
        }
        self.evaluate(s)
    }

    fn next_step(&mut self) {
        self.step += 1;
        self.failed = false;
        self.seen = Seen::default();
        self.latch_facts();
    }

    /// Moves on while the current step is done; sets the failure flag.
    pub fn evaluate(&mut self, s: &GameState) -> Vec<String> {
        let mut done = Vec::new();
        while let Some(step) = self.lesson.steps.get(self.step) {
            if self.holds(&step.done, s) {
                done.push(step.id.clone());
                self.passed.push(step.id.clone());
                self.next_step();
                continue;
            }
            self.failed = step
                .on_fail
                .as_ref()
                .is_some_and(|f| self.holds(&f.when, s));
            break;
        }
        done
    }

    pub fn status(&self, s: &GameState) -> Status {
        let step = self.lesson.steps.get(self.step);
        let h = step.map(|x| &x.highlight);
        let unit_hex = h
            .and_then(|h| h.unit)
            .and_then(|u| s.unit(UnitId(u)))
            .map(|u| axial_to_offset(u.hex));
        Status {
            index: self.step,
            total: self.lesson.steps.len(),
            finished: step.is_none(),
            id: step.map(|x| x.id.clone()),
            text: step.map(|x| x.text.clone()),
            hex: unit_hex.or_else(|| h.and_then(|h| h.hex)),
            ui: h.and_then(|h| h.ui.clone()),
            failed: step
                .filter(|_| self.failed)
                .and_then(|x| x.on_fail.as_ref())
                .map(|f| f.text.clone()),
            summary: self.lesson.summary.clone(),
            passed: self.passed.clone(),
            skipped: self.skipped.clone(),
        }
    }

    /// The unit `id`, or all the player's units.
    fn units<'s>(
        &self,
        s: &'s GameState,
        id: Option<u32>,
    ) -> impl Iterator<Item = &'s ceasefire_core::game::Unit> + 's {
        let player = self.player;
        s.units()
            .filter(move |u| id.map_or(u.side == player, |id| u.id == UnitId(id)))
    }

    /// R-TUT-02: one condition on the state, the step's records and the facts.
    pub fn holds(&self, c: &Condition, s: &GameState) -> bool {
        let side = |x: Option<u8>| x.map_or(self.player, SideId);
        let id = |u: Option<u32>| u.map(UnitId);
        match c {
            Condition::All { of } => of.iter().all(|c| self.holds(c, s)),
            Condition::Any { of } => of.iter().any(|c| self.holds(c, s)),
            Condition::Not { of } => !self.holds(of, s),
            Condition::UnitInHex { unit, hex } => {
                let h = offset_to_axial(*hex);
                match unit {
                    Some(u) => s.unit(UnitId(*u)).is_some_and(|u| u.hex == h),
                    None => s.unit_at(h).is_some_and(|u| u.side == self.player),
                }
            }
            Condition::UnitOnTerrain { unit, terrain } => self
                .units(s, *unit)
                .any(|u| s.map().cell(u.hex).is_some_and(|c| &c.terrain == terrain)),
            Condition::InEnemyZoc { unit } => {
                let zoc = s.zoc_against(self.player);
                self.units(s, *unit).any(|u| zoc.contains(&u.hex))
            }
            Condition::UnitSelected { unit } => match unit {
                Some(u) => self.seen.selected.contains(u),
                None => !self.seen.selected.is_empty(),
            },
            Condition::Action {
                kind,
                unit,
                prepared,
                nth,
            } => self.seen.actions.iter().any(|a| {
                a.kind == *kind
                    && (unit.is_none() || a.unit == id(*unit))
                    && prepared.is_none_or(|p| a.prepared == p)
                    && nth.is_none_or(|n| a.attack_no >= n)
            }),
            Condition::Combat {
                outcome,
                attacker,
                defender,
            } => self.seen.combats.iter().any(|r| {
                r.outcome == *outcome
                    && (attacker.is_none() || r.attacker == id(*attacker))
                    && (defender.is_none() || r.defender == id(*defender))
            }),
            Condition::LayerOn { layer } => self.facts.layers.iter().any(|l| l == layer),
            Condition::ForecastShown { target } => match target {
                Some(t) => self.seen.forecasts.contains(t),
                None => !self.seen.forecasts.is_empty(),
            },
            Condition::HexControl { hex, side: x } => {
                s.controller(offset_to_axial(*hex)) == Some(side(*x))
            }
            Condition::Supply {
                hex,
                side: x,
                at_most,
                at_least,
            } => s.hex_supply(side(*x)).is_ok_and(|m| {
                let v = m.get(offset_to_axial(*hex));
                at_most.is_none_or(|n| v <= n) && at_least.is_none_or(|n| v >= n)
            }),
            Condition::UnitSupply {
                unit,
                at_most,
                at_least,
            } => s.unit(UnitId(*unit)).is_some_and(|u| {
                at_most.is_none_or(|n| u.supply <= n) && at_least.is_none_or(|n| u.supply >= n)
            }),
            Condition::PhaseEnded { side: x } => self.seen.phases_ended.contains(&side(*x)),
            Condition::TurnAtLeast { turn } => s.turn() >= *turn,
            Condition::Attached { unit, hq } => self
                .units(s, *unit)
                .filter(|u| unit.is_some() || u.hq_rating.is_none())
                .any(|u| {
                    u.attached_hq
                        .is_some_and(|h| hq.is_none_or(|x| h == UnitId(x)))
                }),
            Condition::Intercepted { unit } => self
                .seen
                .intercepted
                .iter()
                .any(|u| unit.is_none_or(|x| *u == UnitId(x))),
            Condition::TabOpen { tab } => self.seen.tabs.contains(tab),
            Condition::GameOver {} => s.outcome().is_some(),
            Condition::Won { side: x } => s.outcome().is_some_and(|o| o.winner == Some(side(*x))),
        }
    }
}
