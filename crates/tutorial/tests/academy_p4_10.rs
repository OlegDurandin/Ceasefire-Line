//! R-MOVE-02/R-ACAD-02/R-TUT-02: actual crossing, construction and defence.
mod common;
use ceasefire_core::game::{Command, UnitId};
use ceasefire_core::scenario::{load_scenario, offset_to_axial};
use ceasefire_tutorial::{solution, Grade, Tracker};

const ID: &str = "academy_10_suez73";

#[test]
fn r_tut_02_suez73_boats_require_a_crossing_but_accept_another_infantry() {
    let (mut s, l, _) = common::lesson(ID);
    let mut tracker = Tracker::new(l, &s);
    let events = s
        .apply(Command::Move {
            unit: UnitId(6),
            path: vec![offset_to_axial([5, 4])],
        })
        .unwrap();
    assert!(tracker.observe(&s, &events).is_empty());
    let events = s
        .apply(Command::Move {
            unit: UnitId(3),
            path: vec![offset_to_axial([7, 6])],
        })
        .unwrap();
    assert_eq!(tracker.observe(&s, &events), ["boats"]);
    assert_eq!(s.unit(UnitId(1)).unwrap().hex, offset_to_axial([6, 6]));
}

#[test]
fn r_tut_05_suez73_solution_builds_crosses_and_holds() {
    let (mut s, l, sol) = common::lesson(ID);
    let raw = common::read(&common::root().join(format!("scenarios/{ID}/scenario.json")));
    let mut ai = common::ai(&raw, 1973);
    let r = solution::run(
        &mut s,
        &l,
        &sol,
        Some(&mut |s| ai.next(s)),
        |_, _, _| {},
        |_, _| {},
    )
    .unwrap();
    assert!(r.finished, "{r:?}");
    assert_eq!(r.result.unwrap().grade, Grade::Excellent);
    assert_eq!(s.turn(), 6);
}

#[test]
fn r_move_02_suez73_bridge_is_not_ready_when_work_starts() {
    let (mut s, l, _) = common::lesson(ID);
    assert_eq!(s.map().bridges().count(), 0);
    let mut tracker = Tracker::new(l, &s);
    let a = offset_to_axial([6, 5]);
    let b = offset_to_axial([7, 5]);
    let events = s
        .apply(Command::Move {
            unit: UnitId(1),
            path: vec![b],
        })
        .unwrap();
    tracker.observe(&s, &events);
    assert_eq!(s.unit(UnitId(1)).unwrap().ap_halves, 0);
    let events = s
        .apply(Command::BuildBridge {
            unit: UnitId(4),
            toward: b,
        })
        .unwrap();
    tracker.observe(&s, &events);
    assert!(!s.map().has_bridge(a, b));
    assert_eq!(tracker.status(&s).id.as_deref(), Some("ready"));
    for _ in 0..2 {
        let events = s.apply(Command::EndPhase).unwrap();
        tracker.observe(&s, &events);
    }
    assert!(s.map().has_bridge(a, b));
    assert_eq!(tracker.status(&s).id.as_deref(), Some("armour"));
}

/// The 400-seed acceptance audit is explicit, rather than repeated by every test run.
#[test]
#[ignore]
fn r_ai_01_suez73_defender_counterattack_series() {
    let dir = common::root().join(format!("scenarios/{ID}"));
    let raw = common::read(&dir.join("scenario.json"));
    let map = common::read(&dir.join("map.json"));
    let events = common::read(&dir.join("events.json"));
    let mut attacked_games = 0;
    for seed in 1..=400 {
        let mut setup = load_scenario(&raw, &map, Some(&events)).unwrap();
        setup.seed = seed;
        let defending_bank: std::collections::BTreeSet<_> = setup
            .control
            .iter()
            .filter_map(|(hex, side)| (side.0 == 1).then_some(*hex))
            .collect();
        let mut s = ceasefire_core::game::GameState::new(common::data(), setup)
            .unwrap()
            .0;
        let mut ai = common::ai(&raw, seed);
        let mut attacked = false;
        let mut commands = 0;
        while s.outcome().is_none() {
            let c = ai.next(&s);
            if s.active_side().0 == 1 {
                if let Command::Attack { unit, target } = &c {
                    let u = s.unit(*target).unwrap();
                    let from = s.unit(*unit).unwrap().hex;
                    if u.side.0 == 0
                        && defending_bank.contains(&u.hex)
                        && defending_bank.contains(&from)
                        && !s.map().has_canal(from, u.hex)
                        && s.map().canals().any(|e| {
                            let (a, b) = e.hexes();
                            (a == u.hex || b == u.hex)
                                && s.controller(if a == u.hex { b } else { a }) == Some(u.side)
                        })
                    {
                        attacked = true;
                    }
                }
            }
            s.apply(c).unwrap();
            commands += 1;
            assert!(commands < 10000);
        }
        attacked_games += usize::from(attacked);
    }
    println!(
        "Suez73 defender attacked bridgehead: {attacked_games}/400 ({:.2}%)",
        attacked_games as f64 / 4.0
    );
    assert!(attacked_games > 0);
}
