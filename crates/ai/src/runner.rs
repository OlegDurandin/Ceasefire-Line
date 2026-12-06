//! Playing a phase with a policy: ask for a command, apply it, repeat until
//! the policy ends the phase. An operation budget bounds retries.

use ceasefire_core::error::RuleError;
use ceasefire_core::game::{Command, Event, GameState};

#[derive(Debug, Default, Clone, PartialEq)]
pub struct PhaseReport {
    /// Commands applied, the closing `EndPhase` included.
    pub commands: Vec<Command>,
    pub events: Vec<Event>,
    /// Commands the core refused.
    pub refused: u32,
    /// Actual errors, for offline diagnostics. The policy does not see them.
    pub refusals: Vec<(Command, RuleError)>,
    /// Why the runner had to end the phase instead of the policy doing so.
    pub forced_end: Option<ForcedEnd>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ForcedEnd {
    Refusal,
    CommandBudget,
}

/// Plays the active side's phase. `max_commands` bounds the work (R-AI-02:
/// a budget in operations, not in time).
pub fn play_phase(
    s: &mut GameState,
    mut policy: impl FnMut(&GameState) -> Command,
    max_commands: u32,
) -> Result<PhaseReport, RuleError> {
    play_phase_with_refusals(s, |s, _| policy(s), max_commands, false)
}

/// R-MODE-01: an observation-based policy may skip its refused order and try
/// another action. It receives the previous order only, without the error.
pub fn play_phase_with_refusals(
    s: &mut GameState,
    mut policy: impl FnMut(&GameState, Option<&Command>) -> Command,
    max_commands: u32,
    retry: bool,
) -> Result<PhaseReport, RuleError> {
    let mut report = PhaseReport::default();
    let mut previous_refusal = None;
    let mut forced_end = ForcedEnd::CommandBudget;
    for _ in 0..max_commands {
        if s.outcome().is_some() {
            return Ok(report);
        }
        let cmd = policy(s, previous_refusal.take());
        let end = cmd == Command::EndPhase;
        match s.apply(cmd.clone()) {
            Ok(ev) => {
                report.commands.push(cmd);
                report.events.extend(ev);
                if end {
                    return Ok(report);
                }
            }
            Err(error) if !end => {
                report.refused += 1;
                report.refusals.push((cmd, error));
                if !retry {
                    forced_end = ForcedEnd::Refusal;
                    break;
                }
                previous_refusal = report.refusals.last().map(|(command, _)| command);
            }
            Err(e) => return Err(e),
        }
    }
    if s.outcome().is_none() {
        report.forced_end = Some(forced_end);
        report.events.extend(s.apply(Command::EndPhase)?);
        report.commands.push(Command::EndPhase);
    }
    Ok(report)
}
