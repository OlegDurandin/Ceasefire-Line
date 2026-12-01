//! R-TUT-02: `tutorial.json` — lesson meta and its steps.

use ceasefire_core::game::{GameState, UnitId};
use ceasefire_core::scenario::offset_to_axial;
use serde::{Deserialize, Serialize};

/// Offset `[col, row]`, as in the scenario files.
pub type Cell = [i32; 2];

/// R-ACAD-01: what kind of lesson this is. The only kind is a lesson of the
/// «Академия командования» (its place and meta are in `data/academy.json`);
/// the «Обучение» blocks of the «Срединные земли» lessons were removed with
/// them (designer decision 2026-11-30).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Block {
    Academy,
}

/// R-ACAD-02: how much the lesson leads the player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HintMode {
    /// Step by step: the task, the highlight, the explanation open, the
    /// step's `lock` applies.
    #[default]
    Guided,
    /// The task and the highlight, no locks, the explanation on request.
    Assisted,
    /// The objectives only; the task and the explanation on request.
    Independent,
}

/// R-ACAD-04: a learning objective of the lesson (the task list and the
/// result screen). Checked after every command like a step, but at any
/// time and latched: once it held it stays done.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Objective {
    pub id: String,
    /// Locale key of the objective's line.
    pub text: String,
    pub done: Condition,
}

/// R-ACAD-02: who plays the other side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Opponent {
    /// Ends its phase at once.
    #[default]
    Passive,
    /// R-ACAD-02: the live AI v1 plays the other side. The tracker
    /// does not make its commands: the client plays it as in a game against
    /// the AI, `solution::run` takes the AI as an argument.
    Ai,
}

/// One lesson (`data/scenarios/<id>/tutorial.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lesson {
    #[serde(default, rename = "_comment", skip_serializing)]
    pub comment: Option<String>,
    pub block: Block,
    /// Lesson number: the card's `number` in `data/academy.json`.
    pub order: u32,
    /// Locale keys: name, one-line description, «чему вы научились».
    pub name: String,
    pub about: String,
    pub summary: String,
    /// Side id the player commands.
    #[serde(default)]
    pub player: u8,
    #[serde(default)]
    pub opponent: Opponent,
    /// Show the scenario's briefing and event windows (off by default).
    #[serde(default)]
    pub windows: bool,
    /// R-ACAD-02: the lesson's default hint mode (the player may override it).
    #[serde(default)]
    pub hints: HintMode,
    /// R-ACAD-04: learning objectives (an academy lesson has at least one).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objectives: Vec<Objective>,
    pub steps: Vec<Step>,
}

/// R-TUT-02: a step of a lesson.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// R-TUT-02: a player-initiated real command, including an expected refusal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempt: Option<Attempt>,
    pub id: String,
    /// Locale key of the task, `academy.<id>.step.<step>`.
    pub text: String,
    #[serde(default)]
    pub highlight: Highlight,
    pub done: Condition,
    /// R-TUT-04: a shown outcome that did not happen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_fail: Option<OnFail>,
    /// R-TUT-02 trigger: the step waits (its `done` is not checked, its
    /// records do not count) until this holds; then it starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<Condition>,
    /// R-TUT-02 actions on the step's start (the client performs them).
    /// Locale key of the longer explanation («Объяснение»).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explain: Option<String>,
    /// Hex the camera moves to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<Cell>,
    /// R-UI-02 layers switched on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<String>,
    /// R-ACAD-02: actions refused while the step is current, in the guided
    /// mode only ([`LOCKS`]): the core refuses the command, the client dims
    /// the button.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lock: Vec<String>,
}

/// R-TUT-02: an explicitly requested air strike; normal core legality applies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attempt {
    pub text: String,
    pub unit: u32,
    pub target: u32,
}

/// R-AIR-01: an observed refusal, never inferred from client facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RefusalReason {
    Night,
    AlreadyFlew,
}

impl RefusalReason {
    pub fn from_error(error: &ceasefire_core::error::RuleError) -> Option<(Self, u32)> {
        use ceasefire_core::{error::RuleError, game::AirError};
        match error {
            RuleError::IllegalAir {
                unit,
                reason: AirError::Night,
            } => Some((Self::Night, *unit)),
            RuleError::IllegalAir {
                unit,
                reason: AirError::AlreadyFlew,
            } => Some((Self::AlreadyFlew, *unit)),
            _ => None,
        }
    }
}

/// R-ACAD-02: what a step may lock — the interface id of an action and the
/// command it gives (see `Tracker::lock_of`).
pub const LOCKS: [&str; 9] = [
    "end-phase",
    "strike",
    "advance",
    "act-bombard",
    "act-reinforce",
    "act-transfer",
    "act-pin",
    "act-bridge",
    "tab-purchases",
];

/// R-TUT-03: what pulses on the map (a hex, or a unit's hex) and which
/// interface element glows (stable element id, e.g. `end-phase`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Highlight {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hex: Option<Cell>,
    /// Unit id (1-based position in scenario.json `units`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui: Option<String>,
}

/// R-TUT-04: when `when` holds (and the step is not done) the step shows
/// `text` — why it went otherwise — and offers to restart or go on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OnFail {
    pub when: Condition,
    pub text: String,
}

/// R-TUT-02: what the player did (from the core's events).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    /// R-MOVE-02: movement or occupation actually crossed by boat.
    BoatCrossed,
    /// R-MOVE-02: an engineer actually started work on a crossing.
    BridgeStarted,
    Moved,
    Attacked,
    Bombarded,
    Advanced,
    Reinforced,
    Bought,
    /// R-ECO-03: a purchased or scripted reinforcement actually reached the map.
    Arrived,
    Transferred,
    AirStrike,
}

/// R-TUT-02: how a combat ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CombatOutcome {
    /// The defender retreated (R-COMBAT-06).
    Retreated,
    /// The defender was destroyed.
    Destroyed,
    /// The defender stayed in its hex.
    Held,
    /// The attacker occupied the vacated hex (R-COMBAT-06).
    Occupied,
    /// The attacker occupied it and is in a breakthrough (R-MOVE-07).
    Breakthrough,
}

/// R-TUT-02: a step condition. State predicates are read from the game
/// state when checked; actions, combats and ended phases count from the
/// start of the step; `unit_selected`, `forecast_shown` and `layer_on` are
/// client facts (input of the check). Units are ids (1-based position in
/// scenario.json `units`); `side` defaults to the player's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Condition {
    /// R-MOVE-02/R-TUT-02: a completed, currently usable bridge on an edge.
    BridgeBuilt {
        #[serde(default)]
        a: Option<Cell>,
        #[serde(default)]
        b: Option<Cell>,
    },
    /// R-TUT-02: a learning objective already completed, regardless of action order.
    ObjectiveDone {
        id: String,
    },
    /// R-EVT-02/R-TUT-02: an actual scenario decision was taken.
    DecisionTaken {
        id: String,
    },
    Refusal {
        reason: RefusalReason,
        #[serde(default)]
        unit: Option<u32>,
    },
    All {
        of: Vec<Condition>,
    },
    Any {
        of: Vec<Condition>,
    },
    Not {
        of: Box<Condition>,
    },
    /// The unit (any of the player's when omitted) stands in the hex.
    UnitInHex {
        #[serde(default)]
        unit: Option<u32>,
        hex: Cell,
    },
    /// The unit (any of the player's) stands on terrain `terrain` (terrain.json id).
    UnitOnTerrain {
        #[serde(default)]
        unit: Option<u32>,
        terrain: String,
    },
    /// The unit (any of the player's) stands in an enemy ZOC (R-MOVE-03).
    InEnemyZoc {
        #[serde(default)]
        unit: Option<u32>,
    },
    UnitSelected {
        #[serde(default)]
        unit: Option<u32>,
    },
    /// The player's unit did `kind`; `prepared`: an attack without moving
    /// first (R-COMBAT-07); `nth`: at least the unit's n-th attack this phase.
    Action {
        kind: ActionKind,
        #[serde(default)]
        unit: Option<u32>,
        #[serde(default)]
        prepared: Option<bool>,
        #[serde(default)]
        nth: Option<u32>,
    },
    Combat {
        outcome: CombatOutcome,
        #[serde(default)]
        attacker: Option<u32>,
        #[serde(default)]
        defender: Option<u32>,
    },
    /// R-UI-02 layer id as in the client (`supply`, `zoc`, …).
    LayerOn {
        layer: String,
    },
    /// The attack forecast (R-COMBAT-03) was shown, for `target` if given.
    ForecastShown {
        #[serde(default)]
        target: Option<u32>,
    },
    HexControl {
        hex: Cell,
        #[serde(default)]
        side: Option<u8>,
    },
    /// R-SUP-02 supply of `side` in the hex within the bounds.
    Supply {
        hex: Cell,
        #[serde(default)]
        side: Option<u8>,
        #[serde(default)]
        at_most: Option<u8>,
        #[serde(default)]
        at_least: Option<u8>,
    },
    /// R-NM-01: actual national morale, including objective changes at phase end.
    NationalMorale {
        #[serde(default)]
        side: Option<u8>,
        #[serde(default)]
        at_most: Option<u8>,
        #[serde(default)]
        at_least: Option<u8>,
    },
    /// R-SUP-05 supply of the unit itself (what its effects and R-COMBAT-05
    /// use: it falls by at most 3 a phase) within the bounds.
    UnitSupply {
        unit: u32,
        #[serde(default)]
        at_most: Option<u8>,
        #[serde(default)]
        at_least: Option<u8>,
    },
    /// A phase of `side` ended.
    PhaseEnded {
        #[serde(default)]
        side: Option<u8>,
    },
    TurnAtLeast {
        turn: u32,
    },
    /// R-HQ-01: the unit (any of the player's line units when omitted) is
    /// attached to `hq` (any HQ when omitted).
    Attached {
        #[serde(default)]
        unit: Option<u32>,
        #[serde(default)]
        hq: Option<u32>,
    },
    /// R-AIR-02: an enemy fighter intercepted a sortie of the player's
    /// aircraft (`unit`, any when omitted) — an air battle took place.
    Intercepted {
        #[serde(default)]
        unit: Option<u32>,
    },
    /// R-UI-04: a tab of the top bar is open (`purchases`, `reports`, …) —
    /// a client fact, latched for the rest of the step.
    TabOpen {
        tab: String,
    },
    /// R-NM-02: the game is over (any result).
    GameOver {},
    /// R-NM-02: the game is over and `side` (the player's when omitted) won.
    Won {
        #[serde(default)]
        side: Option<u8>,
    },
}

/// R-UI-04 tabs of the client (`client/src/ui/top-bar.ts` `TABS`).
pub const TABS: [&str; 6] = [
    "map",
    "purchases",
    "reinforcements",
    "tech",
    "reports",
    "decisions",
];

/// R-UI-02 layer ids of the client (`client/src/ui/top-bar.ts` `Layer`).
pub const LAYERS: [&str; 7] = [
    "supply",
    "zoc",
    "hq",
    "umbrella",
    "objectives",
    "trail",
    "intent",
];

impl Lesson {
    pub fn from_json(json: &str) -> Result<Self, String> {
        let l: Lesson = serde_json::from_str(json).map_err(|e| format!("tutorial.json: {e}"))?;
        if l.steps.is_empty() {
            return Err("tutorial.json: no steps".into());
        }
        Ok(l)
    }

    /// Every locale key the lesson names (meta, steps, objectives), for the
    /// locale checks of `sim check-data` and the tests.
    pub fn text_keys(&self) -> Vec<&str> {
        let mut out = vec![
            self.name.as_str(),
            self.about.as_str(),
            self.summary.as_str(),
        ];
        for s in &self.steps {
            out.push(&s.text);
            out.extend(s.attempt.as_ref().map(|a| a.text.as_str()));
            out.extend(s.explain.as_deref());
            out.extend(s.on_fail.as_ref().map(|f| f.text.as_str()));
        }
        out.extend(self.objectives.iter().map(|o| o.text.as_str()));
        out
    }

    /// Units, hexes, layers and locks the lesson names exist in the game;
    /// step and objective ids are unique.
    pub fn check(&self, s: &GameState) -> Result<(), String> {
        let goals: std::collections::BTreeSet<&str> =
            self.objectives.iter().map(|o| o.id.as_str()).collect();
        let mut ids = std::collections::BTreeSet::new();
        for step in &self.steps {
            let at = |e: String| format!("step {}: {e}", step.id);
            if !ids.insert(step.id.as_str()) {
                return Err(at("duplicate id".into()));
            }
            if let Some(a) = &step.attempt {
                check_unit(s, Some(a.unit)).map_err(at)?;
                check_unit(s, Some(a.target)).map_err(at)?;
                if s.air_unit(UnitId(a.unit)).is_none() {
                    return Err(at("attempt requires an aircraft".into()));
                }
            }
            check_cell(s, step.highlight.hex).map_err(at)?;
            check_unit(s, step.highlight.unit).map_err(at)?;
            check_condition(s, &step.done).map_err(at)?;
            check_objective_refs(&step.done, &goals, true).map_err(at)?;
            if let Some(f) = &step.on_fail {
                check_condition(s, &f.when).map_err(at)?;
                check_objective_refs(&f.when, &goals, true).map_err(at)?;
            }
            if let Some(w) = &step.when {
                check_condition(s, w).map_err(at)?;
                check_objective_refs(w, &goals, true).map_err(at)?;
            }
            check_cell(s, step.focus).map_err(at)?;
            for layer in &step.layers {
                if !LAYERS.contains(&layer.as_str()) {
                    return Err(at(format!("unknown layer {layer}")));
                }
            }
            for lock in &step.lock {
                if !LOCKS.contains(&lock.as_str()) {
                    return Err(at(format!("unknown lock {lock}")));
                }
            }
        }
        let mut objectives = std::collections::BTreeSet::new();
        for o in &self.objectives {
            if !objectives.insert(o.id.as_str()) {
                return Err(format!("objective {}: duplicate id", o.id));
            }
            check_objective_refs(&o.done, &goals, false)?;
            check_condition(s, &o.done).map_err(|e| format!("objective {}: {e}", o.id))?;
        }
        if !s.sides().iter().any(|x| x.id.0 == self.player) {
            return Err(format!("no side {}", self.player));
        }
        Ok(())
    }
}

fn check_cell(s: &GameState, c: Option<Cell>) -> Result<(), String> {
    match c {
        Some(c) if s.map().cell(offset_to_axial(c)).is_none() => {
            Err(format!("hex {c:?} off the map"))
        }
        _ => Ok(()),
    }
}

fn check_unit(s: &GameState, u: Option<u32>) -> Result<(), String> {
    match u {
        Some(id) if s.unit(UnitId(id)).is_none() && s.air_unit(UnitId(id)).is_none() => {
            Err(format!("no unit {id}"))
        }
        _ => Ok(()),
    }
}

fn check_condition(s: &GameState, c: &Condition) -> Result<(), String> {
    match c {
        Condition::BridgeBuilt { a, b } => {
            match (a, b) {
                (Some(a), Some(b)) => {
                    check_cell(s, Some(*a))?;
                    check_cell(s, Some(*b))?;
                    if !s.map().has_canal(offset_to_axial(*a), offset_to_axial(*b)) {
                        return Err("bridge condition must name a canal edge".into());
                    }
                }
                (None, None) => {}
                _ => return Err("bridge condition needs both edge endpoints or neither".into()),
            }
            Ok(())
        }
        Condition::All { of } | Condition::Any { of } => {
            of.iter().try_for_each(|c| check_condition(s, c))
        }
        Condition::Not { of } => check_condition(s, of),
        Condition::UnitInHex { unit, hex } => {
            check_unit(s, *unit)?;
            check_cell(s, Some(*hex))
        }
        Condition::UnitOnTerrain { unit, terrain } => {
            check_unit(s, *unit)?;
            s.data()
                .terrain
                .get(terrain)
                .map(|_| ())
                .map_err(|e| e.to_string())
        }
        Condition::InEnemyZoc { unit }
        | Condition::UnitSelected { unit }
        | Condition::Action { unit, .. } => check_unit(s, *unit),
        Condition::Combat {
            attacker, defender, ..
        } => {
            check_unit(s, *attacker)?;
            check_unit(s, *defender)
        }
        Condition::ForecastShown { target } => check_unit(s, *target),
        Condition::LayerOn { layer } => {
            if LAYERS.contains(&layer.as_str()) {
                Ok(())
            } else {
                Err(format!("unknown layer {layer}"))
            }
        }
        Condition::HexControl { hex, .. } | Condition::Supply { hex, .. } => {
            check_cell(s, Some(*hex))
        }
        Condition::UnitSupply { unit, .. } => check_unit(s, Some(*unit)),
        Condition::Attached { unit, hq } => {
            check_unit(s, *unit)?;
            check_unit(s, *hq)
        }
        Condition::Refusal { unit, .. } | Condition::Intercepted { unit } => check_unit(s, *unit),
        Condition::TabOpen { tab } => {
            if TABS.contains(&tab.as_str()) {
                Ok(())
            } else {
                Err(format!("unknown tab {tab}"))
            }
        }
        Condition::DecisionTaken { id } => {
            if s.decisions().iter().any(|d| d.decision.id == *id) {
                Ok(())
            } else {
                Err(format!("unknown decision {id}"))
            }
        }
        Condition::ObjectiveDone { .. } => Ok(()),
        Condition::PhaseEnded { .. }
        | Condition::TurnAtLeast { .. }
        | Condition::NationalMorale { .. }
        | Condition::GameOver {}
        | Condition::Won { .. } => Ok(()),
    }
}

/// R-TUT-02: step aliases may refer to existing goals; goals must observe actual facts.
fn check_objective_refs(
    c: &Condition,
    ids: &std::collections::BTreeSet<&str>,
    allowed: bool,
) -> Result<(), String> {
    match c {
        Condition::ObjectiveDone { id } if allowed && ids.contains(id.as_str()) => Ok(()),
        Condition::ObjectiveDone { id } => Err(format!("invalid objective reference {id}")),
        Condition::All { of } | Condition::Any { of } => of
            .iter()
            .try_for_each(|c| check_objective_refs(c, ids, allowed)),
        Condition::Not { of } => check_objective_refs(of, ids, allowed),
        _ => Ok(()),
    }
}
