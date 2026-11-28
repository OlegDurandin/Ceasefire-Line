//! R-TUT-05: a lesson's scripted solution (`solution.json`) and the runner
//! that plays it through the same tracker as the client: `sim tutorial` and
//! the lesson tests.

use ceasefire_core::game::{Command, Event, GameState, UnitId};
use ceasefire_core::scenario::offset_to_axial;
use serde::{Deserialize, Serialize};

use crate::lesson::{Cell, Lesson, Opponent};
use crate::tracker::{ClientFacts, Tracker};

/// One move of the solution. Units are ids (1-based position in
/// scenario.json `units`), hexes offset `[col, row]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Move {
    /// Along the core's cheapest path (what a click on the hex does).
    Move {
        unit: u32,
        to: Cell,
    },
    Attack {
        unit: u32,
        target: u32,
    },
    Bombard {
        unit: u32,
        target: u32,
    },
    Advance {
        unit: u32,
    },
    EndPhase,
    /// Any core command (hexes axial `{q, r}`).
    Command(Command),
    /// What the client would report: layers on, selection, forecast.
    Facts(ClientFacts),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Solution {
    #[serde(default, rename = "_comment", skip_serializing)]
    pub comment: Option<String>,
    pub moves: Vec<Move>,
}

impl Solution {
    pub fn from_json(json: &str) -> Result<Self, String> {
        serde_json::from_str(json).map_err(|e| format!("solution.json: {e}"))
    }
}

/// R-TUT-01: the opponent's command in its phase (`None`: the player's phase
/// or the game is over).
pub fn opponent_command(lesson: &Lesson, s: &GameState) -> Option<Command> {
    if s.outcome().is_some() || s.active_side().0 == lesson.player {
        return None;
    }
    match lesson.opponent {
        Opponent::Passive => Some(Command::EndPhase),
    }
}

/// What a run of the solution did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// (move index, step id) in the order the steps were passed.
    pub passed: Vec<(usize, String)>,
    pub finished: bool,
    pub total: usize,
}

fn command(s: &GameState, m: &Move) -> Result<Option<Command>, String> {
    Ok(Some(match m {
        Move::Move { unit, to } => {
            let path = s
                .path_to(UnitId(*unit), offset_to_axial(*to))
                .map_err(|e| e.to_string())?
                .ok_or_else(|| format!("unit {unit}: {to:?} not reachable"))?;
            Command::Move {
                unit: UnitId(*unit),
                path,
            }
        }
        Move::Attack { unit, target } => Command::Attack {
            unit: UnitId(*unit),
            target: UnitId(*target),
        },
        Move::Bombard { unit, target } => Command::Bombard {
            unit: UnitId(*unit),
            target: UnitId(*target),
        },
        Move::Advance { unit } => Command::Advance {
            unit: UnitId(*unit),
        },
        Move::EndPhase => Command::EndPhase,
        Move::Command(c) => c.clone(),
        Move::Facts(_) => return Ok(None),
    }))
}

/// Plays `solution` from `state`: every move, then the opponent's phases.
/// Errors on a refused command; the report says which steps were passed.
/// `before` sees the state before each move (R-TUT-04 checks of the fights),
/// `on_step` each passed step.
pub fn run(
    state: &mut GameState,
    lesson: &Lesson,
    solution: &Solution,
    mut before: impl FnMut(&GameState, usize, &Move),
    mut on_step: impl FnMut(usize, &str),
) -> Result<Report, String> {
    let mut t = Tracker::new(lesson.clone(), state);
    let mut report = Report {
        total: lesson.steps.len(),
        ..Report::default()
    };
    let mut note = |k: usize, ids: Vec<String>, report: &mut Report| {
        for id in ids {
            on_step(k, &id);
            report.passed.push((k, id));
        }
    };
    let initial = t.evaluate(state);
    note(0, initial, &mut report);
    for (k, m) in solution.moves.iter().enumerate() {
        before(state, k, m);
        let done = match m {
            Move::Facts(f) => t.set_facts(state, f.clone()),
            _ => {
                let c = command(state, m)?.ok_or("no command")?;
                let events = state
                    .apply(c.clone())
                    .map_err(|e| format!("move {k} ({c:?}): {e}"))?;
                let mut done = t.observe(state, &events);
                done.extend(play_opponent(state, lesson, &mut t)?);
                done
            }
        };
        note(k, done, &mut report);
    }
    report.finished = t.finished();
    Ok(report)
}

fn play_opponent(
    s: &mut GameState,
    lesson: &Lesson,
    t: &mut Tracker,
) -> Result<Vec<String>, String> {
    let mut done = Vec::new();
    while let Some(c) = opponent_command(lesson, s) {
        let events: Vec<Event> = s.apply(c).map_err(|e| format!("opponent: {e}"))?;
        done.extend(t.observe(s, &events));
    }
    Ok(done)
}
