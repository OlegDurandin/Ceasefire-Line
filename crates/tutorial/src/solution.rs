//! R-TUT-05: a lesson's scripted solution (`solution.json`) and the runner
//! that plays it through the same tracker as the client: `sim tutorial` and
//! the lesson tests.

use ceasefire_core::game::{Command, Event, GameState, UnitId};
use ceasefire_core::scenario::offset_to_axial;
use serde::{Deserialize, Serialize};

use crate::lesson::{Cell, Lesson, Opponent};
use crate::tracker::{ClientFacts, LessonResult, Tracker};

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
    /// R-TUT-05: the AI (the `ai` argument of [`run`]) plays the
    /// player's phase to its end; nothing once the game is over.
    Ai,
    /// Any core command (hexes axial `{q, r}`).
    Command(Command),
    /// R-TUT-05: require an actual typed core refusal.
    ExpectRefusal {
        command: Command,
        reason: crate::lesson::RefusalReason,
    },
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

/// R-ACAD-02: the opponent's command in its phase (`None`: the player's phase
/// or the game is over).
pub fn opponent_command(lesson: &Lesson, s: &GameState) -> Option<Command> {
    if s.outcome().is_some() || s.active_side().0 == lesson.player {
        return None;
    }
    match lesson.opponent {
        Opponent::Passive => Some(Command::EndPhase),
        // The live AI: the caller plays it (client: its AI path; `run`: `ai`).
        Opponent::Ai => None,
    }
}

/// The AI that plays a side for [`run`]: the next command for the active side.
pub type AiPolicy<'a> = &'a mut dyn FnMut(&GameState) -> Command;

/// Commands one AI phase may take at most (a refused one ends the phase).
const AI_PHASE_BUDGET: usize = 2000;

/// What a run of the solution did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// (move index, step id) in the order the steps were passed.
    pub passed: Vec<(usize, String)>,
    pub finished: bool,
    pub total: usize,
    /// R-ACAD-04: the run's result at the end.
    pub result: Option<LessonResult>,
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
        Move::ExpectRefusal { .. } | Move::Facts(_) | Move::Ai => return Ok(None),
    }))
}

/// Plays `solution` from `state`: every move, then the opponent's phases.
/// Errors on a refused command; the report says which steps were passed.
/// `ai` plays the [`Move::Ai`] phases and an [`Opponent::Ai`] (required
/// then). `before` sees the state before each move (R-TUT-04 checks of the
/// fights), `on_step` each passed step.
pub fn run(
    state: &mut GameState,
    lesson: &Lesson,
    solution: &Solution,
    mut ai: Option<AiPolicy<'_>>,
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
            Move::ExpectRefusal { command, reason } => {
                if let Some(lock) = t.refuses(state, command) {
                    return Err(format!("move {k}: locked by the step ({lock})"));
                }
                let error = state.apply(command.clone()).err().ok_or_else(|| {
                    format!("move {k}: expected refusal {reason:?}, command succeeded")
                })?;
                if crate::lesson::RefusalReason::from_error(&error).map(|(r, _)| r) != Some(*reason)
                {
                    return Err(format!("move {k}: expected {reason:?}, got {error}"));
                }
                t.observe_refusal(state, &error)
            }
            Move::Facts(f) => t.set_facts(state, f.clone()),
            Move::Ai => {
                let policy = ai.as_deref_mut().ok_or("move ai: no AI given")?;
                let mut done = Vec::new();
                if state.outcome().is_none() && state.active_side().0 == lesson.player {
                    done = play_ai_phase(state, &mut t, policy)?;
                }
                done.extend(play_opponent(state, lesson, &mut t, ai.as_deref_mut())?);
                done
            }
            _ => {
                let c = command(state, m)?.ok_or("no command")?;
                // R-ACAD-02: the solution plays in the lesson's own hint mode.
                if let Some(lock) = t.refuses(state, &c) {
                    return Err(format!("move {k} ({c:?}): locked by the step ({lock})"));
                }
                let events = state
                    .apply(c.clone())
                    .map_err(|e| format!("move {k} ({c:?}): {e}"))?;
                let mut done = t.observe(state, &events);
                done.extend(play_opponent(state, lesson, &mut t, ai.as_deref_mut())?);
                done
            }
        };
        note(k, done, &mut report);
    }
    report.finished = t.finished();
    report.result = Some(t.result(state));
    Ok(report)
}

fn play_opponent<P: FnMut(&GameState) -> Command + ?Sized>(
    s: &mut GameState,
    lesson: &Lesson,
    t: &mut Tracker,
    ai: Option<&mut P>,
) -> Result<Vec<String>, String> {
    let mut done = Vec::new();
    if lesson.opponent == Opponent::Ai {
        let policy = ai.ok_or("the lesson's opponent is the AI: no AI given")?;
        while s.outcome().is_none() && s.active_side().0 != lesson.player {
            done.extend(play_ai_phase(s, t, policy)?);
        }
        return Ok(done);
    }
    while let Some(c) = opponent_command(lesson, s) {
        let events: Vec<Event> = s.apply(c).map_err(|e| format!("opponent: {e}"))?;
        done.extend(t.observe(s, &events));
    }
    Ok(done)
}

/// The active side's phase by the AI, every command through the tracker; a
/// refused command ends the phase (as `ceasefire_ai::play_phase` does).
fn play_ai_phase<P: FnMut(&GameState) -> Command + ?Sized>(
    s: &mut GameState,
    t: &mut Tracker,
    policy: &mut P,
) -> Result<Vec<String>, String> {
    let mut done = Vec::new();
    let side = s.active_side();
    let end = |s: &mut GameState, t: &mut Tracker, done: &mut Vec<String>| {
        let events = s
            .apply(Command::EndPhase)
            .map_err(|e| format!("ai: end of phase: {e}"))?;
        done.extend(t.observe(s, &events));
        Ok::<(), String>(())
    };
    for _ in 0..AI_PHASE_BUDGET {
        if s.outcome().is_some() || s.active_side() != side {
            return Ok(done);
        }
        let c = policy(s);
        match s.apply(c.clone()) {
            Ok(events) => done.extend(t.observe(s, &events)),
            Err(_) if c != Command::EndPhase => {
                end(s, t, &mut done)?;
                return Ok(done);
            }
            Err(e) => return Err(format!("ai: {e}")),
        }
    }
    if s.outcome().is_none() && s.active_side() == side {
        end(s, t, &mut done)?;
    }
    Ok(done)
}
