//! R-TUT-02, R-TUT-03: which step of a lesson the player is on. The client
//! (through WASM) and `sim tutorial` feed it the core's events after every
//! command and the client's facts; it checks the current step's condition
//! on the game state and moves on while steps are done.

use std::collections::{BTreeMap, BTreeSet};

use ceasefire_core::game::{Event, GameState, UnitId};
use ceasefire_core::scenario::{axial_to_offset, offset_to_axial};
use ceasefire_core::side::SideId;
use serde::{Deserialize, Serialize};

use ceasefire_core::game::Command;

use crate::lesson::{ActionKind, Cell, CombatOutcome, Condition, HintMode, Lesson};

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
    refusals: Vec<(crate::lesson::RefusalReason, u32)>,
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
    pub attempt: Option<crate::lesson::Attempt>,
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
    /// R-TUT-02: the step waits for its `when` trigger.
    pub waiting: bool,
    /// R-TUT-02 actions of the current step: explanation key, camera hex,
    /// layers to switch on; the client performs them once per step.
    pub explain: Option<String>,
    pub focus: Option<Cell>,
    pub layers: Vec<String>,
    /// R-ACAD-02: actions locked now (guided mode, the step started).
    pub lock: Vec<String>,
    pub mode: HintMode,
    /// R-ACAD-04: the lesson's objectives in order.
    pub objectives: Vec<ObjectiveStatus>,
}

/// R-TUT-02: one line of the task list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectiveStatus {
    pub id: String,
    pub text: String,
    pub done: bool,
}

/// R-ACAD-04: the grade of a lesson run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grade {
    /// Not finished and the game goes on.
    Unfinished,
    /// The game is over and the player did not finish the lesson.
    Failed,
    /// Finished with part of the objectives.
    Partial,
    /// Finished, every objective, some step skipped.
    Passed,
    /// Finished, every objective, no step skipped.
    Excellent,
}

/// R-ACAD-04: what the result screen shows and the progress keeps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LessonResult {
    /// R-ACAD-04: failed current step advice, also visible on the final screen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub advice: Option<String>,
    pub finished: bool,
    pub grade: Grade,
    /// 0…100: objectives done (steps passed when there are none), −10 per
    /// skipped step. «Лучший результат» compares it.
    pub score: u32,
    pub steps_passed: usize,
    pub steps_skipped: usize,
    pub steps_total: usize,
    pub objectives_done: Vec<String>,
    pub objectives_total: usize,
    /// The game's outcome for the player: `won`, `lost`, `draw` (none while it goes on).
    pub outcome: Option<String>,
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
    /// R-TUT-02: the current step's trigger held (or it has none).
    started: bool,
    /// R-ACAD-04: objectives that held once.
    objectives: BTreeSet<String>,
    mode: HintMode,
}

impl Tracker {
    pub fn new(lesson: Lesson, state: &GameState) -> Self {
        let lesson_mode = lesson.hints;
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
            started: false,
            objectives: BTreeSet::new(),
            mode: lesson_mode,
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

    /// R-TUT-02: only the core's typed air refusal can complete this step.
    pub fn observe_refusal(
        &mut self,
        s: &GameState,
        error: &ceasefire_core::error::RuleError,
    ) -> Vec<String> {
        if let Some(record) = crate::lesson::RefusalReason::from_error(error) {
            if self.mine(UnitId(record.1)) {
                self.seen.refusals.push(record);
            }
        }
        self.evaluate(s)
    }

    /// The events of one accepted command, then the ids of completed steps.
    pub fn observe(&mut self, s: &GameState, events: &[Event]) -> Vec<String> {
        self.learn_sides(s);
        let mut combat: Option<usize> = None;
        for e in events {
            match e {
                Event::UnitMoved { unit, by_boat, .. } if self.mine(*unit) => {
                    self.act(ActionKind::Moved, Some(*unit), false, 0);
                    if *by_boat {
                        self.act(ActionKind::BoatCrossed, Some(*unit), false, 0);
                    }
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
                Event::Advanced { unit, by_boat, .. } => {
                    if self.mine(*unit) {
                        self.act(ActionKind::Advanced, Some(*unit), false, 0);
                        if *by_boat {
                            self.act(ActionKind::BoatCrossed, Some(*unit), false, 0);
                        }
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
                Event::BridgeStarted { unit, .. } if self.mine(*unit) => {
                    self.act(ActionKind::BridgeStarted, Some(*unit), false, 0)
                }
                Event::Purchased { side, .. } if *side == self.player => {
                    self.act(ActionKind::Bought, None, false, 0)
                }
                Event::UnitArrived { unit, .. } if self.mine(*unit) => {
                    self.act(ActionKind::Arrived, Some(*unit), false, 0)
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
        self.started = false;
        self.restart_records();
    }

    fn restart_records(&mut self) {
        self.seen = Seen::default();
        self.latch_facts();
    }

    /// R-ACAD-02: the hint mode the player chose (the lesson's by default).
    pub fn set_mode(&mut self, mode: HintMode) {
        self.mode = mode;
    }

    pub fn mode(&self) -> HintMode {
        self.mode
    }

    /// R-ACAD-05: a resumed lesson (its game replayed from the save) goes on
    /// from step `index`: the steps before it count as passed.
    pub fn resume(&mut self, s: &GameState, index: usize) -> Vec<String> {
        while self.step < index.min(self.lesson.steps.len()) {
            let id = self.lesson.steps[self.step].id.clone();
            if !self.passed.contains(&id) && !self.skipped.contains(&id) {
                self.passed.push(id);
            }
            self.next_step();
        }
        self.evaluate(s)
    }

    /// R-ACAD-02: the lock id of the interface action that gives `c`.
    pub fn lock_of(c: &Command) -> Option<&'static str> {
        Some(match c {
            Command::EndPhase => "end-phase",
            Command::Attack { .. } | Command::DeclareAttack { .. } => "strike",
            Command::Advance { .. } => "advance",
            Command::Bombard { .. } | Command::BombardBridge { .. } => "act-bombard",
            Command::Reinforce { .. } => "act-reinforce",
            Command::Transfer { .. } => "act-transfer",
            Command::PinToHq { .. } => "act-pin",
            Command::BuildBridge { .. } => "act-bridge",
            Command::Purchase { .. } => "tab-purchases",
            _ => return None,
        })
    }

    /// R-ACAD-02: the lock that refuses `c` now — in the guided mode, in the
    /// player's phase, while a started step locks its action.
    pub fn refuses(&self, s: &GameState, c: &Command) -> Option<&'static str> {
        let lock = Self::lock_of(c)?;
        (s.active_side() == self.player && self.current_locks().any(|l| l == lock)).then_some(lock)
    }

    fn current_locks(&self) -> impl Iterator<Item = &str> {
        let on = self.mode == HintMode::Guided && self.started;
        self.lesson
            .steps
            .get(self.step)
            .filter(|_| on)
            .into_iter()
            .flat_map(|st| st.lock.iter().map(String::as_str))
    }

    /// R-ACAD-04: the run so far.
    pub fn result(&self, s: &GameState) -> LessonResult {
        let finished = self.finished();
        let total = self.lesson.objectives.len();
        let done: Vec<String> = self
            .lesson
            .objectives
            .iter()
            .filter(|o| self.objectives.contains(&o.id))
            .map(|o| o.id.clone())
            .collect();
        let outcome = s.outcome().map(|o| {
            match o.winner {
                Some(w) if w == self.player => "won",
                Some(_) => "lost",
                None => "draw",
            }
            .to_owned()
        });
        let (part, whole) = if total > 0 {
            (done.len(), total)
        } else {
            (self.passed.len(), self.lesson.steps.len())
        };
        let base = (100 * part / whole.max(1)) as u32;
        let score = base.saturating_sub(10 * self.skipped.len() as u32);
        let grade = if !finished {
            if outcome.as_deref() == Some("draw") && self.mode == HintMode::Independent {
                Grade::Partial
            } else if s.outcome().is_some() {
                Grade::Failed
            } else {
                Grade::Unfinished
            }
        } else if part < whole {
            Grade::Partial
        } else if self.skipped.is_empty() {
            Grade::Excellent
        } else {
            Grade::Passed
        };
        LessonResult {
            advice: self
                .lesson
                .steps
                .get(self.step)
                .and_then(|step| step.on_fail.as_ref())
                .filter(|f| self.holds(&f.when, s))
                .map(|f| f.text.clone()),
            finished,
            grade,
            score,
            steps_passed: self.passed.len(),
            steps_skipped: self.skipped.len(),
            steps_total: self.lesson.steps.len(),
            objectives_done: done,
            objectives_total: total,
            outcome,
        }
    }

    /// R-ACAD-04: objectives that hold now are done for good.
    fn latch_objectives(&mut self, s: &GameState) {
        let now: Vec<String> = self
            .lesson
            .objectives
            .iter()
            .filter(|o| !self.objectives.contains(&o.id) && self.holds(&o.done, s))
            .map(|o| o.id.clone())
            .collect();
        self.objectives.extend(now);
    }

    /// Moves on while the current step is done; sets the failure flag.
    pub fn evaluate(&mut self, s: &GameState) -> Vec<String> {
        // R-ACAD-04: objectives also see the event completing this step,
        // before next_step clears the step-local action/combat records.
        self.latch_objectives(s);
        let mut done = Vec::new();
        while let Some(step) = self.lesson.steps.get(self.step) {
            // R-TUT-02: a step with a trigger waits; it starts (its records
            // from now on) once the trigger holds.
            if !self.started {
                let trigger = step.when.as_ref().map(|w| self.holds(w, s));
                if trigger == Some(false) {
                    self.failed = false;
                    break;
                }
                self.started = true;
                if trigger.is_some() {
                    self.restart_records();
                }
                continue;
            }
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
        self.latch_objectives(s);
        done
    }

    pub fn status(&self, s: &GameState) -> Status {
        let step = self.lesson.steps.get(self.step);
        let waiting = step.is_some() && !self.started;
        // A waiting step shows its text but lights nothing.
        let h = step.filter(|_| !waiting).map(|x| &x.highlight);
        let live = step.filter(|_| !waiting);
        let unit_hex = h
            .and_then(|h| h.unit)
            .and_then(|u| s.unit(UnitId(u)))
            .map(|u| axial_to_offset(u.hex));
        Status {
            attempt: live.and_then(|x| x.attempt.clone()),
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
            waiting,
            explain: step.and_then(|x| x.explain.clone()),
            focus: live.and_then(|x| x.focus),
            layers: live.map(|x| x.layers.clone()).unwrap_or_default(),
            lock: self.current_locks().map(str::to_owned).collect(),
            mode: self.mode,
            objectives: self
                .lesson
                .objectives
                .iter()
                .map(|o| ObjectiveStatus {
                    id: o.id.clone(),
                    text: o.text.clone(),
                    done: self.objectives.contains(&o.id),
                })
                .collect(),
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
            Condition::Refusal { reason, unit } => self
                .seen
                .refusals
                .iter()
                .any(|(r, u)| r == reason && unit.is_none_or(|id| id == *u)),
            Condition::DecisionTaken { id } => s
                .decisions()
                .iter()
                .any(|d| d.decision.id == *id && d.taken),
            Condition::ObjectiveDone { id } => self.objectives.contains(id),
            Condition::BridgeBuilt { a, b } => match (a, b) {
                (Some(a), Some(b)) => s.map().has_bridge(offset_to_axial(*a), offset_to_axial(*b)),
                (None, None) => s
                    .map()
                    .bridges()
                    .any(|(_, state)| state == ceasefire_core::map::BridgeState::Built),
                _ => false,
            },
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
            Condition::NationalMorale {
                side: x,
                at_most,
                at_least,
            } => s.side(side(*x)).is_some_and(|st| {
                let v = st.national_morale_pct;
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
