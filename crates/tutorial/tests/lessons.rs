//! R-TUT-01, R-TUT-04, R-TUT-05: the lessons in `data/scenarios/tut_*`
//! load, their scripted solutions pass every step, and the staged fights
//! show their outcome with probability ≥ 0.9 by the forecast.

mod common;

use ceasefire_core::game::{Command, GameState, UnitId};
use ceasefire_core::scenario::offset_to_axial;
use ceasefire_core::side::SideId;
use ceasefire_tutorial::chance::{
    bombard_losses, pocket_destroy_chance, vacate_chance, vacate_chance_at,
};
use ceasefire_tutorial::{solution, Block, Move, Opponent};
use common::{lesson, lesson_ai, read, root};

const LESSONS: [&str; 8] = [
    "tut_1", "tut_2", "tut_3", "tut_4", "tut_5", "tut_6", "tut_7", "tut_8",
];

/// Plays the solution (with the lesson's AI v1 when it needs one); `before`
/// sees the state before every move. Returns the final state.
fn play(id: &str, mut before: impl FnMut(&GameState, &Move)) -> GameState {
    let (mut state, l, s) = lesson(id);
    let mut ai = (l.opponent == Opponent::Ai || s.moves.contains(&Move::Ai)).then(|| lesson_ai(id));
    let mut policy = ai.as_mut().map(|a| move |st: &GameState| a.next(st));
    let report = solution::run(
        &mut state,
        &l,
        &s,
        policy
            .as_mut()
            .map(|p| p as &mut dyn FnMut(&GameState) -> Command),
        |st, _, m| before(st, m),
        |_, _| {},
    )
    .expect("solution plays");
    assert!(
        report.finished,
        "{id}: passed {:?} of {}",
        report.passed, report.total
    );
    assert_eq!(report.passed.len(), report.total, "{id}: no step skipped");
    state
}

/// Plays the solution; the chances of its scripted attacks, in order.
fn passes(id: &str) -> Vec<f64> {
    let mut chances = Vec::new();
    play(id, |st, m| {
        if let Move::Attack { unit, target } = m {
            chances.push(vacate_chance(st, UnitId(*unit), UnitId(*target)).expect("forecast"));
        }
    });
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

#[test]
fn r_tut_05_lesson_4_solution_passes() {
    passes("tut_4");
}

/// R-TUT-04, R-TUT-02: lesson 4, the lucky path. A night attack that makes
/// the infantry leave passes the day steps by state, skips «закончите фазу»
/// (still turn 2) and ends on «ночная атака удалась» until the phase ends.
#[test]
fn r_tut_04_lesson_4_night_success_step() {
    let dir = root().join("scenarios").join("tut_4");
    let scenario = read(&dir.join("scenario.json"));
    let (_, l, _) = lesson("tut_4");
    let night = ceasefire_tutorial::Solution::from_json(
        r#"{ "moves": [ { "facts": { "selected": 1, "forecast": 3 } },
                         { "attack": { "unit": 1, "target": 3 } }, "end_phase" ] }"#,
    )
    .expect("night solution");
    let lucky = (1..=400).find_map(|seed| {
        let text = scenario.replace("\"seed\": 104,", &format!("\"seed\": {seed},"));
        let setup =
            ceasefire_core::scenario::load_scenario(&text, &read(&dir.join("map.json")), None)
                .expect("scenario");
        let mut state = GameState::new(common::data(), setup).expect("game").0;
        let report = solution::run(&mut state, &l, &night, None, |_, _, _| {}, |_, _| {})
            .expect("night solution plays");
        let ids: Vec<&str> = report.passed.iter().map(|(_, id)| id.as_str()).collect();
        // The attack (move 1) made the infantry leave: every step but the
        // last passed by it, the last one by the end of the phase.
        let vacated = report
            .passed
            .iter()
            .any(|(k, id)| *k == 1 && id == "attack");
        vacated.then(|| {
            (
                report.finished,
                ids.join(","),
                report.passed.last().cloned(),
            )
        })
    });
    let (finished, ids, last) = lucky.expect("some seed gives a lucky night attack");
    assert!(finished, "{ids}");
    assert_eq!(
        ids,
        "night_forecast,choose,bombard,day_forecast,attack,end_phase,night_success"
    );
    assert_eq!(last, Some((2, "night_success".to_string())));
}

#[test]
fn r_tut_05_lesson_5_solution_passes() {
    passes("tut_5");
}

#[test]
fn r_tut_05_lesson_6_solution_passes() {
    passes("tut_6");
}

#[test]
fn r_tut_05_lesson_7_solution_passes() {
    passes("tut_7");
}

/// R-TUT-05 for the final battle: the solution is «v1 plays the player»
/// against the lesson's live v1, at the lesson's fixed seed (game and AI) —
/// the same game every run, and it is a victory.
#[test]
fn r_tut_05_lesson_8_solution_passes() {
    let s = play("tut_8", |_, _| {});
    let o = s.outcome().expect("the game is over");
    assert_eq!(o.winner, Some(SideId(0)), "{o:?}");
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

/// R-TUT-04, R-TURN-02, R-COMBAT-04: lesson 4. At night the tanks' attack on
/// the entrenched infantry is weak (×0.8, entrenchment 3); in the day the
/// bombardment (whatever its losses) plus the attack from place make it
/// leave with p ≥ 0.9, and the day forecast is clearly better.
#[test]
fn r_tut_04_lesson_4_day_attack_after_bombardment() {
    let (art, tank, inf) = (UnitId(2), UnitId(1), UnitId(3));
    let mut night = None;
    let mut bombard: Option<(Vec<f64>, u8)> = None;
    let mut day = None;
    play("tut_4", |st, m| match m {
        Move::Facts(f) if f.forecast == Some(3) && night.is_none() => {
            assert!(st.is_night());
            night = Some(st.forecast_attack(tank, inf).expect("night forecast"));
        }
        Move::Bombard { .. } => {
            assert!(!st.is_night());
            let s0 = st.unit(inf).expect("infantry").strength;
            bombard = Some((bombard_losses(st, art, inf).expect("bombard"), s0));
        }
        Move::Attack { .. } => {
            let (dist, s0) = bombard.clone().expect("bombarded first");
            // The attack's shots and hit chance do not depend on the losses
            // the bombardment did: price every outcome of it.
            let p: f64 = dist
                .iter()
                .enumerate()
                .map(|(k, w)| w * vacate_chance_at(st, tank, inf, s0 - k as u8).expect("forecast"))
                .sum();
            day = Some((st.forecast_attack(tank, inf).expect("day forecast"), p));
        }
        _ => {}
    });
    let night = night.expect("night forecast shown");
    let (day, p) = day.expect("day attack");
    assert!(p >= 0.9, "bombardment + day attack vacate {p:.3}");
    let (pn, pd) = (night.exchange.vs_defender.p, day.exchange.vs_defender.p);
    assert!(pd >= 2.0 * pn, "day p {pd:.3} vs night p {pn:.3}");
}

/// R-TUT-05 «окружение выгоднее лобовой атаки», R-COMBAT-05, R-SUP-05:
/// lesson 5. The forecast of the same tanks on the same infantry after it
/// sat two phases in the ring is clearly better than before: expected
/// losses of the target ≥ 1.5 times, own losses lower, A × 1.5; the
/// infantry, with nowhere to retreat, is finished by the tanks' two strikes
/// with p ≥ 0.9.
#[test]
fn r_tut_05_lesson_5_encirclement_beats_frontal() {
    let (tank, inf) = (UnitId(1), UnitId(4));
    let mut forecasts = Vec::new();
    let mut finish = None;
    play("tut_5", |st, m| match m {
        Move::Facts(f) if f.forecast == Some(4) => {
            forecasts.push((
                st.forecast_attack(tank, inf).expect("forecast"),
                st.unit(inf).expect("infantry").supply,
            ));
        }
        Move::Attack { .. } if finish.is_none() => {
            finish = Some(pocket_destroy_chance(st, tank, inf, 2).expect("pocket"));
        }
        _ => {}
    });
    let [(before, s0), (after, s1)] = forecasts.as_slice() else {
        panic!("two forecasts, got {}", forecasts.len());
    };
    assert_eq!((*s0, *s1), (6, 0), "supply before and after the ring");
    let (b, a) = (
        before.defender_losses.expected,
        after.defender_losses.expected,
    );
    assert!(a >= 1.5 * b, "target losses: before {b:.2}, after {a:.2}");
    assert!(after.attacker_losses.expected < before.attacker_losses.expected);
    let ratio = after.exchange.vs_defender.a / before.exchange.vs_defender.a;
    assert!((ratio - 1.5).abs() < 0.01, "A × {ratio:.2}");
    let p = finish.expect("finished");
    assert!(p >= 0.9, "two strikes destroy {p:.3}");
}

/// R-HQ-01, R-HQ-02, R-NM-01: lesson 6. The HQ behind the line attaches the
/// tanks at the start of the next phase (+9% readiness at rating 8, against
/// −10% unattached); Dorna costs Salvera 10 NM and gives Merid 5.
#[test]
fn r_tut_06_lesson_6_hq_and_national_morale() {
    let (before, _, _) = lesson("tut_6");
    let rdy = |st: &GameState| {
        let u = st.unit(UnitId(1)).expect("tanks");
        (u.readiness_pct(&st.data().rules.readiness), u.attached_hq)
    };
    assert_eq!(rdy(&before).1, None, "the HQ starts too far");
    let mut attached = None;
    let s = play("tut_6", |st, m| {
        // Before the move to Dorna: the phase after the HQ moved.
        if matches!(m, Move::Move { unit: 1, .. }) {
            attached = Some(rdy(st));
        }
    });
    let (r1, hq) = attached.expect("tanks moved");
    assert_eq!(hq, Some(UnitId(3)));
    assert_eq!(r1, rdy(&before).0 + 19, "−10% unattached → +9% rating 8");
    let nm = |st: &GameState, side: u8| {
        st.sides()
            .iter()
            .find(|x| x.id == SideId(side))
            .map(|x| x.national_morale_pct)
            .expect("side")
    };
    assert_eq!(nm(&s, 1), nm(&before, 1) - 10);
    assert_eq!(nm(&s, 0), nm(&before, 0) + 5);
}

/// R-TUT-01 final battle: the live AI v1 opponent and the «Итоговый бой» block.
#[test]
fn r_tut_01_lesson_8_is_against_the_ai() {
    let (_, l, s) = lesson("tut_8");
    assert_eq!(l.opponent, Opponent::Ai);
    assert_eq!(l.block, Block::Final);
    assert_eq!(l.steps.len(), 1, "no hints: one step «победите»");
    assert!(s.moves.iter().all(|m| *m == Move::Ai));
}

/// R-TUT-01: the lessons are listed apart from the scenarios: «Основы» 1–3,
/// optional 4–7, the final battle 8.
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
    assert_eq!(ids, LESSONS);
    let scenarios = index["scenarios"].as_array().expect("scenarios");
    assert!(scenarios
        .iter()
        .all(|v| !v.as_str().unwrap_or("").starts_with("tut_")));
    for (k, id) in ids.iter().enumerate() {
        let (_, l, _) = lesson(id);
        assert_eq!(l.order, k as u32 + 1);
        let block = match l.order {
            1..=3 => Block::Basics,
            4..=7 => Block::Optional,
            _ => Block::Final,
        };
        assert_eq!(l.block, block, "{id}");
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
    for id in LESSONS {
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
