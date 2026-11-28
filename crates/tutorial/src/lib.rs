//! Tutorial lessons (GDD section 16 «Обучение», R-TUT-01…05).
//!
//! A lesson is an ordinary scenario plus `tutorial.json` ([`Lesson`]): steps
//! with a text key, a highlight and a [`Condition`] on the game state. The
//! [`Tracker`] is the only place conditions are checked: the browser client
//! calls it through `crates/wasm` after every command (with its own facts —
//! layers, selection, forecast on screen), `sim tutorial` and the lesson
//! tests call it from [`solution::run`]. Pure, like the core: no I/O.

pub mod chance;
pub mod lesson;
pub mod solution;
pub mod tracker;

pub use lesson::{
    ActionKind, Block, CombatOutcome, Condition, Highlight, Lesson, OnFail, Opponent, Step,
};
pub use solution::{opponent_command, AiPolicy, Move, Report, Solution};
pub use tracker::{ClientFacts, Status, Tracker};
