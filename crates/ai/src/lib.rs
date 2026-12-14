//! Ceasefire Line computer opponent (R-AI-01, R-AI-02).
//!
//! A policy, not a plan for the whole phase: given the state, the AI picks
//! the next command; the core applies it and the AI sees the real result
//! (dice included) before choosing again. Pure and deterministic like the
//! core: no I/O, no clock, no global state; ties are broken by ids, and work
//! budgets are counted in operations, never in time.

mod fog;
pub mod greedy;
pub mod operations;
pub mod params;
pub mod pockets;
pub mod runner;
pub mod series;
pub mod tactical;
pub mod v1;

use ceasefire_core::game::{Command, GameState};

/// R-EVT-02, R-AI-01: the decision the active side's computer player takes
/// now — the first available one whose scenario hint `ai.when` holds
/// (`GameState::ai_decisions`); none while an advance waits. Both players
/// (v1 and the baseline) take decisions the same way, so a decision is part
/// of the scenario, not of the player's skill.
pub fn decision_command(s: &GameState) -> Option<Command> {
    if s.outcome().is_some() || s.pending_advance().is_some() {
        return None;
    }
    let id = s.ai_decisions().ok()?.into_iter().next()?;
    Some(Command::TakeDecision { id })
}

pub use fog::{FogAssumption, FogWeights};
pub use greedy::greedy_next;
pub use params::{player_json, AiHints, AiParams};
pub use runner::{play_phase, play_phase_with_refusals, ForcedEnd, PhaseReport};
pub use v1::AiV1;
