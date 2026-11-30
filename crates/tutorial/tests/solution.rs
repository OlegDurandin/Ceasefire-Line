//! R-TUT-04, R-TUT-05: the scripted-solution runner and the chance of a
//! staged fight, on the inline test range (`common::range`). Ported from
//! the removed «Срединные земли» lesson tests (designer decision
//! 2026-11-30): the moves of a solution, the live AI v1 as opponent and as
//! the player, determinism, the forecast-based chances.

mod common;

use ceasefire_core::game::{Command, GameState, UnitId};
use ceasefire_tutorial::chance::{
    bombard_losses, pocket_destroy_chance, vacate_chance, vacate_chance_at,
};
use ceasefire_tutorial::{solution, Lesson, Move, Opponent, Report, Solution};
use common::range::{self, hqs, unit};
use serde_json::{json, Value};

fn lesson(extra: &str, steps: &str) -> Lesson {
    Lesson::from_json(&format!(
        r#"{{ "block": "academy", "order": 1, "name": "n", "about": "a", "summary": "s", {extra} "steps": {steps} }}"#
    ))
    .expect("lesson")
}

/// A tank before two weak infantry brigades on the highway (as the old
/// lesson «Бой»), artillery two hexes behind; HQs last.
fn fight_units() -> Vec<Value> {
    let mut u = vec![
        unit("tank", 0, [4, 5], json!({})),
        unit(
            "infantry",
            1,
            [5, 5],
            json!({ "strength": 4, "morale_pct": 70 }),
        ),
        unit(
            "infantry",
            1,
            [6, 5],
            json!({ "strength": 4, "morale_pct": 70 }),
        ),
        unit("artillery", 0, [3, 5], json!({})),
    ];
    u.extend(hqs());
    u
}

fn fight() -> GameState {
    range::game(fight_units(), json!({}))
}

/// R-TUT-04: an attack from place on weak infantry makes it leave with
/// p ≥ 0.9 by the forecast; the chance at strength 0 is 1; a stronger
/// defender is less likely to leave.
#[test]
fn r_tut_04_vacate_chance_by_the_forecast() {
    let s = fight();
    let p = vacate_chance(&s, UnitId(1), UnitId(2)).expect("forecast");
    assert!(p >= 0.9, "vacate chance {p}");
    assert_eq!(
        vacate_chance_at(&s, UnitId(1), UnitId(2), 0).expect("forecast"),
        1.0
    );
    let strong = vacate_chance_at(&s, UnitId(1), UnitId(2), 10).expect("forecast");
    assert!(strong < p, "strength 10: {strong} vs strength 4: {p}");
    assert!(vacate_chance(&s, UnitId(1), UnitId(99)).is_err());
}

/// R-TUT-04, R-COMBAT-04: the bombardment's loss distribution is a
/// distribution over 0…strength; R-COMBAT-05: more strikes on a pocket
/// destroy it no less likely.
#[test]
fn r_tut_04_bombard_losses_and_pocket() {
    let s = fight();
    let d = bombard_losses(&s, UnitId(4), UnitId(2)).expect("bombard");
    assert_eq!(d.len(), 5, "0…4 steps lost");
    let sum: f64 = d.iter().sum();
    assert!((sum - 1.0).abs() < 1e-9, "sum {sum}");
    assert!(d.iter().all(|w| (0.0..=1.0).contains(w)));
    let one = pocket_destroy_chance(&s, UnitId(1), UnitId(2), 1).expect("pocket");
    let two = pocket_destroy_chance(&s, UnitId(1), UnitId(2), 2).expect("pocket");
    assert!((0.0..=1.0).contains(&one) && (0.0..=1.0).contains(&two));
    assert!(two >= one, "two strikes {two} vs one {one}");
    assert_eq!(
        pocket_destroy_chance(&s, UnitId(1), UnitId(2), 0).expect("pocket"),
        0.0
    );
}

/// R-TUT-05: the solution's moves (facts, bombard, attack, advance, end of
/// phase) go through the tracker; `before` sees every move on the state
/// before it; the passive opponent ends its phase.
#[test]
fn r_tut_05_solution_moves_through_the_tracker() {
    let l = lesson(
        "",
        r#"[ { "id": "sel", "text": "t", "done": { "type": "unit_selected", "unit": 1 } },
             { "id": "bombard", "text": "t", "done": { "type": "action", "kind": "bombarded", "unit": 4 } },
             { "id": "attack", "text": "t", "done": { "type": "action", "kind": "attacked", "unit": 1 } },
             { "id": "end", "text": "t", "done": { "type": "phase_ended" } },
             { "id": "turn2", "text": "t", "done": { "type": "turn_at_least", "turn": 2 } } ]"#,
    );
    let sol = Solution::from_json(
        r#"{ "moves": [ { "facts": { "selected": 1 } },
                         { "bombard": { "unit": 4, "target": 2 } },
                         { "attack": { "unit": 1, "target": 2 } },
                         "end_phase" ] }"#,
    )
    .expect("solution");
    let mut s = fight();
    l.check(&s).expect("lesson matches the range");
    let mut seen = Vec::new();
    let report = solution::run(
        &mut s,
        &l,
        &sol,
        None,
        |st, k, m| {
            if let Move::Attack { unit, target } = m {
                seen.push((k, vacate_chance(st, UnitId(*unit), UnitId(*target)).is_ok()));
            }
        },
        |_, _| {},
    )
    .expect("solution plays");
    assert!(report.finished, "{report:?}");
    let ids: Vec<&str> = report.passed.iter().map(|(_, id)| id.as_str()).collect();
    assert_eq!(ids, ["sel", "bombard", "attack", "end", "turn2"]);
    assert_eq!(seen, [(2, true)], "`before` sees the attack, move 2");
    assert_eq!(s.turn(), 2, "the passive opponent ended its phase");
    // A refused command is an error that names the move.
    let mut s = fight();
    let bad = Solution::from_json(r#"{ "moves": [ { "attack": { "unit": 1, "target": 3 } } ] }"#)
        .expect("solution");
    let e = solution::run(&mut s, &l, &bad, None, |_, _, _| {}, |_, _| {}).expect_err("refused");
    assert!(e.starts_with("move 0"), "{e}");
}

/// R-ACAD-02, R-TUT-05: a lesson against the live AI v1 (`opponent: ai`),
/// its solution «v1 plays the player» (`ai` moves): the game ends by date,
/// and the run is the same every time at the lesson's seed. Without an AI
/// the run is an error.
#[test]
fn r_tut_05_ai_opponent_and_ai_moves() {
    let mut units = vec![
        unit("tank", 0, [3, 5], json!({})),
        unit("infantry", 0, [3, 4], json!({})),
        unit("infantry", 1, [8, 5], json!({})),
        unit("infantry", 1, [8, 4], json!({})),
    ];
    units.extend(hqs());
    let text = range::scenario(Value::Array(units.clone()), json!({}));
    let l = lesson(
        r#""opponent": "ai","#,
        r#"[ { "id": "over", "text": "t", "done": { "type": "game_over" } } ]"#,
    );
    assert_eq!(l.opponent, Opponent::Ai);
    let sol =
        Solution::from_json(r#"{ "moves": [ "ai", "ai", "ai", "ai", "ai" ] }"#).expect("solution");
    let play = || -> (Report, Option<String>) {
        let mut s = range::game(units.clone(), json!({}));
        let mut ai = common::ai(&text, 7);
        let mut policy = |st: &GameState| ai.next(st);
        let report = solution::run(
            &mut s,
            &l,
            &sol,
            Some(&mut policy as &mut dyn FnMut(&GameState) -> Command),
            |_, _, _| {},
            |_, _| {},
        )
        .expect("solution plays");
        (report, s.outcome().map(|o| format!("{o:?}")))
    };
    let (a, oa) = play();
    assert!(a.finished, "{a:?}");
    assert!(oa.is_some(), "the date ends the game");
    let (b, ob) = play();
    assert_eq!((a, oa), (b, ob), "the same game every run");
    let mut s = range::game(units, json!({}));
    let e = solution::run(&mut s, &l, &sol, None, |_, _, _| {}, |_, _| {}).expect_err("no AI");
    assert!(e.contains("no AI given"), "{e}");
}
