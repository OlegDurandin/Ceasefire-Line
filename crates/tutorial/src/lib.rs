//! The lesson engine (GDD section 16 «Обучение», R-TUT-02…05) of the
//! «Академия командования» (R-TUT-06…10) — the only kind of lesson since
//! the «Срединные земли» lessons were removed (designer decision 2026-11-30).
//!
//! A lesson is an ordinary scenario plus `tutorial.json` ([`Lesson`]): steps
//! with a text key, a highlight and a [`Condition`] on the game state. The
//! [`Tracker`] is the only place conditions are checked: the browser client
//! calls it through `crates/wasm` after every command (with its own facts —
//! layers, selection, forecast on screen), `sim tutorial` and the lesson
//! tests call it from [`solution::run`]. The academy adds a catalog
//! ([`Academy`], `data/academy.json`), objectives, step triggers and
//! actions, hint modes with locks and the lesson result — on the same
//! tracker. Pure, like the core: no I/O.

pub mod academy;
pub mod chance;
pub mod lesson;
pub mod solution;
pub mod tracker;

pub use academy::{Academy, AcademyLesson, LessonStatus};
pub use lesson::{
    ActionKind, Block, CombatOutcome, Condition, Highlight, HintMode, Lesson, Objective, OnFail,
    Opponent, Step,
};
pub use solution::{opponent_command, AiPolicy, Move, Report, Solution};
pub use tracker::{ClientFacts, Grade, LessonResult, Status, Tracker};
