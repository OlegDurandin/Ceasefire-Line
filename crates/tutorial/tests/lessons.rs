//! R-TUT-01, R-TUT-04, R-TUT-05: the lessons in `data/scenarios/tut_*`
//! load, their scripted solutions pass every step, and the staged fights
//! show their outcome with probability ≥ 0.9 by the forecast.

mod common;

use ceasefire_core::game::{Command, UnitId};
use ceasefire_core::scenario::offset_to_axial;
use ceasefire_tutorial::chance::vacate_chance;
use ceasefire_tutorial::{solution, Block, Move};
use common::{lesson, read, root};

/// Plays the solution; the chances of its scripted attacks, in order.
fn passes(id: &str) -> Vec<f64> {
    let (mut state, l, s) = lesson(id);
    let mut chances = Vec::new();
    let report = solution::run(
        &mut state,
        &l,
        &s,
        |st, _, m| {
            if let Move::Attack { unit, target } = m {
                chances.push(vacate_chance(st, UnitId(*unit), UnitId(*target)).expect("forecast"));
            }
        },
        |_, _| {},
    )
    .expect("solution plays");
    assert!(
        report.finished,
        "{id}: passed {:?} of {}",
        report.passed, report.total
    );
    assert_eq!(report.passed.len(), report.total, "{id}: no step skipped");
    chances
}

#[test]
fn r_tut_05_lesson_1_solution_passes() {
    passes("tut_1");
}

#[test]
fn r_tut_05_lesson_2_solution_passes() {
    passes("tut_2");
}

#[test]
fn r_tut_05_lesson_3_solution_passes() {
    passes("tut_3");
}

/// R-TUT-04: both staged fights of lesson 3 (attack from place, second
/// tank strike after the advance) vacate the defender's hex with p ≥ 0.9.
#[test]
fn r_tut_04_lesson_3_fights_show_their_outcome() {
    let chances = passes("tut_3");
    assert_eq!(chances.len(), 2);
    for p in chances {
        assert!(p >= 0.9, "vacate chance {p}");
    }
}

/// R-TUT-04 «при любом разумном порядке»: the tank that moves next to the
/// first brigade before attacking (no prepared-attack bonus) still makes it
/// leave with p ≥ 0.9.
#[test]
fn r_tut_04_lesson_3_attack_after_moving() {
    let (mut s, _, _) = lesson("tut_3");
    let path = s
        .path_to(UnitId(1), offset_to_axial([5, 4]))
        .expect("path")
        .expect("reachable");
    s.apply(Command::Move {
        unit: UnitId(1),
        path,
    })
    .expect("move");
    for target in [2, 3] {
        let p = vacate_chance(&s, UnitId(1), UnitId(target)).expect("forecast");
        assert!(p >= 0.9, "target {target}: vacate chance {p}");
    }
}

/// R-TUT-01: the lessons are listed apart from the scenarios, «Основы» 1–3.
#[test]
fn r_tut_01_lessons_listed_in_order() {
    let index: serde_json::Value =
        serde_json::from_str(&read(&root().join("scenarios/index.json"))).expect("index.json");
    let ids: Vec<&str> = index["tutorials"]
        .as_array()
        .expect("tutorials list")
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert_eq!(ids, ["tut_1", "tut_2", "tut_3"]);
    let scenarios = index["scenarios"].as_array().expect("scenarios");
    assert!(scenarios
        .iter()
        .all(|v| !v.as_str().unwrap_or("").starts_with("tut_")));
    for (k, id) in ids.iter().enumerate() {
        let (_, l, _) = lesson(id);
        assert_eq!(l.order, k as u32 + 1);
        assert_eq!(l.block, Block::Basics);
        assert_eq!(l.name, format!("tut.{}.name", l.order));
        for step in &l.steps {
            assert!(
                step.text.starts_with(&format!("tut.{}.", l.order)),
                "{id}: {}",
                step.text
            );
        }
    }
}

/// R-TUT-02: every text of a lesson is a key of the Russian locale.
#[test]
fn r_tut_02_lesson_texts_are_locale_keys() {
    let ru: serde_json::Value =
        serde_json::from_str(&read(&root().join("locale/ru.json"))).expect("ru.json");
    for id in ["tut_1", "tut_2", "tut_3"] {
        let (_, l, _) = lesson(id);
        let mut keys = vec![l.name.clone(), l.about.clone(), l.summary.clone()];
        keys.push(format!("scenario.{id}.name"));
        for s in &l.steps {
            keys.push(s.text.clone());
            keys.extend(s.on_fail.as_ref().map(|f| f.text.clone()));
        }
        for k in keys {
            assert!(ru[&k].is_string(), "{id}: no locale key {k}");
        }
    }
}
